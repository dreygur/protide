//! Postman Collection v2.1 parser
//!
//! Parses Postman Collection format into HTTP requests.

mod auth;
mod types;

use http_parser::{HttpMethod, KeyValue, Protocol, Request, RequestMeta, Scripts};

use super::{ImportError, ImportResult, value_text};
use crate::CONTENT_TYPE;
use crate::models::Environment;
use auth::apply_auth;
use types::{
    PostmanAuth, PostmanBody, PostmanCollection, PostmanDescription, PostmanGraphQL, PostmanItem,
    PostmanKeyValue, PostmanRequest, PostmanUrl,
};

const URLENCODED: &str = "application/x-www-form-urlencoded";
const MULTIPART: &str = "multipart/form-data";
const FILE_FIELD: &str = "file";
const UNNAMED: &str = "unnamed request";
/// Environment name for the variables of a collection without a name.
const UNNAMED_ENVIRONMENT: &str = "Postman";

/// Enabled pairs as `key=value&...`. File fields cannot live in a text
/// body, so each one becomes a warning instead.
fn form_text(params: &[PostmanKeyValue], warnings: &mut Vec<String>) -> String {
    params
        .iter()
        .filter(|p| !p.disabled.unwrap_or(false))
        .filter(|p| {
            let is_file = p.kind.as_deref() == Some(FILE_FIELD);
            if is_file {
                warnings.push(format!(
                    "file field '{}' is not imported; attach the file by hand",
                    p.key.as_deref().unwrap_or("")
                ));
            }
            !is_file
        })
        .map(|p| {
            format!(
                "{}={}",
                urlencoding::encode(p.key.as_deref().unwrap_or("")),
                urlencoding::encode(p.value.as_deref().unwrap_or("")),
            )
        })
        .collect::<Vec<_>>()
        .join("&")
}

/// A GraphQL body as the `{"query", "variables"}` JSON the app sends.
/// Postman keeps variables as JSON text; text that does not parse stays a
/// string rather than being dropped.
fn graphql_text(graphql: &PostmanGraphQL) -> String {
    let variables = graphql.variables.as_deref().map(|v| {
        serde_json::from_str::<serde_json::Value>(v)
            .unwrap_or_else(|_| serde_json::Value::String(v.to_string()))
    });
    serde_json::json!({ "query": graphql.query, "variables": variables }).to_string()
}

/// The body text and the Content-Type its mode implies, if any.
fn body_text(
    body: &PostmanBody,
    warnings: &mut Vec<String>,
) -> (Option<String>, Option<&'static str>) {
    match body.mode.as_deref() {
        Some("raw") => (body.raw.clone(), None),
        Some("urlencoded") => (
            body.urlencoded.as_deref().map(|p| form_text(p, warnings)),
            Some(URLENCODED),
        ),
        Some("formdata") => (
            body.formdata.as_deref().map(|p| form_text(p, warnings)),
            Some(MULTIPART),
        ),
        Some("graphql") => (body.graphql.as_ref().map(graphql_text), None),
        _ => (None, None),
    }
}

/// The item's prerequest and test scripts; other events have no place in
/// an .http file.
fn scripts(item: &PostmanItem) -> Scripts {
    let mut scripts = Scripts::default();
    for event in item.event.iter().flatten() {
        let Some(exec) = event.script.as_ref().and_then(|s| s.exec.as_ref()) else {
            continue;
        };
        match event.listen.as_deref() {
            Some("prerequest") => scripts.pre_script = Some(exec.join("\n")),
            Some("test") => scripts.tests = Some(exec.join("\n")),
            _ => {}
        }
    }
    scripts
}

/// Parse a single Postman request. `inherited` is the nearest folder or
/// collection auth, used when the request names none.
fn parse_request(
    item: &PostmanItem,
    request: &PostmanRequest,
    inherited: Option<&PostmanAuth>,
    warnings: &mut Vec<String>,
) -> Result<Request, String> {
    let name = item.name.clone();
    let label = name.as_deref().unwrap_or(UNNAMED);
    let method = request
        .method
        .as_ref()
        .and_then(|m| HttpMethod::from_str(m))
        .unwrap_or(HttpMethod::Get);

    let mut url = match &request.url {
        Some(PostmanUrl::String(s)) => s.clone(),
        Some(PostmanUrl::Object(obj)) => obj
            .raw
            .clone()
            .ok_or_else(|| format!("{label}: URL has no raw form"))?,
        None => return Err(format!("{label}: request has no URL")),
    };

    let mut headers: Vec<KeyValue> = request
        .header
        .iter()
        .flatten()
        .map(|h| {
            let mut kv = KeyValue::new(
                h.key.clone().unwrap_or_default(),
                h.value.clone().unwrap_or_default(),
            );
            kv.enabled = !h.disabled.unwrap_or(false);
            kv
        })
        .collect();

    let mut body_warnings = Vec::new();
    let (body, content_type) = request
        .body
        .as_ref()
        .map_or((None, None), |b| body_text(b, &mut body_warnings));
    warnings.extend(body_warnings.into_iter().map(|w| format!("{label}: {w}")));
    if let Some(ct) = content_type
        && !headers
            .iter()
            .any(|h| h.key.eq_ignore_ascii_case(CONTENT_TYPE))
    {
        headers.push(KeyValue::new(CONTENT_TYPE, ct));
    }

    if let Some(auth) = request.auth.as_ref().or(inherited)
        && let Err(kind) = apply_auth(auth, &mut headers, &mut url)
    {
        warnings.push(format!("{label}: auth type '{kind}' is not imported"));
    }

    let is_graphql = request
        .body
        .as_ref()
        .is_some_and(|b| b.mode.as_deref() == Some("graphql"));
    let mut req = Request::new(method, url);
    req.headers = headers;
    req.body = body;
    req.scripts = scripts(item);
    req.meta = RequestMeta {
        name,
        description: request.description.clone().map(|d| match d {
            PostmanDescription::String(s) => s,
            PostmanDescription::Object { content } => content.unwrap_or_default(),
        }),
        protocol: is_graphql.then_some(Protocol::GraphQL),
        ..Default::default()
    };

    Ok(req)
}

/// Recursively parse collection items. Folders keep their path as the
/// request folder, and pass their auth down.
fn parse_items(
    items: &[PostmanItem],
    result: &mut ImportResult,
    path: &[String],
    inherited: Option<&PostmanAuth>,
) {
    for item in items {
        let auth = item.auth.as_ref().or(inherited);
        if let Some(nested) = &item.item {
            let mut new_path = path.to_vec();
            new_path.extend(item.name.clone());
            parse_items(nested, result, &new_path, auth);
            continue;
        }

        let Some(request) = &item.request else {
            continue;
        };
        let mut warnings = Vec::new();
        match parse_request(item, request, auth, &mut warnings) {
            Ok(req) => {
                let folder = (!path.is_empty()).then(|| path.join("/"));
                result.add_request_in_folder(req, folder);
            }
            Err(e) => result.add_warning(e),
        }
        warnings.into_iter().for_each(|w| result.add_warning(w));
    }
}

/// Collection variables as one environment named after the collection.
fn variables_environment(collection: &PostmanCollection, name: &str) -> Option<Environment> {
    let variables = collection.variable.as_ref().filter(|v| !v.is_empty())?;
    let mut env = Environment::new(name);
    for var in variables {
        if let Some(key) = &var.key {
            env.set(
                key.clone(),
                var.value.as_ref().map(value_text).unwrap_or_default(),
            );
        }
    }
    Some(env)
}

/// Parse a Postman Collection JSON
pub fn parse_postman(input: &str) -> Result<ImportResult, ImportError> {
    let collection: PostmanCollection =
        serde_json::from_str(input).map_err(ImportError::PostmanJson)?;

    let mut result = ImportResult::new();
    result.name = collection.info.as_ref().and_then(|i| i.name.clone());

    if let Some(items) = &collection.item {
        parse_items(items, &mut result, &[], collection.auth.as_ref());
    }
    let env_name = result
        .name
        .clone()
        .unwrap_or_else(|| UNNAMED_ENVIRONMENT.to_string());
    result
        .environments
        .extend(variables_environment(&collection, &env_name));

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_collection() {
        let json = r#"{
            "info": {
                "name": "Test Collection",
                "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
            },
            "item": [
                {
                    "name": "Get Users",
                    "request": {
                        "method": "GET",
                        "url": "https://api.example.com/users"
                    }
                }
            ]
        }"#;

        let result = parse_postman(json).unwrap();
        assert_eq!(result.name, Some("Test Collection".to_string()));
        assert_eq!(result.requests.len(), 1);
        assert_eq!(result.requests[0].method, HttpMethod::Get);
        assert_eq!(result.requests[0].url, "https://api.example.com/users");
    }

    #[test]
    fn test_request_with_headers() {
        let json = r#"{
            "info": {"name": "Test"},
            "item": [{
                "name": "Auth Request",
                "request": {
                    "method": "POST",
                    "url": "https://api.example.com/login",
                    "header": [
                        {"key": "Content-Type", "value": "application/json"},
                        {"key": "X-Api-Key", "value": "secret", "disabled": true}
                    ],
                    "body": {
                        "mode": "raw",
                        "raw": "{\"username\": \"test\"}"
                    }
                }
            }]
        }"#;

        let result = parse_postman(json).unwrap();
        let req = &result.requests[0];
        assert_eq!(req.method, HttpMethod::Post);
        assert_eq!(req.headers.len(), 2);
        assert!(req.headers[0].enabled);
        assert!(!req.headers[1].enabled);
        assert_eq!(req.body, Some(r#"{"username": "test"}"#.to_string()));
    }

    #[test]
    fn test_object_description_keeps_content() {
        let json = r#"{
            "info": {"name": "Test"},
            "item": [{
                "name": "Documented",
                "request": {
                    "method": "GET",
                    "url": "https://api.example.com/docs",
                    "description": {"content": "Lists docs", "type": "text/markdown"}
                }
            }]
        }"#;

        let result = parse_postman(json).unwrap();
        assert_eq!(
            result.requests[0].meta.description,
            Some("Lists docs".to_string())
        );
    }

    fn import_one_item(item: &str) -> ImportResult {
        parse_postman(&format!(r#"{{"info": {{"name": "T"}}, "item": [{item}]}}"#)).unwrap()
    }

    /// FIXED: GraphQL variables were embedded as a JSON string and the
    /// request was not marked GraphQL.
    #[test]
    fn graphql_variables_are_an_object() {
        let result = import_one_item(
            r#"{"name": "G", "request": {"method": "POST", "url": "https://x.test/gql",
                "body": {"mode": "graphql", "graphql": {"query": "{ me }", "variables": "{\"id\": 1}"}}}}"#,
        );
        let req = &result.requests[0];
        let body: serde_json::Value = serde_json::from_str(req.body.as_deref().unwrap()).unwrap();
        assert_eq!(body["variables"]["id"], 1);
        assert_eq!(req.meta.protocol, Some(http_parser::Protocol::GraphQL));
    }

    /// FIXED: request and collection auth were dropped with no warning.
    #[test]
    fn auth_is_mapped_and_inherited() {
        let json = r#"{
            "info": {"name": "T"},
            "auth": {"type": "bearer", "bearer": [{"key": "token", "value": "{{tok}}"}]},
            "variable": [{"key": "tok", "value": "abc"}],
            "item": [
                {"name": "Inherits", "request": {"method": "GET", "url": "https://x.test/a"}},
                {"name": "Own", "request": {"method": "GET", "url": "https://x.test/b",
                    "auth": {"type": "apikey", "apikey": [
                        {"key": "key", "value": "k"}, {"key": "value", "value": "v"},
                        {"key": "in", "value": "query"}]}}},
                {"name": "Digest", "request": {"method": "GET", "url": "https://x.test/c",
                    "auth": {"type": "digest"}}}
            ]
        }"#;
        let result = parse_postman(json).unwrap();
        assert_eq!(
            result.requests[0].get_header("Authorization"),
            Some("Bearer {{tok}}")
        );
        assert_eq!(result.requests[1].url, "https://x.test/b?k=v");
        assert_eq!(result.requests[1].get_header("Authorization"), None);
        assert!(
            result.warnings.iter().any(|w| w.contains("digest")),
            "{:?}",
            result.warnings
        );
        assert_eq!(
            result.environments[0].get("tok").map(String::as_str),
            Some("abc")
        );
    }

    /// FIXED: form bodies were sent without a Content-Type.
    #[test]
    fn form_bodies_get_their_content_type() {
        let result = import_one_item(
            r#"{"name": "F", "request": {"method": "POST", "url": "https://x.test/f",
                "body": {"mode": "urlencoded", "urlencoded": [{"key": "a", "value": "1"}]}}}"#,
        );
        assert_eq!(
            result.requests[0].get_header("Content-Type"),
            Some("application/x-www-form-urlencoded")
        );
    }

    /// FIXED: a URL object without `raw` became an empty URL.
    #[test]
    fn a_url_object_without_raw_is_warned() {
        let result = import_one_item(
            r#"{"name": "U", "request": {"method": "GET", "url": {"host": ["x"]}}}"#,
        );
        assert!(result.requests.is_empty());
        assert!(
            result.warnings.iter().any(|w| w.contains("U")),
            "{:?}",
            result.warnings
        );
    }

    /// FIXED: folders were flattened into the request name.
    #[test]
    fn test_nested_folders() {
        let json = r#"{
            "info": {"name": "Test"},
            "item": [{
                "name": "Users",
                "item": [{
                    "name": "Get User",
                    "request": {
                        "method": "GET",
                        "url": "https://api.example.com/users/1"
                    }
                }]
            }]
        }"#;

        let result = parse_postman(json).unwrap();
        assert_eq!(result.requests.len(), 1);
        assert_eq!(result.requests[0].meta.name.as_deref(), Some("Get User"));
        assert_eq!(result.request_folders[0].as_deref(), Some("Users"));
    }
}
