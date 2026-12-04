//! Sending requests: HTTP and GraphQL with their scripts, and the
//! WebSocket and Socket.IO sessions.

pub mod cancel;
mod error;
pub(crate) mod http;
/// Loopback HTTP server for tests in this crate and, through the
/// `test-support` feature, in the crates that depend on it.
#[cfg(any(test, feature = "test-support"))]
pub mod mock_http_server;
#[cfg(test)]
mod mock_sio_server;
#[cfg(test)]
mod mock_ws_server;
pub mod ring_buffer;
pub mod sio;
mod sio_codec;
mod sio_handshake;
mod sio_session;
#[cfg(test)]
mod sio_tests;
mod tls;
mod types;
pub mod ws;

use std::collections::HashMap;

use crate::chaining;
use crate::scripting::ScriptEngine;
use crate::scripting::context::{RequestData, ResponseData as ScriptResponseData};
use crate::scripting::results::TestResult;

pub use cancel::{CANCELLED, CancelToken, Interrupted, run_cancellable};
pub use error::ExecutionError;
pub use http::status_text;
use http::{Transport, run_http};
pub use types::{
    ExecutionBody, ExecutionMode, ExecutionRequest, ExecutionResult, FormPart, FormPartValue,
};

/// Append `name: value` unless `headers` already has `name` (case insensitive),
/// so an explicit user header always wins over a default.
pub fn add_default_header(headers: &mut Vec<(String, String)>, name: &str, value: &str) {
    if !headers.iter().any(|(k, _)| k.eq_ignore_ascii_case(name)) {
        headers.push((name.to_string(), value.to_string()));
    }
}

/// Variable changes across a request's scripts, folded to each key's final
/// state: set (in `changes`) or removed (in `removals`), never both.
#[derive(Default)]
struct EnvDelta {
    changes: Vec<(String, String)>,
    removals: Vec<String>,
}

impl EnvDelta {
    /// Fold `outcome`'s changes in, and apply them to `env` so the next
    /// script sees them.
    fn absorb(
        &mut self,
        outcome: &crate::scripting::ScriptOutcome,
        env: &mut HashMap<String, String>,
    ) {
        for (key, value) in &outcome.env_changes {
            self.forget(key);
            self.changes.push((key.clone(), value.clone()));
        }
        for key in &outcome.env_removals {
            self.forget(key);
            self.removals.push(key.clone());
        }
        outcome.apply_env(env);
    }

    /// Drop `key` from both lists, so its next operation alone counts.
    fn forget(&mut self, key: &str) {
        self.changes.retain(|(k, _)| k != key);
        self.removals.retain(|k| k != key);
    }
}

/// Execute an HTTP/GraphQL request including pre/post scripts and variable extraction.
/// Blocking: call from a background thread (for example std::thread::spawn).
/// A `cancel` before the response arrives ends it with
/// `ExecutionError::Interrupted`, shown as [`CANCELLED`].
pub fn execute(
    req: ExecutionRequest,
    cancel: &CancelToken,
) -> Result<ExecutionResult, ExecutionError> {
    let transport = Transport::of(&req);
    let mut url = req.url;
    let mut headers = req.headers;
    let mut body = req.body;
    let mut console_output: Vec<String> = Vec::new();
    let mut env = req.env_vars;
    let mut delta = EnvDelta::default();

    // 1. The pre script may change the URL, headers and body.
    if !req.pre_script.trim().is_empty() {
        let engine = ScriptEngine::new();

        let script_req = RequestData::new(&req.method, &url)
            .with_headers(headers.clone())
            .with_body(body.as_text().unwrap_or_default());
        let mut ctx = crate::scripting::ScriptContext::new()
            .with_request(script_req)
            .with_env(env.clone());

        let outcome = engine
            .run_pre_script(&req.pre_script, &mut ctx)
            .map_err(ExecutionError::PreScript)?;

        delta.absorb(&outcome, &mut env);
        console_output.extend(outcome.console_output);

        if let Some(new_url) = outcome.modified_request.url {
            url = new_url;
        }
        for (name, value) in outcome.modified_request.headers_to_set {
            headers.retain(|(k, _)| !k.eq_ignore_ascii_case(&name));
            headers.push((name, value));
        }
        for name in &outcome.modified_request.headers_to_remove {
            headers.retain(|(k, _)| !k.eq_ignore_ascii_case(name));
        }
        if let Some(new_body) = outcome.modified_request.body {
            body = ExecutionBody::Text(new_body);
        }
    }

    // 2. Execute HTTP
    let raw = run_cancellable(
        cancel,
        run_http(&url, &req.method, &headers, &body, &req.mode, transport),
    )?;

    // 3. The post script, then the tests.
    let mut test_results: Vec<TestResult> = Vec::new();
    if !req.post_script.trim().is_empty() || !req.tests.trim().is_empty() {
        let engine = ScriptEngine::new();
        let script_resp = ScriptResponseData::new(raw.status, &raw.status_text, raw.body.clone())
            .with_headers(raw.headers.clone())
            .with_time(raw.time.as_millis() as u64)
            .with_size(raw.size);
        let mut ctx = crate::scripting::ScriptContext::new().with_env(env.clone());
        ctx.set_response(script_resp);

        // A script failing after the response is in hand must not fail the
        // request: the user still wants the response, so the error goes to
        // the console instead.
        if !req.post_script.trim().is_empty() {
            match engine.run_post_script(&req.post_script, &mut ctx) {
                Ok(outcome) => {
                    delta.absorb(&outcome, &mut env);
                    console_output.extend(outcome.console_output);
                }
                Err(e) => console_output.push(format!("Post script error: {}", e)),
            }
        }
        if !req.tests.trim().is_empty() {
            match engine.run_tests(&req.tests, &mut ctx) {
                Ok(outcome) => {
                    console_output.extend(outcome.console_output);
                    test_results = outcome.test_results;
                }
                Err(e) => console_output.push(format!("Tests error: {}", e)),
            }
        }
    }

    // 4. Variable extraction via @set JSONPath annotations
    let mut extracted_vars: Vec<(String, String)> = Vec::new();
    let mut extraction_errors: Vec<String> = Vec::new();
    // Skipped when empty: extraction parses the whole body as JSON.
    if !req.variable_extractions.is_empty() {
        for r in chaining::extract_variables(&raw.body, &req.variable_extractions) {
            match r.error {
                None => extracted_vars.push((r.name, r.value)),
                Some(e) => extraction_errors.push(format!("@set {}: {}", r.name, e)),
            }
        }
    }

    Ok(ExecutionResult {
        status: raw.status,
        status_text: raw.status_text,
        headers: raw.headers,
        body: raw.body,
        time: raw.time,
        size: raw.size,
        test_results,
        console_output,
        env_changes: delta.changes,
        env_removals: delta.removals,
        extracted_vars,
        extraction_errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::mock_http_server::MockHttpServer;
    use http_parser::VariableExtraction;
    use std::time::Duration;

    /// A plain GET against `url` with everything optional left empty.
    fn request(url: String) -> ExecutionRequest {
        ExecutionRequest {
            method: "GET".to_string(),
            url,
            headers: Vec::new(),
            body: ExecutionBody::None,
            mode: ExecutionMode::Http,
            pre_script: String::new(),
            post_script: String::new(),
            tests: String::new(),
            env_vars: HashMap::new(),
            variable_extractions: Vec::new(),
            timeout_secs: 5,
            verify_ssl: true,
            impersonate_browser: false,
        }
    }

    /// A failed `@set` extraction must be reported via `extraction_errors`
    /// instead of silently vanishing from `extracted_vars`.
    #[test]
    fn test_failed_extraction_surfaces_in_extraction_errors() {
        let server = MockHttpServer::json(r#"{"items": [1, 2, 3]}"#);

        let req = ExecutionRequest {
            variable_extractions: vec![
                VariableExtraction {
                    name: "good".to_string(),
                    expression: "$.items[0]".to_string(),
                },
                VariableExtraction {
                    name: "bad".to_string(),
                    expression: "$.items[10]".to_string(),
                },
            ],
            ..request(server.url("/"))
        };

        let result = execute(req, &CancelToken::default()).expect("execute should succeed");

        assert_eq!(
            result.extracted_vars,
            vec![("good".to_string(), "1".to_string())]
        );
        assert_eq!(result.extraction_errors.len(), 1);
        assert!(result.extraction_errors[0].contains("bad"));
    }

    /// Everything a pre script changes must reach the wire: URL, headers
    /// (set and removed, ignoring case) and body.
    #[test]
    fn pre_script_edits_reach_the_wire() {
        let server = MockHttpServer::json("{}");
        let req = ExecutionRequest {
            method: "POST".to_string(),
            headers: vec![
                ("X-Drop-Me".to_string(), "old".to_string()),
                ("X-Keep".to_string(), "kept".to_string()),
            ],
            body: ExecutionBody::Text("original".to_string()),
            pre_script: format!(
                "request.setUrl('{}');\
                 request.setHeader('X-Added', 'added');\
                 request.removeHeader('x-drop-me');\
                 request.setBody('rewritten');\
                 console.log('pre ran');",
                server.url("/rewritten")
            ),
            ..request(server.url("/original"))
        };

        let result = execute(req, &CancelToken::default()).expect("execute");
        assert!(result.console_output.iter().any(|l| l.contains("pre ran")));

        let sent = server.only_request();
        assert_eq!(sent.target, "/rewritten");
        assert_eq!(sent.body, "rewritten");
        assert_eq!(sent.header("X-Added"), Some("added"));
        assert_eq!(sent.header("X-Keep"), Some("kept"));
        assert_eq!(sent.header("X-Drop-Me"), None);
    }

    /// A pre script that throws must abort before anything is sent: the
    /// request was never fully prepared.
    #[test]
    fn failing_pre_script_aborts_before_sending() {
        let server = MockHttpServer::json("{}");
        let req = ExecutionRequest {
            pre_script: "throw new Error('nope');".to_string(),
            ..request(server.url("/"))
        };
        let err = execute(req, &CancelToken::default()).expect_err("must not send");
        assert!(
            matches!(err, ExecutionError::PreScript(_)),
            "unhelpful error: {err}"
        );
        assert!(server.requests().is_empty(), "request was sent anyway");
    }

    #[test]
    fn post_script_env_changes_and_tests_are_reported() {
        let server = MockHttpServer::json(r#"{"id":7}"#);
        let req = ExecutionRequest {
            post_script: "env.set('id', String(response.json().id));".to_string(),
            tests: "expect(response.status).toBe(200);\nexpect(response.json().id).toBe(7);"
                .to_string(),
            ..request(server.url("/"))
        };

        let result = execute(req, &CancelToken::default()).expect("execute");
        assert_eq!(
            result.env_changes,
            vec![("id".to_string(), "7".to_string())]
        );
        assert_eq!(result.test_results.len(), 2);
        assert!(result.test_results.iter().all(|t| t.passed));
    }

    /// REGRESSION: the post script started from the request's env, so a
    /// value the pre script set read back stale.
    #[test]
    fn post_script_sees_pre_script_env_changes() {
        let server = MockHttpServer::json("{}");
        let req = ExecutionRequest {
            pre_script: "env.set('nonce', 'n1');".to_string(),
            post_script: "env.set('seen', env.get('nonce'));".to_string(),
            ..request(server.url("/"))
        };
        let result = execute(req, &CancelToken::default()).expect("execute");
        assert!(
            result
                .env_changes
                .contains(&("seen".to_string(), "n1".to_string())),
            "{:?}",
            result.env_changes
        );
    }

    /// REGRESSION: `env.remove` never reached the caller, and a remove
    /// after a set still persisted the set.
    #[test]
    fn env_removals_reach_the_result_in_script_order() {
        let server = MockHttpServer::json("{}");
        let req = ExecutionRequest {
            post_script: "env.set('a', '1'); env.remove('a'); env.remove('b'); env.set('b', '2');"
                .to_string(),
            ..request(server.url("/"))
        };
        let result = execute(req, &CancelToken::default()).expect("execute");
        assert_eq!(result.env_removals, vec!["a".to_string()]);
        assert_eq!(result.env_changes, vec![("b".to_string(), "2".to_string())]);
    }

    /// A post response script that blows up must not fail the request (the
    /// response is already in hand) but the error must still be reported,
    /// or a script with a typo looks the same as one that did nothing.
    #[test]
    fn broken_post_script_is_reported_without_failing_the_request() {
        let server = MockHttpServer::json("{}");
        let req = ExecutionRequest {
            post_script: "this is ( not valid javascript".to_string(),
            ..request(server.url("/"))
        };

        let result =
            execute(req, &CancelToken::default()).expect("response must still be delivered");
        assert_eq!(result.status, 200);
        assert!(
            result
                .console_output
                .iter()
                .any(|l| l.contains("Post script error")),
            "no diagnostic in console: {:?}",
            result.console_output
        );
    }

    /// Same for the tests block: a broken `@tests` script must not silently
    /// report "no tests ran".
    #[test]
    fn broken_tests_script_is_reported() {
        let server = MockHttpServer::json("{}");
        let req = ExecutionRequest {
            tests: "expect(response.nope.deep).toBe(1);".to_string(),
            ..request(server.url("/"))
        };

        let result =
            execute(req, &CancelToken::default()).expect("response must still be delivered");
        assert!(result.test_results.is_empty());
        assert!(
            result
                .console_output
                .iter()
                .any(|l| l.contains("Tests error")),
            "no diagnostic in console: {:?}",
            result.console_output
        );
    }

    /// A transport failure must surface as an error rather than a fabricated
    /// response.
    #[test]
    fn transport_failure_is_an_error() {
        let server = MockHttpServer::spawn(vec![String::new()]);
        execute(request(server.url("/")), &CancelToken::default())
            .expect_err("closed connection must error");
    }

    /// Cancelling a request the server is sitting on ends it at once, long
    /// before the server or the request timeout would.
    #[test]
    fn a_cancelled_request_returns_promptly() {
        let server = MockHttpServer::stalled();
        let token = CancelToken::default();
        let canceller = token.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            canceller.cancel();
        });

        let start = std::time::Instant::now();
        let err = execute(request(server.url("/")), &token).expect_err("must be cancelled");
        assert!(
            matches!(err, ExecutionError::Interrupted(Interrupted::Cancelled)),
            "{err}"
        );
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "took {:?}",
            start.elapsed()
        );
    }
}
