//! tRPC protocol support: the tRPC v10/v11 HTTP adapter.
//!
//! Procedure field format: "mutation.proc.name" or "query.proc.name"
//! The prefix determines the HTTP method; the suffix is appended to the base URL.

use std::time::Duration;

pub use super::trpc_error::TrpcError;
use crate::{CONTENT_TYPE, JSON_MIME};

/// Characters of a reply that is not JSON shown in the error.
const PREVIEW_CHARS: usize = 300;

/// Cap on a whole tRPC call.
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Cap on each schema URL tried.
const SCHEMA_TIMEOUT: Duration = Duration::from_secs(10);

/// The start of `body`, cut on a character boundary: a byte slice would
/// panic inside a multibyte character.
fn preview(body: &str) -> String {
    body.chars().take(PREVIEW_CHARS).collect()
}

/// Execute a tRPC call.
///
/// `procedure` picks the request:
/// - `mutation.users.login` sends POST `base_url/users.login`
/// - `query.users.get` sends GET `base_url/users.get?input={"json":params}`
/// - `proc.name` with no prefix is a query (GET)
pub async fn execute_trpc(
    base_url: &str,
    procedure: &str,
    params: &str,
    headers: Vec<(String, String)>,
) -> Result<(String, Duration, u16), TrpcError> {
    let start = std::time::Instant::now();

    let (is_mutation, proc_name) = if let Some(name) = procedure.strip_prefix("mutation.") {
        (true, name)
    } else if let Some(name) = procedure.strip_prefix("query.") {
        (false, name)
    } else {
        (false, procedure)
    };

    let params_value: serde_json::Value = if params.trim().is_empty() {
        serde_json::Value::Null
    } else {
        serde_json::from_str(params).map_err(TrpcError::Params)?
    };

    let url = format!("{}/{}", base_url.trim_end_matches('/'), proc_name);

    let client = reqwest::Client::builder()
        .timeout(CALL_TIMEOUT)
        .build()
        .map_err(TrpcError::Client)?;

    let response = if is_mutation {
        // tRPC v10: POST {"json": params}
        let body = serde_json::json!({"json": params_value});
        let mut req = client
            .post(&url)
            .header(CONTENT_TYPE, JSON_MIME)
            .json(&body);
        for (k, v) in &headers {
            req = req.header(k.as_str(), v.as_str());
        }
        req.send().await.map_err(TrpcError::Send)?
    } else {
        // tRPC v10: GET ?input={"json":params}
        let input = serde_json::json!({"json": params_value}).to_string();
        let mut req = client.get(&url).query(&[("input", &input)]);
        for (k, v) in &headers {
            req = req.header(k.as_str(), v.as_str());
        }
        req.send().await.map_err(TrpcError::Send)?
    };

    let elapsed = start.elapsed();
    let status = response.status().as_u16();
    let body = response.text().await.map_err(TrpcError::Read)?;

    let response_json: serde_json::Value =
        serde_json::from_str(&body).map_err(|e| TrpcError::NotJson {
            detail: e.to_string(),
            preview: preview(&body),
        })?;

    // A server may answer [{...}] even when the request was no batch.
    let resp = if response_json.is_array() {
        response_json
            .as_array()
            .and_then(|a| a.first())
            .cloned()
            .unwrap_or_default()
    } else {
        response_json
    };

    // Error: tRPC v10 wraps under error.json; fall back to error itself for v9/plain
    if let Some(error) = resp.get("error") {
        let inner = error.get("json").unwrap_or(error);
        let code = inner.get("code").and_then(|c| c.as_i64()).unwrap_or(-1);
        let message = inner
            .get("message")
            .and_then(|m| m.as_str())
            .unwrap_or("Unknown error");
        return Err(TrpcError::Server {
            code,
            message: message.to_string(),
            data: inner.get("data").map(serde_json::Value::to_string),
        });
    }

    // Success: tRPC v10 result is at result.data.json; fall back to result.data or whole resp
    let result = resp
        .get("result")
        .and_then(|r| r.get("data"))
        .and_then(|d| d.get("json"))
        .cloned()
        .or_else(|| resp.get("result").and_then(|r| r.get("data")).cloned())
        .or_else(|| resp.get("result").cloned())
        .unwrap_or(resp);

    let formatted = serde_json::to_string_pretty(&result).unwrap_or(body);
    Ok((formatted, elapsed, status))
}

/// A procedure discovered by tRPC schema introspection.
#[derive(Debug, Clone)]
pub struct TrpcSchemaProc {
    /// Dotted procedure path, as sent after the base URL.
    pub name: String,
    /// Mutations are sent as POST, queries as GET.
    pub is_mutation: bool,
}

/// The URLs a schema fetch tries: `base_url`, then its path with `/schema`
/// appended. A query on `base_url` (an API key) stays on both.
fn schema_urls(base_url: &str) -> Vec<String> {
    let Ok(mut url) = url::Url::parse(base_url) else {
        let base = base_url.trim_end_matches('/');
        return vec![base.to_string(), format!("{base}/schema")];
    };
    let path = url.path().trim_end_matches('/').to_string();
    url.set_path(&path);
    let base = url.to_string();
    url.set_path(&format!("{path}/schema"));
    vec![base, url.to_string()]
}

/// Fetch raw schema JSON from a tRPC base URL, sending `headers` (auth and
/// the like) with each attempt. Tries the base URL, then `{base_url}/schema`.
pub fn fetch_trpc_schema_raw(
    base_url: &str,
    headers: &[(String, String)],
) -> Result<String, TrpcError> {
    let client = reqwest::blocking::Client::builder()
        .timeout(SCHEMA_TIMEOUT)
        .build()
        .map_err(TrpcError::Client)?;

    for url in &schema_urls(base_url) {
        let mut request = client.get(url.as_str()).header("Accept", JSON_MIME);
        for (key, value) in headers {
            request = request.header(key.as_str(), value.as_str());
        }
        // A URL that fails is not an error yet: the next one may answer.
        match request.send() {
            Ok(r) if r.status().is_success() => return r.text().map_err(TrpcError::Read),
            Ok(r) => tracing::debug!("tRPC schema at {url} answered {}", r.status()),
            Err(e) => tracing::debug!("tRPC schema at {url} failed: {e}"),
        }
    }
    Err(TrpcError::NoSchema)
}

/// Add each procedure of the nested `router` to `procs`, skipping keys
/// starting with `_`, which are metadata.
fn router_procs(
    router: &str,
    router_obj: &serde_json::Map<String, serde_json::Value>,
    procs: &mut Vec<TrpcSchemaProc>,
) {
    for (proc_name, proc_val) in router_obj.iter().filter(|(k, _)| !k.starts_with('_')) {
        let kind = proc_val
            .get("type")
            .or_else(|| proc_val.get("procedureType"))
            .and_then(|t| t.as_str())
            .unwrap_or("query");
        procs.push(TrpcSchemaProc {
            name: format!("{}.{}", router, proc_name),
            is_mutation: kind == "mutation",
        });
    }
}

/// Parse a tRPC schema JSON payload into a flat list of procedures.
///
/// Recognises four formats (tried in order):
///
/// 1. tRPC Panel: `{"procedures": {"users.login": {"procedureType": "mutation"}}}`
/// 2. Nested router: `{"users": {"login": {"type": "mutation"}}}`
/// 3. Flat string values: `{"users.login": "mutation"}`
/// 4. Array: `[{"path": "users.login", "type": "mutation"}]`
pub fn parse_trpc_schema(json: &str) -> Result<Vec<TrpcSchemaProc>, TrpcError> {
    let val: serde_json::Value = serde_json::from_str(json).map_err(TrpcError::SchemaJson)?;

    // Format 1: {"procedures": {"path": {"procedureType": "query|mutation"}}}
    if let Some(procs_obj) = val.get("procedures").and_then(|v| v.as_object()) {
        let procs: Vec<TrpcSchemaProc> = procs_obj
            .iter()
            .map(|(key, def)| {
                let kind = def
                    .get("procedureType")
                    .or_else(|| def.get("type"))
                    .and_then(|t| t.as_str())
                    .unwrap_or("query");
                TrpcSchemaProc {
                    name: key.clone(),
                    is_mutation: kind == "mutation",
                }
            })
            .collect();
        if !procs.is_empty() {
            return Ok(procs);
        }
    }

    // Format 2: nested router object {"router": {"proc": {"type": "query|mutation"}}}
    if let Some(obj) = val.as_object() {
        let mut procs = Vec::new();
        for (router, router_val) in obj.iter().filter(|(k, _)| !k.starts_with('_')) {
            // Only a router whose values are objects is nested, not one of
            // strings or nulls.
            if let Some(router_obj) = router_val.as_object()
                && router_obj.values().any(|v| v.is_object())
            {
                router_procs(router, router_obj, &mut procs);
            }
        }
        if !procs.is_empty() {
            return Ok(procs);
        }
    }

    // Format 3: flat string map {"users.login": "mutation"}
    if let Some(obj) = val.as_object() {
        let procs: Vec<TrpcSchemaProc> = obj
            .iter()
            .filter_map(|(key, v)| {
                v.as_str().map(|kind| TrpcSchemaProc {
                    name: key.clone(),
                    is_mutation: kind == "mutation",
                })
            })
            .collect();
        if !procs.is_empty() {
            return Ok(procs);
        }
    }

    // Format 4: array [{"path": "users.login", "type": "mutation"}]
    if let Some(arr) = val.as_array() {
        let procs: Vec<TrpcSchemaProc> = arr
            .iter()
            .filter_map(|item| {
                let name = item
                    .get("path")
                    .or_else(|| item.get("name"))
                    .and_then(|v| v.as_str())?;
                let kind = item
                    .get("type")
                    .or_else(|| item.get("procedureType"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("query");
                Some(TrpcSchemaProc {
                    name: name.to_string(),
                    is_mutation: kind == "mutation",
                })
            })
            .collect();
        if !procs.is_empty() {
            return Ok(procs);
        }
    }

    Err(TrpcError::UnknownSchema)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::mock_http_server::{MockHttpServer, json_response};

    #[tokio::test]
    async fn a_mutation_posts_and_unwraps_a_batched_result() {
        let server = MockHttpServer::spawn(vec![json_response(
            r#"[{"result":{"data":{"json":{"token":"abc123"}}}}]"#,
        )]);
        let (body, _, status) = execute_trpc(
            &server.url(""),
            "mutation.users.login",
            r#"{"u":1}"#,
            Vec::new(),
        )
        .await
        .expect("call succeeds");
        assert_eq!(status, 200);
        assert!(body.contains("abc123"), "{body}");
        let sent = server.only_request();
        assert_eq!(sent.method, "POST");
        assert_eq!(sent.target, "/users.login");
        assert_eq!(sent.body, r#"{"json":{"u":1}}"#);
    }

    #[tokio::test]
    async fn a_query_sends_its_input_and_reports_a_v10_error() {
        let server = MockHttpServer::spawn(vec![json_response(
            r#"{"error":{"json":{"message":"UNAUTHORIZED","code":-32600}}}"#,
        )]);
        let err = execute_trpc(&server.url(""), "query.users.getProfile", "", Vec::new())
            .await
            .expect_err("a tRPC error is an error");
        assert!(
            matches!(&err, TrpcError::Server { code: -32600, message, .. } if message == "UNAUTHORIZED"),
            "{err}"
        );
        let sent = server.only_request();
        assert_eq!(sent.method, "GET");
        assert!(
            sent.target.starts_with("/users.getProfile?input="),
            "{}",
            sent.target
        );
    }

    #[test]
    fn test_parse_schema_format1_procedures_key() {
        let json = r#"{"procedures":{"users.login":{"procedureType":"mutation"},"users.getAll":{"procedureType":"query"}}}"#;
        let procs = parse_trpc_schema(json).unwrap();
        assert_eq!(procs.len(), 2);
        let login = procs.iter().find(|p| p.name == "users.login").unwrap();
        assert!(login.is_mutation);
        let get_all = procs.iter().find(|p| p.name == "users.getAll").unwrap();
        assert!(!get_all.is_mutation);
    }

    #[test]
    fn test_parse_schema_format3_flat_strings() {
        let json = r#"{"users.login":"mutation","users.getAll":"query","posts.create":"mutation"}"#;
        let procs = parse_trpc_schema(json).unwrap();
        assert_eq!(procs.len(), 3);
        assert!(
            procs
                .iter()
                .any(|p| p.name == "users.login" && p.is_mutation)
        );
        assert!(
            procs
                .iter()
                .any(|p| p.name == "posts.create" && p.is_mutation)
        );
        assert!(
            procs
                .iter()
                .any(|p| p.name == "users.getAll" && !p.is_mutation)
        );
    }

    #[test]
    fn test_parse_schema_format4_array() {
        let json = r#"[{"path":"users.login","type":"mutation"},{"path":"billing.getInvoices","type":"query"}]"#;
        let procs = parse_trpc_schema(json).unwrap();
        assert_eq!(procs.len(), 2);
        assert!(
            procs
                .iter()
                .any(|p| p.name == "billing.getInvoices" && !p.is_mutation)
        );
    }

    /// REGRESSION: params that were not valid JSON were sent as `null`.
    #[tokio::test]
    async fn invalid_params_json_is_an_error() {
        let err = execute_trpc("http://127.0.0.1:1", "query.users.get", "{bad", Vec::new())
            .await
            .expect_err("invalid params must not be sent");
        assert!(matches!(err, TrpcError::Params(_)), "{err}");
    }

    #[test]
    fn the_schema_url_keeps_the_query() {
        assert_eq!(
            schema_urls("http://h.test/trpc/?api_key=x"),
            [
                "http://h.test/trpc?api_key=x",
                "http://h.test/trpc/schema?api_key=x"
            ]
        );
    }

    #[test]
    fn test_parse_schema_invalid_json() {
        assert!(parse_trpc_schema("not json").is_err());
    }

    #[test]
    fn test_parse_schema_unrecognised_format() {
        assert!(parse_trpc_schema(r#"{"foo": 42}"#).is_err());
    }

    #[test]
    fn test_parse_schema_format2_nested_router_with_procedure_type() {
        // Nested router where leaf objects use "procedureType" key (valid Format-2,
        // previously rejected by the overly strict guard that excluded such objects)
        let json = r#"{"users":{"login":{"procedureType":"mutation"},"getAll":{"procedureType":"query"}}}"#;
        let procs = parse_trpc_schema(json).unwrap();
        assert_eq!(procs.len(), 2);
        let login = procs.iter().find(|p| p.name == "users.login").unwrap();
        assert!(login.is_mutation);
        let get_all = procs.iter().find(|p| p.name == "users.getAll").unwrap();
        assert!(!get_all.is_mutation);
    }
}
