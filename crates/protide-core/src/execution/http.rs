//! One HTTP or GraphQL request on the wire, without scripts.

use std::time::{Duration, Instant};

use super::{
    ExecutionBody, ExecutionError, ExecutionMode, ExecutionRequest, FormPart, FormPartValue,
    add_default_header,
};
use crate::{CONTENT_TYPE, JSON_MIME};

/// Sent when neither the user nor the browser profile sets a User-Agent;
/// some APIs reject requests without one.
const USER_AGENT: &str = concat!("Protide/", env!("CARGO_PKG_VERSION"));

/// Chrome 131 browser header fingerprint (Windows, en-US), applied with
/// [`HeaderProfile::Chrome`]. A header the user sets keeps its value.
const CHROME_PROFILE: &[(&str, &str)] = &[
    (
        "User-Agent",
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
    ),
    (
        "Accept",
        "text/html,application/xhtml+xml,application/xml;q=0.9,image/avif,image/webp,image/apng,*/*;q=0.8,application/signed-exchange;v=b3;q=0.7",
    ),
    ("Accept-Language", "en-US,en;q=0.9"),
    ("Accept-Encoding", "gzip, deflate, br, zstd"),
    (
        "sec-ch-ua",
        "\"Google Chrome\";v=\"131\", \"Chromium\";v=\"131\", \"Not_A Brand\";v=\"24\"",
    ),
    ("sec-ch-ua-mobile", "?0"),
    ("sec-ch-ua-platform", "\"Windows\""),
    ("Upgrade-Insecure-Requests", "1"),
    ("sec-fetch-dest", "document"),
    ("sec-fetch-mode", "navigate"),
    ("sec-fetch-site", "none"),
    ("sec-fetch-user", "?1"),
];

/// Raw HTTP response before scripting/extraction
#[derive(Debug)]
pub struct RawResponse {
    /// HTTP status code.
    pub status: u16,
    /// Reason phrase for `status`.
    pub status_text: String,
    /// Headers in wire order.
    pub headers: Vec<(String, String)>,
    /// Body as text.
    pub body: String,
    /// Time from send to the whole body.
    pub time: Duration,
    /// Body size in bytes.
    pub size: usize,
}

/// Whether TLS certificates are checked.
#[derive(Debug, Clone, Copy)]
pub(crate) enum TlsCheck {
    Verify,
    /// Accept any certificate, for self signed test servers.
    Skip,
}

/// Which default headers a request carries.
#[derive(Debug, Clone, Copy)]
pub(crate) enum HeaderProfile {
    /// Only the user's headers and a Protide User-Agent.
    Own,
    /// Chrome's browser headers under the user's own.
    Chrome,
}

/// How a request travels, apart from what it says.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Transport {
    pub timeout_secs: u64,
    pub tls: TlsCheck,
    pub profile: HeaderProfile,
}

impl Transport {
    /// The transport `req` asks for.
    pub(crate) fn of(req: &ExecutionRequest) -> Self {
        Self {
            timeout_secs: req.timeout_secs,
            tls: if req.verify_ssl {
                TlsCheck::Verify
            } else {
                TlsCheck::Skip
            },
            profile: if req.impersonate_browser {
                HeaderProfile::Chrome
            } else {
                HeaderProfile::Own
            },
        }
    }
}

/// `(url, headers, body)` as resolved for the wire by [`resolve_request`].
type ResolvedRequest = (String, Vec<(String, String)>, ExecutionBody);

/// Resolve URL, headers, and body for the given execution mode.
/// GraphQL wraps the query into a JSON body and injects Content-Type.
/// Errors if `variables` holds text that is not valid JSON; blank sends `{}`.
fn resolve_request(
    url: &str,
    headers: &[(String, String)],
    body: &ExecutionBody,
    mode: &ExecutionMode,
) -> Result<ResolvedRequest, ExecutionError> {
    match mode {
        ExecutionMode::GraphQL {
            query,
            variables,
            operation_name,
        } => {
            let vars: serde_json::Value = if variables.trim().is_empty() {
                serde_json::json!({})
            } else {
                serde_json::from_str(variables).map_err(ExecutionError::GraphQlVariables)?
            };
            let mut gql_body = serde_json::json!({
                "query": query,
                "variables": vars,
            });
            if let Some(op) = operation_name
                && !op.is_empty()
            {
                gql_body["operationName"] = serde_json::Value::String(op.clone());
            }
            let mut hdrs = headers.to_vec();
            add_default_header(&mut hdrs, CONTENT_TYPE, JSON_MIME);
            Ok((
                url.to_string(),
                hdrs,
                ExecutionBody::Text(gql_body.to_string()),
            ))
        }
        ExecutionMode::Http => Ok((url.to_string(), headers.to_vec(), body.clone())),
    }
}

/// Build the header list for a request with the Chrome browser profile prepended.
/// The user's own headers override matching profile entries, so explicit
/// values win.
fn apply_browser_profile(user_headers: &[(String, String)]) -> Vec<(String, String)> {
    let mut result: Vec<(String, String)> = CHROME_PROFILE
        .iter()
        .filter(|(name, _)| {
            !user_headers
                .iter()
                .any(|(k, _)| k.eq_ignore_ascii_case(name))
        })
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    result.extend_from_slice(user_headers);
    result
}

/// An error's message followed by every source in its chain. reqwest's own
/// message hides the cause ("error sending request" without "connection
/// refused"), so the chain is the only place the user can see it. A source
/// already quoted by the message so far is skipped.
fn error_chain(err: &(dyn std::error::Error + 'static)) -> String {
    let mut msg = err.to_string();
    let mut source = err.source();
    while let Some(cause) = source {
        let text = cause.to_string();
        if !msg.contains(&text) {
            msg.push_str(": ");
            msg.push_str(&text);
        }
        source = cause.source();
    }
    msg
}

/// Describe a failed send. A builder error means the URL could not be used,
/// which reqwest reports only as "builder error".
fn describe_send_error(err: &reqwest::Error, url: &str) -> ExecutionError {
    if err.is_builder() {
        ExecutionError::InvalidUrl {
            url: url.to_string(),
            detail: error_chain(err),
        }
    } else {
        ExecutionError::Send(error_chain(err))
    }
}

/// The multipart form for `parts`. A file that can't be opened aborts the
/// request: dropping the part would send a request that looks successful
/// but is missing the attachment.
async fn build_form(parts: &[FormPart]) -> Result<reqwest::multipart::Form, ExecutionError> {
    let mut form = reqwest::multipart::Form::new();
    for part in parts {
        form = match &part.value {
            FormPartValue::Text(v) => form.text(part.name.clone(), v.clone()),
            FormPartValue::File(path) => {
                let file_part = reqwest::multipart::Part::file(path)
                    .await
                    .map_err(|source| ExecutionError::Attach {
                        path: path.clone(),
                        source,
                    })?;
                form.part(part.name.clone(), file_part)
            }
        };
    }
    Ok(form)
}

/// Execute an HTTP (or GraphQL over HTTP) request. Dropping the future
/// closes its connection, which is how a request is cancelled.
pub(crate) async fn run_http(
    url: &str,
    method: &str,
    headers: &[(String, String)],
    body: &ExecutionBody,
    mode: &ExecutionMode,
    transport: Transport,
) -> Result<RawResponse, ExecutionError> {
    let start = Instant::now();
    let (resolved_url, mut resolved_headers, resolved_body) =
        resolve_request(url, headers, body, mode)?;

    if let HeaderProfile::Chrome = transport.profile {
        resolved_headers = apply_browser_profile(&resolved_headers);
    }
    add_default_header(&mut resolved_headers, "User-Agent", USER_AGENT);

    let req_method =
        reqwest::Method::from_bytes(method.as_bytes()).map_err(|e| ExecutionError::Method {
            method: method.to_string(),
            reason: e.to_string(),
        })?;

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(transport.timeout_secs))
        .danger_accept_invalid_certs(matches!(transport.tls, TlsCheck::Skip))
        .build()
        .map_err(|e| ExecutionError::Client(error_chain(&e)))?;
    let mut req_builder = client.request(req_method, &resolved_url);

    let is_multipart = matches!(resolved_body, ExecutionBody::Multipart(_));
    for (key, value) in &resolved_headers {
        // reqwest writes the multipart type itself, with its boundary.
        if is_multipart && key.eq_ignore_ascii_case(CONTENT_TYPE) {
            continue;
        }
        req_builder = req_builder.header(key.as_str(), value.as_str());
    }

    match &resolved_body {
        ExecutionBody::None => {}
        ExecutionBody::Text(s) => {
            req_builder = req_builder.body(s.clone());
        }
        ExecutionBody::Binary(bytes) => {
            req_builder = req_builder.body(bytes.clone());
        }
        ExecutionBody::Multipart(parts) => {
            req_builder = req_builder.multipart(build_form(parts).await?);
        }
    }

    let response = req_builder
        .send()
        .await
        .map_err(|e| describe_send_error(&e, &resolved_url))?;
    let elapsed = start.elapsed();
    let status = response.status().as_u16();
    let status_text = status_text(status).to_string();
    let resp_headers: Vec<(String, String)> = response
        .headers()
        .iter()
        .map(|(k, v)| {
            (
                k.to_string(),
                String::from_utf8_lossy(v.as_bytes()).into_owned(),
            )
        })
        .collect();
    let body_str = response
        .text()
        .await
        .map_err(|e| ExecutionError::Body(error_chain(&e)))?;
    let size = body_str.len();

    Ok(RawResponse {
        status,
        status_text,
        headers: resp_headers,
        body: body_str,
        time: elapsed,
        size,
    })
}

/// The reason phrase for `status`, "Unknown" for a code with none.
pub fn status_text(status: u16) -> &'static str {
    reqwest::StatusCode::from_u16(status)
        .ok()
        .and_then(|code| code.canonical_reason())
        .unwrap_or("Unknown")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::mock_http_server::{MockHttpServer, STALL_HOLD, json_response, response};
    use crate::execution::{CancelToken, FormPart, run_cancellable};
    use crate::test_support::TempDir;

    /// Send a plain HTTP request with the defaults every test wants:
    /// a short timeout, TLS verification on, no browser impersonation.
    fn send(
        url: &str,
        method: &str,
        headers: &[(String, String)],
        body: &ExecutionBody,
    ) -> Result<RawResponse, String> {
        block(run_http(
            url,
            method,
            headers,
            body,
            &ExecutionMode::Http,
            transport(5, HeaderProfile::Own),
        ))
    }

    /// Verified TLS, `timeout_secs` and `profile`.
    fn transport(timeout_secs: u64, profile: HeaderProfile) -> Transport {
        Transport {
            timeout_secs,
            tls: TlsCheck::Verify,
            profile,
        }
    }

    /// Run `work` to completion; nothing in these tests cancels. The error
    /// comes back as the text the user would see.
    fn block<T>(work: impl Future<Output = Result<T, ExecutionError>>) -> Result<T, String> {
        run_cancellable(&CancelToken::default(), work).map_err(|e| e.to_string())
    }

    fn hdr(k: &str, v: &str) -> (String, String) {
        (k.to_string(), v.to_string())
    }

    #[test]
    fn sends_method_target_and_headers_verbatim() {
        let server = MockHttpServer::json("{}");
        let headers = vec![hdr("X-Custom", "abc"), hdr("Accept", "application/json")];
        send(
            &server.url("/users/1"),
            "DELETE",
            &headers,
            &ExecutionBody::None,
        )
        .expect("send");

        let req = server.only_request();
        assert_eq!(req.method, "DELETE");
        assert_eq!(req.target, "/users/1");
        assert_eq!(req.header("X-Custom"), Some("abc"));
        assert_eq!(req.header("Accept"), Some("application/json"));
        assert_eq!(req.body, "");
    }

    #[test]
    fn sends_a_default_user_agent_unless_the_user_set_one() {
        let server = MockHttpServer::json("{}");
        send(&server.url("/"), "GET", &[], &ExecutionBody::None).expect("send");
        let expected = format!("Protide/{}", env!("CARGO_PKG_VERSION"));
        assert_eq!(server.only_request().header("User-Agent"), Some(&*expected));

        let server = MockHttpServer::json("{}");
        let headers = vec![hdr("user-agent", "mine/1")];
        send(&server.url("/"), "GET", &headers, &ExecutionBody::None).expect("send");
        assert_eq!(
            server.only_request().header_values("User-Agent"),
            vec!["mine/1"]
        );
    }

    /// Query strings carry API keys for query auth, so they must reach the
    /// wire byte for byte, percent encoding and all.
    #[test]
    fn preserves_query_string_and_percent_encoding() {
        let server = MockHttpServer::json("{}");
        let target = "/search?api_key=k%2Fey%3D&q=hello%20world&empty=&flag";
        send(&server.url(target), "GET", &[], &ExecutionBody::None).expect("send");
        assert_eq!(server.only_request().target, target);
    }

    /// Duplicate header names (Cookie, Set-Cookie style) must all be sent,
    /// not collapsed to the last one.
    #[test]
    fn sends_repeated_headers_once_each() {
        let server = MockHttpServer::json("{}");
        let headers = vec![hdr("X-Tag", "one"), hdr("X-Tag", "two")];
        send(&server.url("/"), "GET", &headers, &ExecutionBody::None).expect("send");
        assert_eq!(server.only_request().header_values("X-Tag"), ["one", "two"]);
    }

    /// This layer receives values that the caller has already substituted; an
    /// unresolved `{{var}}` must be passed through untouched rather than being
    /// mangled or dropped, so the failure is visible to the user.
    #[test]
    fn passes_unsubstituted_variable_placeholder_through() {
        let server = MockHttpServer::json("{}");
        let headers = vec![hdr("Authorization", "Bearer {{token}}")];
        send(&server.url("/"), "GET", &headers, &ExecutionBody::None).expect("send");
        assert_eq!(
            server.only_request().header("Authorization"),
            Some("Bearer {{token}}")
        );
    }

    #[test]
    fn rejects_invalid_http_method() {
        let err = send(
            "http://127.0.0.1:1/",
            "BAD METHOD",
            &[],
            &ExecutionBody::None,
        )
        .expect_err("invalid method must error");
        assert!(err.contains("BAD METHOD"), "unhelpful error: {err}");
    }

    #[test]
    fn rejects_unparsable_url() {
        let err =
            send("not-a-url", "GET", &[], &ExecutionBody::None).expect_err("bad URL must error");
        assert!(
            err.starts_with("Invalid URL 'not-a-url'"),
            "a builder error must name the invalid URL, got: {err}"
        );
    }

    #[test]
    fn connection_error_includes_its_cause() {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .expect("bind a free port")
            .port();
        let url = format!("http://127.0.0.1:{port}/");
        let err = send(&url, "GET", &[], &ExecutionBody::None).expect_err("closed port must error");
        assert!(
            err.to_lowercase().contains("refused"),
            "the source chain must reach the OS cause, got: {err}"
        );
    }

    #[derive(Debug)]
    struct Layer(&'static str, Option<Box<Layer>>);

    impl std::fmt::Display for Layer {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(self.0)
        }
    }

    impl std::error::Error for Layer {
        fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
            self.1.as_deref().map(|e| e as _)
        }
    }

    #[test]
    fn error_chain_joins_every_source_and_skips_repeats() {
        let err = Layer(
            "send failed: io",
            Some(Box::new(Layer(
                "io",
                Some(Box::new(Layer("connection refused", None))),
            ))),
        );
        assert_eq!(error_chain(&err), "send failed: io: connection refused");
    }

    #[test]
    fn sends_text_body_with_length_and_content_type() {
        let server = MockHttpServer::json("{}");
        let headers = vec![hdr("Content-Type", "application/json")];
        let body = ExecutionBody::Text(r#"{"name":"Ada"}"#.to_string());
        send(&server.url("/users"), "POST", &headers, &body).expect("send");

        let req = server.only_request();
        assert_eq!(req.method, "POST");
        assert_eq!(req.body, r#"{"name":"Ada"}"#);
        assert_eq!(req.header("Content-Type"), Some("application/json"));
        assert_eq!(req.header("Content-Length"), Some("14"));
    }

    /// A UTF-8 body's length must count bytes, not characters, or the
    /// server truncates it.
    #[test]
    fn sends_multibyte_body_with_byte_length() {
        let server = MockHttpServer::json("{}");
        let body = ExecutionBody::Text("{\"t\":\"héllo — 日本\"}".to_string());
        send(&server.url("/"), "POST", &[], &body).expect("send");

        let req = server.only_request();
        assert_eq!(req.body, "{\"t\":\"héllo — 日本\"}");
        assert_eq!(
            req.header("Content-Length").map(str::to_string),
            Some(req.body.len().to_string())
        );
    }

    #[test]
    fn sends_binary_body_verbatim() {
        let server = MockHttpServer::json("{}");
        let body = ExecutionBody::Binary(b"\x01\x02rawbytes".to_vec());
        send(&server.url("/"), "PUT", &[], &body).expect("send");
        assert_eq!(server.only_request().body, "\u{1}\u{2}rawbytes");
    }

    #[test]
    fn none_body_sends_no_payload() {
        let server = MockHttpServer::json("{}");
        send(&server.url("/"), "POST", &[], &ExecutionBody::None).expect("send");
        assert_eq!(server.only_request().body, "");
    }

    /// Multipart bodies must carry the generated boundary; a Content-Type
    /// the user set has to be dropped or the boundary parameter is lost and
    /// the server can't parse the payload.
    #[test]
    fn multipart_overrides_user_content_type_and_sends_parts() {
        let server = MockHttpServer::json("{}");
        let dir = TempDir::new("protide_http_multipart");
        let file = dir.write("note.txt", b"file-contents");

        let headers = vec![hdr("Content-Type", "application/json")];
        let body = ExecutionBody::Multipart(vec![
            FormPart {
                name: "field".to_string(),
                value: FormPartValue::Text("value".to_string()),
            },
            FormPart {
                name: "upload".to_string(),
                value: FormPartValue::File(file),
            },
        ]);
        send(&server.url("/upload"), "POST", &headers, &body).expect("send");

        let req = server.only_request();
        let content_type = req.header("Content-Type").expect("content-type");
        assert!(
            content_type.starts_with("multipart/form-data; boundary="),
            "unexpected content-type: {content_type}"
        );
        assert_eq!(req.header_values("Content-Type").len(), 1);
        assert!(req.body.contains(r#"name="field""#), "body: {}", req.body);
        assert!(req.body.contains("value"));
        assert!(req.body.contains(r#"filename="note.txt""#));
        assert!(req.body.contains("file-contents"));
    }

    /// A multipart part whose file can't be opened must fail the request.
    /// Silently dropping it would send a request that looks fine but is
    /// missing the attachment entirely.
    #[test]
    fn multipart_missing_file_fails_the_request() {
        let dir = TempDir::new("protide_http_missing");
        let missing = dir.path().join("nope.bin");
        let body = ExecutionBody::Multipart(vec![FormPart {
            name: "upload".to_string(),
            value: FormPartValue::File(missing),
        }]);
        let err = send("http://127.0.0.1:1/", "POST", &[], &body)
            .expect_err("missing attachment must error");
        assert!(err.contains("nope.bin"), "unhelpful error: {err}");
    }

    #[test]
    fn graphql_wraps_query_and_injects_json_content_type() {
        let server = MockHttpServer::json(r#"{"data":{}}"#);
        let mode = ExecutionMode::GraphQL {
            query: "query Q { me { id } }".to_string(),
            variables: r#"{"id":1}"#.to_string(),
            operation_name: Some("Q".to_string()),
        };
        block(run_http(
            &server.url("/graphql"),
            "POST",
            &[],
            &ExecutionBody::None,
            &mode,
            transport(5, HeaderProfile::Own),
        ))
        .expect("send");

        let req = server.only_request();
        assert_eq!(req.header("Content-Type"), Some("application/json"));
        let sent: serde_json::Value = serde_json::from_str(&req.body).expect("valid JSON body");
        assert_eq!(sent["query"], "query Q { me { id } }");
        assert_eq!(sent["variables"]["id"], 1);
        assert_eq!(sent["operationName"], "Q");
    }

    #[test]
    fn graphql_defaults_variables_to_empty_object() {
        let (_, headers, body) = resolve_request(
            "http://example.invalid/",
            &[],
            &ExecutionBody::None,
            &ExecutionMode::GraphQL {
                query: "{ me }".to_string(),
                variables: "   ".to_string(),
                operation_name: None,
            },
        )
        .expect("resolve");

        let sent: serde_json::Value =
            serde_json::from_str(&body.as_text().expect("text body")).expect("valid JSON");
        assert_eq!(sent["variables"], serde_json::json!({}));
        assert!(sent.get("operationName").is_none());
        assert_eq!(headers, vec![hdr("Content-Type", "application/json")]);
    }

    #[test]
    fn graphql_rejects_invalid_variables_json() {
        let err = resolve_request(
            "http://example.invalid/",
            &[],
            &ExecutionBody::None,
            &ExecutionMode::GraphQL {
                query: "{ me }".to_string(),
                variables: "{not json".to_string(),
                operation_name: None,
            },
        )
        .expect_err("invalid variables must error");
        assert!(
            matches!(err, ExecutionError::GraphQlVariables(_)),
            "unhelpful error: {err}"
        );
    }

    /// An explicit Content-Type (e.g. `application/graphql+json`) must win
    /// over the injected default, and must not be duplicated.
    #[test]
    fn graphql_keeps_user_content_type() {
        let user = vec![hdr("content-type", "application/graphql+json")];
        let (_, headers, _) = resolve_request(
            "http://example.invalid/",
            &user,
            &ExecutionBody::None,
            &ExecutionMode::GraphQL {
                query: "{ me }".to_string(),
                variables: String::new(),
                operation_name: None,
            },
        )
        .expect("resolve");
        assert_eq!(headers, user);
    }

    #[test]
    fn graphql_omits_empty_operation_name() {
        let (_, _, body) = resolve_request(
            "http://example.invalid/",
            &[],
            &ExecutionBody::None,
            &ExecutionMode::GraphQL {
                query: "{ me }".to_string(),
                variables: String::new(),
                operation_name: Some(String::new()),
            },
        )
        .expect("resolve");
        let sent: serde_json::Value =
            serde_json::from_str(&body.as_text().expect("text body")).expect("valid JSON");
        assert!(sent.get("operationName").is_none());
    }

    #[test]
    fn http_mode_passes_url_headers_and_body_through() {
        let headers = vec![hdr("A", "1")];
        let (url, resolved, body) = resolve_request(
            "http://example.invalid/x",
            &headers,
            &ExecutionBody::Text("raw".into()),
            &ExecutionMode::Http,
        )
        .expect("resolve");
        assert_eq!(url, "http://example.invalid/x");
        assert_eq!(resolved, headers);
        assert_eq!(body.as_text().as_deref(), Some("raw"));
    }

    #[test]
    fn browser_profile_is_applied_but_user_headers_win() {
        let server = MockHttpServer::json("{}");
        let headers = vec![hdr("user-agent", "protide-test/1.0")];
        block(run_http(
            &server.url("/"),
            "GET",
            &headers,
            &ExecutionBody::None,
            &ExecutionMode::Http,
            transport(5, HeaderProfile::Chrome),
        ))
        .expect("send");

        let req = server.only_request();
        assert_eq!(req.header_values("User-Agent"), ["protide-test/1.0"]);
        assert_eq!(req.header("Accept-Language"), Some("en-US,en;q=0.9"));
        assert_eq!(req.header("sec-ch-ua-mobile"), Some("?0"));
    }

    #[test]
    fn browser_profile_is_absent_when_not_impersonating() {
        let server = MockHttpServer::json("{}");
        send(&server.url("/"), "GET", &[], &ExecutionBody::None).expect("send");
        assert_eq!(server.only_request().header("sec-ch-ua-mobile"), None);
    }

    #[test]
    fn apply_browser_profile_dedupes_case_insensitively() {
        let user = vec![hdr("ACCEPT", "text/plain")];
        let merged = apply_browser_profile(&user);
        let accepts: Vec<&str> = merged
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("accept"))
            .map(|(_, v)| v.as_str())
            .collect();
        assert_eq!(accepts, ["text/plain"]);
        assert_eq!(merged.len(), CHROME_PROFILE.len());
    }

    #[test]
    fn reports_status_headers_body_and_size() {
        let body = r#"{"ok":true}"#;
        let server = MockHttpServer::spawn(vec![response(
            201,
            &[("Content-Type", "application/json"), ("X-Trace", "t-1")],
            body,
        )]);
        let resp = send(&server.url("/"), "POST", &[], &ExecutionBody::None).expect("send");

        assert_eq!(resp.status, 201);
        assert_eq!(resp.status_text, "Created");
        assert_eq!(resp.body, body);
        assert_eq!(resp.size, body.len());
        assert!(resp.time < Duration::from_secs(5), "time: {:?}", resp.time);
        assert_eq!(
            resp.headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("x-trace"))
                .map(|(_, v)| v.as_str()),
            Some("t-1")
        );
    }

    /// An HTTP error status is a successful exchange, not a transport error:
    /// the body must still be delivered so the user can read the error.
    #[test]
    fn error_status_is_returned_with_body_not_as_error() {
        let server = MockHttpServer::spawn(vec![response(500, &[], "boom")]);
        let resp = send(&server.url("/"), "GET", &[], &ExecutionBody::None).expect("send");
        assert_eq!(resp.status, 500);
        assert_eq!(resp.status_text, "Internal Server Error");
        assert_eq!(resp.body, "boom");
    }

    /// REGRESSION: a body cut off midway came back as a success with an
    /// empty body.
    #[test]
    fn a_truncated_body_is_an_error() {
        let head = "HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\nshort";
        let server = MockHttpServer::spawn(vec![head.to_string()]);
        send(&server.url("/"), "GET", &[], &ExecutionBody::None)
            .expect_err("a body shorter than its Content-Length must error");
    }

    /// REGRESSION: the browser profile asks for gzip, but the client could
    /// not decompress, so the body arrived as binary garbage.
    #[test]
    fn a_gzip_body_is_decompressed() {
        use std::io::Write;
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(b"hello").expect("gzip");
        let body = encoder.finish().expect("gzip");
        let mut reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        reply.extend_from_slice(&body);
        let server = MockHttpServer::spawn_raw(vec![reply]);

        let resp = block(run_http(
            &server.url("/"),
            "GET",
            &[],
            &ExecutionBody::None,
            &ExecutionMode::Http,
            transport(5, HeaderProfile::Chrome),
        ))
        .expect("send");
        assert_eq!(resp.body, "hello");
    }

    #[test]
    fn connection_closed_without_response_is_an_error() {
        let server = MockHttpServer::spawn(vec![String::new()]);
        send(&server.url("/"), "GET", &[], &ExecutionBody::None)
            .expect_err("closed connection must error");
    }

    /// A server that accepts but never answers must be cut off by the
    /// configured timeout rather than hanging the request thread.
    #[test]
    fn honours_request_timeout() {
        let server = MockHttpServer::stalled();
        let start = Instant::now();
        let err = block(run_http(
            &server.url("/"),
            "GET",
            &[],
            &ExecutionBody::None,
            &ExecutionMode::Http,
            transport(1, HeaderProfile::Own),
        ))
        .expect_err("must time out");
        // Finishing before the server gives up proves the 1 s timeout cut
        // the request, not the server closing it.
        assert!(
            start.elapsed() < STALL_HOLD,
            "took {:?}: {err}",
            start.elapsed()
        );
    }

    #[test]
    fn follows_redirect_to_final_response() {
        let server = MockHttpServer::spawn(vec![
            response(302, &[("Location", "/final")], ""),
            json_response(r#"{"done":true}"#),
        ]);
        let resp = send(&server.url("/start"), "GET", &[], &ExecutionBody::None).expect("send");

        assert_eq!(resp.status, 200);
        assert_eq!(resp.body, r#"{"done":true}"#);
        let reqs = server.requests();
        assert_eq!(reqs.len(), 2);
        assert_eq!(reqs[0].target, "/start");
        assert_eq!(reqs[1].target, "/final");
    }

    /// Credentials must not follow a redirect to a different origin - that
    /// would hand the user's token to whatever host the server names.
    #[test]
    fn does_not_forward_authorization_across_origins() {
        let target = MockHttpServer::json(r#"{"leak":"check"}"#);
        let origin = MockHttpServer::spawn(vec![response(
            302,
            &[("Location", target.url("/final").as_str())],
            "",
        )]);

        let headers = vec![hdr("Authorization", "Bearer super-secret")];
        send(&origin.url("/start"), "GET", &headers, &ExecutionBody::None).expect("send");

        let forwarded = target.only_request();
        assert_eq!(
            forwarded.header("Authorization"),
            None,
            "Authorization leaked to a different origin across a redirect"
        );
    }

    #[test]
    fn status_text_names_known_codes_and_falls_back() {
        assert_eq!(status_text(404), "Not Found");
        assert_eq!(status_text(599), "Unknown");
    }
}
