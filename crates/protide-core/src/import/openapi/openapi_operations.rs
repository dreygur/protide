//! One OpenAPI operation as a request: params, body, auth and URL.

use http_parser::{HttpMethod, KeyValue, Request, RequestMeta};
use serde_json::Value;

use super::openapi_body::{encode_pair, placeholder, request_body, swagger2_body};
use super::openapi_security::{AuthTarget, apply_security};
use super::openapi_servers::BASE_URL_VAR;
use super::schema::{deref, param_example};
use super::{Import, Spec, param_in, param_name};

const ACCEPT: &str = "Accept";
const COOKIE: &str = "Cookie";
const SERVERS: &str = "servers";

/// The string field `key` of `node`, if it is one.
fn text(node: &Value, key: &str) -> Option<String> {
    node.get(key).and_then(Value::as_str).map(str::to_string)
}

/// Path level params, each replaced by an operation param with the same
/// name and location.
fn merged_params<'a>(
    path_params: &'a [Value],
    operation: &'a Value,
    root: &'a Value,
) -> Vec<&'a Value> {
    let mut merged: Vec<&Value> = path_params.iter().map(|p| deref(p, root)).collect();
    let op_params = operation.get("parameters").and_then(Value::as_array);
    for param in op_params.into_iter().flatten() {
        let param = deref(param, root);
        merged.retain(|m| param_name(m) != param_name(param) || param_in(m) != param_in(param));
        merged.push(param);
    }
    merged
}

/// Every `{name}` in the path template becomes an environment variable,
/// valued by its param's example when there is one.
fn record_path_vars(path: &str, params: &[&Value], root: &Value, import: &mut Import) {
    let names = path
        .split('{')
        .skip(1)
        .filter_map(|s| s.split_once('}').map(|(name, _)| name));
    for name in names {
        let value = params
            .iter()
            .find(|p| param_in(p) == "path" && param_name(p) == name)
            .and_then(|p| param_example(p, root))
            .unwrap_or_default();
        import.path_vars.entry(name.to_string()).or_insert(value);
    }
}

/// The request for one operation, and the folder its first tag names.
pub(super) fn parse_operation(
    path: &str,
    method: HttpMethod,
    operation: &Value,
    path_params: &[Value],
    spec: &Spec,
    import: &mut Import,
) -> (Option<String>, Request) {
    let root = spec.root;
    let op = format!("{} {}", method.as_str(), path);
    let params = merged_params(path_params, operation, root);
    record_path_vars(path, &params, root, import);

    let mut headers: Vec<KeyValue> = Vec::new();
    let mut query: Vec<String> = Vec::new();
    let mut cookies: Vec<String> = Vec::new();
    for param in &params {
        let name = param_name(param);
        let example = param_example(param, root);
        match param_in(param) {
            "header" => headers.push(KeyValue::new(
                name,
                example.unwrap_or_else(|| placeholder(name)),
            )),
            "query" => query.push(encode_pair(name, example.as_deref())),
            "cookie" => cookies.push(format!(
                "{name}={}",
                example.unwrap_or_else(|| placeholder(name))
            )),
            _ => {}
        }
    }

    let body = match operation.get("requestBody") {
        Some(request) => request_body(request, &op, &mut headers, root, import),
        None => swagger2_body(&params, operation, &op, spec, &mut headers, import),
    };

    if operation.get(SERVERS).is_some() {
        import.warn(format!(
            "{op}: operation servers are not imported; requests use {}",
            placeholder(BASE_URL_VAR)
        ));
    }

    let first_produces = operation
        .pointer("/produces/0")
        .and_then(Value::as_str)
        .or_else(|| spec.produces.first().map(String::as_str));
    if let Some(first) = first_produces
        && !headers.iter().any(|h| h.key.eq_ignore_ascii_case(ACCEPT))
    {
        headers.push(KeyValue::new(ACCEPT, first));
    }

    // An operation's own `security` replaces the root list; an empty one
    // means the operation takes no auth.
    let requirements = operation
        .get("security")
        .and_then(Value::as_array)
        .unwrap_or(&spec.security);
    let mut target = AuthTarget {
        headers: &mut headers,
        query: &mut query,
        cookies: &mut cookies,
    };
    apply_security(requirements, &spec.schemes, &mut target, import);

    if !cookies.is_empty() {
        headers.push(KeyValue::new(COOKIE, cookies.join("; ")));
    }

    let template = path.replace('{', "{{").replace('}', "}}");
    let mut url = format!("{}{template}", placeholder(BASE_URL_VAR));
    if !query.is_empty() {
        url.push('?');
        url.push_str(&query.join("&"));
    }

    let mut request = Request::new(method, url);
    request.headers = headers;
    request.body = body;
    request.meta = RequestMeta {
        name: text(operation, "operationId").or_else(|| text(operation, "summary")),
        description: text(operation, "description"),
        ..Default::default()
    };
    let folder = operation
        .pointer("/tags/0")
        .and_then(Value::as_str)
        .map(str::to_string);
    (folder, request)
}
