//! Collection runner: executes all requests in a folder sequentially.
//! Environment changes from each request carry forward to the next.

mod build;
mod collect;
pub mod data_driven;
mod error;

pub use error::RunError;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use async_channel::Sender;
use http_parser::Request;

use crate::execution::{self, CancelToken, ExecutionError, ExecutionResult};
use crate::scripting::trust::TrustStore;
use build::build_execution_request;
use collect::{Found, collect_requests};

/// Request timeout when the caller sets none.
const DEFAULT_TIMEOUT_SECS: u64 = 30;

/// Progress event sent through the channel during a run.
#[derive(Debug, Clone)]
pub enum RunProgress {
    /// Every request the run will make, in order, before the first starts.
    Queued { names: Vec<String> },
    /// A request is about to start.
    Starting {
        index: usize,
        total: usize,
        name: String,
    },
    /// A request completed.
    Completed {
        index: usize,
        result: RequestRunResult,
    },
    /// The whole run finished.
    Done,
}

/// Result for a single request in the collection run.
#[derive(Debug, Clone)]
pub struct RequestRunResult {
    /// The name the run lists it under.
    pub name: String,
    /// The `.http` file it came from.
    pub path: PathBuf,
    /// The response, or why there is none.
    pub result: Result<ExecutionResult, RunError>,
}

/// Transport settings every request of a run uses.
#[derive(Debug, Clone)]
pub struct RunSettings {
    /// Cap on each request, in seconds.
    pub timeout_secs: u64,
    /// Whether TLS certificates are checked.
    pub verify_ssl: bool,
}

impl Default for RunSettings {
    fn default() -> Self {
        Self {
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            verify_ssl: true,
        }
    }
}

/// Configuration for a collection run.
pub struct RunConfig {
    /// Folder whose requests run, subfolders included.
    pub collection_path: PathBuf,
    /// Variables the first request sees; later ones see earlier changes.
    pub env_vars: HashMap<String, String>,
    /// End the run at the first request that errors or fails a test.
    pub stop_on_failure: bool,
    /// Scripts the user agreed to run; any other script refuses its request.
    pub trust: TrustStore,
    /// Cancelling it ends the run: the request in flight is dropped and no
    /// further request starts.
    pub stop: CancelToken,
    /// Transport settings for every request.
    pub settings: RunSettings,
}

/// Send a progress `event`, logging rather than failing when the listener
/// is gone: the run finishes either way.
fn report<T>(tx: &Sender<T>, event: T) {
    if tx.send_blocking(event).is_err() {
        tracing::debug!("run progress dropped: nobody is listening");
    }
}

/// Refuse a request read from `path` whose scripts the user has not
/// trusted. A run has no one to ask, so it fails instead of prompting.
fn check_trusted(req: &Request, path: &Path, trust: &TrustStore) -> Result<(), RunError> {
    let scripts = &req.scripts;
    let texts = [&scripts.pre_script, &scripts.post_script, &scripts.tests];
    if trust
        .untrusted(texts.into_iter().flatten().map(String::as_str))
        .is_empty()
    {
        return Ok(());
    }
    Err(RunError::Untrusted {
        path: path.to_path_buf(),
    })
}

/// Fold one finished request's variable changes into the run's env.
fn carry_env(env: &mut HashMap<String, String>, res: &ExecutionResult) {
    for (k, v) in res.env_changes.iter().chain(&res.extracted_vars) {
        env.insert(k.clone(), v.clone());
    }
    for k in &res.env_removals {
        env.remove(k);
    }
}

/// Run one entry: refuse it when its file failed or its scripts are not
/// trusted, else send it on a thread of its own so a panic stays contained.
fn run_one(
    found: &Found,
    env: &HashMap<String, String>,
    config: &RunConfig,
) -> Result<ExecutionResult, RunError> {
    let req = found.request.as_ref().map_err(RunError::clone)?;
    check_trusted(req, &found.path, &config.trust)?;
    let exec_req = build_execution_request(req, env, &config.settings)?;
    let stop = config.stop.clone();
    let result = std::thread::spawn(move || execution::execute(exec_req, &stop))
        .join()
        .unwrap_or(Err(ExecutionError::Panicked))?;
    Ok(result)
}

/// Run all requests in a collection directory sequentially (blocking).
/// Call from a background thread; progress is sent over `tx`.
pub fn run_collection(config: RunConfig, tx: Sender<RunProgress>) {
    let requests = collect_requests(&config.collection_path);
    let total = requests.len();
    let mut env = config.env_vars.clone();
    let names = requests.iter().map(|found| found.name.clone()).collect();
    report(&tx, RunProgress::Queued { names });

    for (index, found) in requests.into_iter().enumerate() {
        if config.stop.is_cancelled() {
            break;
        }
        let name = found.name.clone();
        report(&tx, RunProgress::Starting { index, total, name });

        let result = run_one(&found, &env, &config);
        if let Ok(res) = &result {
            carry_env(&mut env, res);
        }
        let failed = result
            .as_ref()
            .map(|r| r.test_results.iter().any(|t| !t.passed))
            .unwrap_or(true);

        let Found { name, path, .. } = found;
        let result = RequestRunResult { name, path, result };
        report(&tx, RunProgress::Completed { index, result });

        if config.stop_on_failure && failed {
            break;
        }
    }

    report(&tx, RunProgress::Done);
}

#[cfg(test)]
mod tests {
    use super::build::substitute;
    use super::*;
    use crate::execution::mock_http_server::{MockHttpServer, json_response};
    use crate::test_support::TempDir;

    #[test]
    fn test_substitute() {
        let mut env = HashMap::new();
        env.insert(
            "base_url".to_string(),
            "https://api.example.com".to_string(),
        );
        env.insert("token".to_string(), "abc123".to_string());
        assert_eq!(
            substitute("{{base_url}}/users", &env),
            "https://api.example.com/users"
        );
        assert_eq!(substitute("Bearer {{token}}", &env), "Bearer abc123");
        assert_eq!(substitute("no vars here", &env), "no vars here");
    }

    /// Regression test: `substitute()` must perform substitution in a single
    /// pass over the original string rather than N sequential `.replace()`
    /// calls over the whole string. If a chained variable's value (for
    /// example one set via `@set` from a prior response, such as a template
    /// string an API returned) itself contains literal text shaped like
    /// `{{other_var}}`, that text must be used verbatim and must NOT be
    /// expanded again by a later key's pass. Previously this depended on
    /// `HashMap` iteration order (which key's pass ran "later"), a real bug
    /// for anyone reading the chain: a request later in it could send a
    /// corrupted or leaked value instead of the literal extracted string.
    #[test]
    fn test_substitute_does_not_cascade_into_value_containing_variable_syntax() {
        let mut env = HashMap::new();
        env.insert("secret".to_string(), "LEAKED".to_string());
        env.insert("token".to_string(), "{{secret}}".to_string());

        let result = substitute("Authorization: Bearer {{token}}", &env);
        // {{token}}'s literal value "{{secret}}" must be used verbatim, not
        // expanded again into the "secret" variable's value.
        assert_eq!(result, "Authorization: Bearer {{secret}}");
    }

    #[test]
    fn test_collect_requests_empty_dir() {
        let tmp = TempDir::new("protide_runner_test");
        assert!(collect_requests(tmp.path()).is_empty());
    }

    #[test]
    fn test_collect_requests_finds_http_files() {
        let tmp = TempDir::new("protide_runner_test");
        tmp.write("req.http", b"# @name myReq\nGET https://example.com\n");

        let requests = collect_requests(tmp.path());
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].name, "myReq");
    }

    /// Run `dir` with `trust` and return each request's result. The URL is
    /// a closed loopback port, so a request that does get sent fails fast
    /// without touching the network.
    fn config(dir: &Path, trust: TrustStore) -> RunConfig {
        RunConfig {
            collection_path: dir.to_path_buf(),
            env_vars: HashMap::new(),
            stop_on_failure: false,
            trust,
            stop: CancelToken::default(),
            settings: RunSettings::default(),
        }
    }

    /// Each request's result, its error as the text the user sees.
    fn run(dir: &Path, trust: TrustStore) -> Vec<Result<ExecutionResult, String>> {
        let (tx, rx) = async_channel::unbounded();
        run_collection(config(dir, trust), tx);
        std::iter::from_fn(|| rx.try_recv().ok())
            .filter_map(|event| match event {
                RunProgress::Completed { result, .. } => {
                    Some(result.result.map_err(|e| e.to_string()))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_value_set_by_one_request_reaches_the_next() {
        let server = MockHttpServer::spawn(vec![
            json_response(r#"{"token":"abc"}"#),
            json_response("{}"),
        ]);
        let tmp = TempDir::new("protide_runner_carry");
        tmp.write("a.http", b"# @set tok = $.token\nGET {{base}}/login\n");
        tmp.write("b.http", b"GET {{base}}/x/{{tok}}\n");
        let mut config = config(tmp.path(), TrustStore::default());
        config.env_vars = HashMap::from([("base".to_string(), server.url(""))]);
        let (tx, _rx) = async_channel::unbounded();
        run_collection(config, tx);
        let targets: Vec<String> = server.requests().into_iter().map(|r| r.target).collect();
        assert_eq!(targets, ["/login", "/x/abc"]);
    }

    /// REGRESSION: the runner only learned of a request when it started,
    /// so queued requests never showed.
    #[test]
    fn a_run_names_every_request_before_the_first_starts() {
        let tmp = TempDir::new("protide_runner_queued");
        tmp.write("a.http", b"# @name first\nGET http://127.0.0.1:1/\n");
        tmp.write("b.http", b"# @name second\nGET http://127.0.0.1:1/\n");
        let (tx, rx) = async_channel::unbounded();
        run_collection(config(tmp.path(), TrustStore::default()), tx);

        match rx.try_recv() {
            Ok(RunProgress::Queued { names }) => assert_eq!(names, ["first", "second"]),
            other => panic!("expected Queued first, got {other:?}"),
        }
    }

    /// REGRESSION: WebSocket, gRPC, Socket.IO and tRPC requests were sent
    /// as plain HTTP.
    #[test]
    fn a_request_of_another_protocol_is_reported_unsupported() {
        let tmp = TempDir::new("protide_runner_protocol");
        tmp.write(
            "ws.http",
            b"# @protocol websocket\nGET http://127.0.0.1:1/\n",
        );
        let results = run(tmp.path(), TrustStore::default());
        let err = results[0].as_ref().unwrap_err();
        assert!(err.contains("not supported"), "{err}");
    }

    /// REGRESSION: Stop only stopped the panel listening; the core kept
    /// sending every request.
    #[test]
    fn a_stopped_run_sends_nothing_more() {
        let tmp = TempDir::new("protide_runner_stop");
        tmp.write("a.http", b"GET http://127.0.0.1:1/\n");
        let (tx, rx) = async_channel::unbounded();
        let stop = CancelToken::default();
        stop.cancel();
        let config = RunConfig {
            stop,
            ..config(tmp.path(), TrustStore::default())
        };
        run_collection(config, tx);
        let events: Vec<RunProgress> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert!(
            !events.iter().any(|e| matches!(
                e,
                RunProgress::Starting { .. } | RunProgress::Completed { .. }
            )),
            "{events:?}"
        );
        assert!(matches!(events.last(), Some(RunProgress::Done)));
    }

    /// REGRESSION: a file that failed to parse vanished from the run.
    #[test]
    fn an_unparsable_file_is_reported() {
        let tmp = TempDir::new("protide_runner_unparsable");
        tmp.write("bad.http", b"GET\n# a comment\n");
        let results = run(tmp.path(), TrustStore::default());
        let err = results[0].as_ref().unwrap_err();
        assert!(err.contains("bad.http"), "{err}");
    }

    /// REGRESSION: a symlink to a parent folder recursed until the stack
    /// overflowed.
    #[cfg(unix)]
    #[test]
    fn a_symlink_loop_is_walked_once() {
        let tmp = TempDir::new("protide_runner_symlink");
        tmp.write("a.http", b"GET http://127.0.0.1:1/\n");
        std::os::unix::fs::symlink(tmp.path(), tmp.path().join("loop")).expect("symlink");
        assert_eq!(collect_requests(tmp.path()).len(), 1);
    }

    /// REGRESSION: a GraphQL body that was not JSON was dropped and an
    /// empty query sent.
    #[test]
    fn an_invalid_graphql_body_is_an_error() {
        let tmp = TempDir::new("protide_runner_graphql");
        tmp.write(
            "q.http",
            b"# @protocol graphql\nPOST http://127.0.0.1:1/\n\n{not json\n",
        );
        let results = run(tmp.path(), TrustStore::default());
        let err = results[0].as_ref().unwrap_err();
        assert!(err.contains("GraphQL"), "{err}");
    }

    /// REGRESSION: header names kept their `{{var}}` while the UI
    /// substitutes them, and the timeout was fixed at 30 s.
    #[test]
    fn header_names_are_substituted_and_settings_come_from_the_caller() {
        let req = &http_parser::parse("GET http://h/\n{{name}}: v\n").expect("parse")[0];
        let env = HashMap::from([("name".to_string(), "X-Key".to_string())]);
        let settings = RunSettings {
            timeout_secs: 7,
            verify_ssl: false,
        };
        let exec = build_execution_request(req, &env, &settings).expect("build");
        assert_eq!(exec.headers, vec![("X-Key".to_string(), "v".to_string())]);
        assert_eq!((exec.timeout_secs, exec.verify_ssl), (7, false));
    }

    const SCRIPTED: &str = "GET http://127.0.0.1:1/\n\n# @pre-script\nenv.set('ran', 'yes');\n";

    #[test]
    fn an_untrusted_script_refuses_its_request_naming_the_file() {
        let tmp = TempDir::new("protide_runner_untrusted");
        let file = tmp.write("shared.http", SCRIPTED.as_bytes());

        let results = run(tmp.path(), TrustStore::default());
        let err = results[0].as_ref().unwrap_err();
        assert!(err.contains("Untrusted script"), "{err}");
        assert!(err.contains(&file.display().to_string()), "{err}");
    }

    #[test]
    fn a_trusted_script_lets_its_request_run() {
        let tmp = TempDir::new("protide_runner_trusted");
        tmp.write("shared.http", SCRIPTED.as_bytes());
        let found = collect_requests(tmp.path()).remove(0);
        let script = found.request.expect("parse").scripts.pre_script;
        let mut trust = TrustStore::default();
        trust.trust(&script.unwrap()).unwrap();

        let results = run(tmp.path(), trust);
        if let Err(err) = &results[0] {
            assert!(!err.contains("Untrusted script"), "{err}");
        }
    }
}
