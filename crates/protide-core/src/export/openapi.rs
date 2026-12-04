//! Export a collection directory as an OpenAPI 3.0 JSON specification

use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::path::Path;

use super::walk::{read_requests, skipped_note, visible_entries};
use super::{BodyKind, ExportError, collection_title};
use crate::CONTENT_TYPE;

const OPENAPI_VERSION: &str = "3.0.0";
/// The `info.version` of the exported API; a collection has no version.
const SPEC_VERSION: &str = "1.0.0";
/// What OpenAPI assumes when a server names no URL.
const DEFAULT_SERVER: &str = "/";
const SCHEMES: [&str; 2] = ["https://", "http://"];
/// Headers OpenAPI ignores as parameters, or that carry credentials outright.
const SKIPPED_HEADERS: [&str; 4] = ["authorization", "accept", "content-type", "cookie"];
/// Name fragments that mark a header or query value as a credential, so
/// its value is never written as an example.
const SECRET_HINTS: [&str; 6] = ["token", "secret", "key", "password", "auth", "session"];
/// Operations an operation replaced, carried so a third duplicate still names the first.
const ALSO_USED_BY: &str = "x-also-used-by";
const UNNAMED: &str = "(unnamed request)";

/// Paths and servers gathered from the collection.
#[derive(Default)]
struct Spec {
    paths: Map<String, Value>,
    servers: Vec<Value>,
    seen_servers: HashSet<String>,
    skipped: Vec<String>,
}

/// Whether a header or query name looks like it holds a credential.
fn is_secret(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    SECRET_HINTS.iter().any(|hint| name.contains(hint))
}

/// A parameter, with its value as example unless the name looks secret.
fn parameter(location: &str, name: &str, schema_type: &str, value: &str) -> Value {
    let mut param = json!({ "in": location, "name": name, "schema": { "type": schema_type } });
    if !is_secret(name) {
        param["example"] = Value::String(value.to_string());
    }
    param
}

/// Names of every `{name}` in an OpenAPI path template.
fn path_vars(path: &str) -> Vec<&str> {
    path.split('{')
        .skip(1)
        .filter_map(|s| s.split_once('}').map(|(name, _)| name))
        .collect()
}

/// The server a URL starts with: its origin, or a leading `{{var}}` as an
/// OpenAPI server variable. Returns the server and the rest of the URL.
fn split_server(url: &str) -> (Option<Value>, &str) {
    if let Some(scheme) = SCHEMES.iter().find(|s| url.starts_with(**s)) {
        let path_start = url[scheme.len()..]
            .find(['/', '?'])
            .map_or(url.len(), |i| i + scheme.len());
        return (
            Some(json!({ "url": &url[..path_start] })),
            &url[path_start..],
        );
    }
    let var = url
        .strip_prefix("{{")
        .and_then(|rest| rest.split_once("}}"))
        .filter(|(name, rest)| {
            !name.is_empty() && (rest.is_empty() || rest.starts_with(['/', '?']))
        });
    match var {
        Some((name, rest)) => {
            let server = json!({
                "url": format!("{{{name}}}"),
                "variables": { name: { "default": DEFAULT_SERVER } }
            });
            (Some(server), rest)
        }
        None => (None, url),
    }
}

/// Split a URL into (server, oas_path, query_params).
fn split_url(url: &str) -> (Option<Value>, String, Vec<(String, String)>) {
    let (server, rest) = split_server(url);
    let (raw_path, query_str) = rest.split_once('?').unwrap_or((rest, ""));

    let path = raw_path.replace("{{", "{").replace("}}", "}");
    let oas_path = if path.starts_with('/') {
        path
    } else {
        format!("/{path}")
    };

    let query_params = query_str
        .split('&')
        .filter(|s| !s.is_empty())
        .map(|kv| {
            let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
            (k.to_string(), v.to_string())
        })
        .collect();

    (server, oas_path, query_params)
}

/// The schema type a query value's example suggests.
fn query_type(value: &str) -> &'static str {
    if value.parse::<i64>().is_ok() {
        "integer"
    } else if value == "true" || value == "false" {
        "boolean"
    } else {
        "string"
    }
}

/// The body as an example under its Content-Type, or under the type its
/// text suggests when no header names one.
fn request_body(req: &http_parser::Request) -> Option<Value> {
    let trimmed = req.body.as_deref()?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let ct = req
        .headers
        .iter()
        .find(|h| h.enabled && h.key.eq_ignore_ascii_case(CONTENT_TYPE))
        .map(|h| h.value.as_str())
        .unwrap_or_else(|| BodyKind::of(trimmed).content_type());
    let example = if ct.contains("json") {
        serde_json::from_str::<Value>(trimmed).unwrap_or_else(|_| json!(trimmed))
    } else {
        json!(trimmed)
    };
    Some(json!({ "required": true, "content": { ct: { "example": example } } }))
}

/// One request as an OpenAPI operation. Every operation claims a 200
/// response, since a collection records no responses.
fn build_operation(
    req: &http_parser::Request,
    oas_path: &str,
    query_params: Vec<(String, String)>,
) -> Value {
    let mut parameters: Vec<Value> = path_vars(oas_path)
        .into_iter()
        .map(|name| json!({ "in": "path", "name": name, "required": true, "schema": { "type": "string" } }))
        .collect();
    let headers = req
        .headers
        .iter()
        .filter(|h| h.enabled && !SKIPPED_HEADERS.contains(&h.key.to_ascii_lowercase().as_str()));
    for h in headers {
        parameters.push(parameter("header", &h.key, "string", &h.value));
    }
    for (k, v) in query_params {
        parameters.push(parameter("query", &k, query_type(&v), &v));
    }

    let mut op = Map::new();
    if let Some(name) = &req.meta.name {
        op.insert("operationId".to_string(), Value::String(name.clone()));
    }
    if let Some(desc) = &req.meta.description {
        op.insert("description".to_string(), Value::String(desc.clone()));
    }
    if !parameters.is_empty() {
        op.insert("parameters".to_string(), Value::Array(parameters));
    }
    if let Some(body) = request_body(req) {
        op.insert("requestBody".to_string(), body);
    }
    op.insert(
        "responses".to_string(),
        json!({ "200": { "description": "OK" } }),
    );
    Value::Object(op)
}

/// OpenAPI holds one operation per method and path, so the last request
/// wins. Every request it replaced is named in its description, the
/// earlier ones carried forward through `x-also-used-by`.
fn note_overwritten(operation: &mut Value, existing: &Value) {
    let mut names = existing
        .get(ALSO_USED_BY)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    names.push(
        existing
            .get("operationId")
            .cloned()
            .unwrap_or_else(|| Value::from(UNNAMED)),
    );
    let list: Vec<&str> = names.iter().filter_map(Value::as_str).collect();
    let note = format!(
        "Note: this method and path are also used by '{}' in the collection. \
         OpenAPI only supports one operation per method and path, so only the last one is kept.",
        list.join("', '")
    );
    let Value::Object(op) = operation else {
        return;
    };
    let description = match op.get("description").and_then(Value::as_str) {
        Some(desc) => format!("{desc}\n\n{note}"),
        None => note,
    };
    op.insert("description".to_string(), Value::String(description));
    op.insert(ALSO_USED_BY.to_string(), Value::Array(names));
}

/// Add each request's operation, and its server the first time it is seen.
fn add_http_requests(requests: &[http_parser::Request], spec: &mut Spec) {
    for req in requests {
        let (server, oas_path, query_params) = split_url(&req.url);
        if let Some(server) = server
            && let Some(url) = server["url"].as_str()
            && spec.seen_servers.insert(url.to_string())
        {
            spec.servers.push(server);
        }

        let method = req.method.as_str().to_lowercase();
        let mut operation = build_operation(req, &oas_path, query_params);
        let path_entry = spec
            .paths
            .entry(oas_path)
            .or_insert_with(|| Value::Object(Map::new()));
        let Value::Object(obj) = path_entry else {
            continue;
        };
        if let Some(existing) = obj.get(&method) {
            note_overwritten(&mut operation, existing);
        }
        obj.insert(method, operation);
    }
}

/// Add every request under `dir`; folders only group files here.
fn collect_dir(root: &Path, dir: &Path, spec: &mut Spec) -> Result<(), ExportError> {
    for entry in visible_entries(dir)? {
        let path = entry.path();
        if path.is_dir() {
            collect_dir(root, &path, spec)?;
        } else if let Some(requests) = read_requests(root, &path, &mut spec.skipped) {
            add_http_requests(&requests, spec);
        }
    }
    Ok(())
}

/// Walk a collection root and produce an OpenAPI 3.0 JSON spec string.
pub fn export_openapi(root: &Path) -> Result<String, ExportError> {
    let title = collection_title(root);
    let mut spec = Spec::default();
    collect_dir(root, root, &mut spec)?;

    let mut info = json!({ "title": title, "version": SPEC_VERSION });
    if let Some(note) = skipped_note(&spec.skipped) {
        info["description"] = Value::String(note);
    }
    let doc = json!({
        "openapi": OPENAPI_VERSION,
        "info": info,
        "servers": spec.servers,
        "paths": spec.paths
    });

    serde_json::to_string_pretty(&doc).map_err(ExportError::Serialize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    #[test]
    fn test_split_url_simple() {
        let (server, path, query) = split_url("https://api.example.com/users");
        assert_eq!(server.unwrap()["url"], "https://api.example.com");
        assert_eq!(path, "/users");
        assert!(query.is_empty());
    }

    #[test]
    fn test_split_url_with_query() {
        let (server, path, query) = split_url("https://api.example.com/users?page=1&limit=10");
        assert_eq!(server.unwrap()["url"], "https://api.example.com");
        assert_eq!(path, "/users");
        assert_eq!(query.len(), 2);
        assert!(query.iter().any(|(k, _)| k == "page"));
    }

    #[test]
    fn test_split_url_template_params() {
        let (_, path, _) = split_url("https://api.example.com/users/{{id}}/posts");
        assert_eq!(path, "/users/{id}/posts");
    }

    #[test]
    fn test_export_openapi_produces_valid_json() {
        let tmp = TempDir::new("protide_oas_test");
        tmp.write(
            "get_users.http",
            b"# @name getUsers\nGET https://api.example.com/users\nAccept: application/json\n",
        );

        let result = export_openapi(tmp.path()).unwrap();

        let parsed: Value = serde_json::from_str(&result).unwrap();
        assert_eq!(parsed["openapi"].as_str(), Some("3.0.0"));
        assert!(parsed["paths"].get("/users").is_some());
        assert!(parsed["paths"]["/users"].get("get").is_some());
    }

    fn export_one(content: &[u8]) -> Value {
        let tmp = TempDir::new("protide_oas_one");
        tmp.write("req.http", content);
        serde_json::from_str(&export_openapi(tmp.path()).unwrap()).unwrap()
    }

    fn header_params(op: &Value) -> Vec<&Value> {
        op["parameters"]
            .as_array()
            .map(|p| p.iter().filter(|p| p["in"] == "header").collect())
            .unwrap_or_default()
    }

    /// FIXED: every header became a parameter carrying its literal value,
    /// so tokens landed in the shared spec.
    #[test]
    fn secret_headers_do_not_leak_into_the_spec() {
        let spec = export_one(
            b"GET https://api.example.com/me\nAuthorization: Bearer sk_live_1\nCookie: sid=s1\nAccept: application/json\nX-Api-Key: k1\nX-Trace: t1\n",
        );
        let params = header_params(&spec["paths"]["/me"]["get"]);
        let names: Vec<&str> = params.iter().filter_map(|p| p["name"].as_str()).collect();
        assert_eq!(names, ["X-Api-Key", "X-Trace"]);
        assert!(params[0].get("example").is_none(), "{:?}", params[0]);
        assert_eq!(params[1]["example"], "t1");
        let text = spec.to_string();
        assert!(!text.contains("sk_live_1") && !text.contains("s1\"") && !text.contains("k1"));
    }

    /// FIXED: a `{{baseUrl}}/users` URL became the path `{baseUrl}/users`,
    /// which is not a valid OpenAPI path.
    #[test]
    fn a_base_url_variable_becomes_a_server() {
        let spec = export_one(b"GET {{baseUrl}}/users\n");
        assert!(spec["paths"].get("/users").is_some(), "{}", spec["paths"]);
        assert_eq!(spec["servers"][0]["url"], "{baseUrl}");
        assert!(spec["servers"][0]["variables"]["baseUrl"]["default"].is_string());
    }

    /// FIXED: `{id}` in a path had no matching path parameter.
    #[test]
    fn path_variables_are_declared_as_path_params() {
        let spec = export_one(b"GET https://api.example.com/users/{{id}}\n");
        let params = spec["paths"]["/users/{id}"]["get"]["parameters"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert!(
            params
                .iter()
                .any(|p| p["in"] == "path" && p["name"] == "id" && p["required"] == true),
            "{params:?}"
        );
    }

    /// FIXED: a `{{k}}` query key came out as `{{{{k}}}}`.
    #[test]
    fn a_query_key_variable_is_not_doubled() {
        let spec = export_one(b"GET https://api.example.com/s?{{k}}=1\n");
        let params = &spec["paths"]["/s"]["get"]["parameters"];
        assert_eq!(params[0]["name"], "{{k}}");
    }

    /// FIXED: with three requests on one method and path, only the
    /// previous name was noted and the first one was lost.
    #[test]
    fn every_overwritten_request_is_named() {
        let mut text = String::new();
        for name in ["alpha", "beta", "gamma"] {
            text.push_str(&format!(
                "### {name}\n# @name {name}\nGET https://api.example.com/x\n\n"
            ));
        }
        let spec = export_one(text.as_bytes());
        let desc = spec["paths"]["/x"]["get"]["description"].as_str().unwrap();
        assert!(desc.contains("alpha") && desc.contains("beta"), "{desc}");
    }

    /// FIXED: an unreadable or unparsable file was skipped in silence.
    #[test]
    fn skipped_files_are_reported_in_the_spec() {
        let tmp = TempDir::new("protide_oas_skip");
        tmp.write("ok.http", b"GET https://api.example.com/a\n");
        tmp.write("bad.http", b"\xff\xfe not utf8");
        let spec: Value = serde_json::from_str(&export_openapi(tmp.path()).unwrap()).unwrap();
        let desc = spec["info"]["description"].as_str().unwrap_or("");
        assert!(desc.contains("bad.http"), "{}", spec["info"]);
    }

    #[test]
    fn test_duplicate_method_path_requests_are_not_silently_lost() {
        let tmp = TempDir::new("protide_oas_dup_test");

        // Two distinct named requests in the same .http file both hit
        // POST /login (a common pattern: "valid login" vs "invalid login"
        // scenarios against the same endpoint).
        tmp.write(
            "login.http",
            b"### Valid login\n# @name validLogin\nPOST https://api.example.com/login\nContent-Type: application/json\n\n{\"user\": \"good\"}\n\n\
              ### Invalid login\n# @name invalidLogin\nPOST https://api.example.com/login\nContent-Type: application/json\n\n{\"user\": \"bad\"}\n",
        );

        let result = export_openapi(tmp.path()).unwrap();

        let parsed: Value = serde_json::from_str(&result).unwrap();
        let post_op = &parsed["paths"]["/login"]["post"];
        // OpenAPI only supports one operation per method+path, so the last
        // request written still wins the primary operation slot...
        assert_eq!(
            post_op["operationId"].as_str(),
            Some("invalidLogin"),
            "expected the last request to occupy the single method+path slot: {}",
            post_op
        );
        // ...but the discarded request's identity must no longer disappear
        // without a trace: it is folded into the description instead of
        // being silently dropped.
        let description = post_op["description"].as_str().unwrap_or("");
        assert!(
            description.contains("validLogin"),
            "the overwritten request's name should be preserved in the description so data isn't silently lost: {}",
            post_op
        );
    }
}
