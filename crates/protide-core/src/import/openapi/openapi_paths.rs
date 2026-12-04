//! One path item: a request per operation, and warnings for what is left out.

use http_parser::HttpMethod;
use serde_json::Value;

use super::openapi_body::placeholder;
use super::openapi_operations::parse_operation;
use super::openapi_servers::BASE_URL_VAR;
use super::schema::deref;
use super::{Import, Spec};

const METHODS: [&str; 8] = [
    "get", "post", "put", "patch", "delete", "head", "options", "trace",
];
/// Path item keys that are not operations
const PATH_ITEM_FIELDS: [&str; 5] = ["$ref", "summary", "description", "servers", "parameters"];
const EXTENSION_PREFIX: &str = "x-";

/// Warn about keys that are neither operations, path item fields nor
/// extensions, since their content is dropped.
fn warn_unknown_methods(path: &str, item: &Value, import: &mut Import) {
    let Some(fields) = item.as_object() else {
        return;
    };
    for key in fields.keys() {
        let known = METHODS.contains(&key.as_str()) || PATH_ITEM_FIELDS.contains(&key.as_str());
        if !known && !key.starts_with(EXTENSION_PREFIX) {
            import.warn(format!("{path}: unknown method '{key}' is not imported"));
        }
    }
}

/// Add a request for every operation of the path item at `path`.
pub(super) fn parse_path_item(path: &str, item: &Value, spec: &Spec, import: &mut Import) {
    let item = deref(item, spec.root);
    warn_unknown_methods(path, item, import);
    if item.get("servers").is_some() {
        import.warn(format!(
            "{path}: path servers are not imported; requests use {}",
            placeholder(BASE_URL_VAR)
        ));
    }
    let path_params = item
        .get("parameters")
        .and_then(Value::as_array)
        .map_or(&[][..], Vec::as_slice);

    for key in METHODS {
        let (Some(operation), Some(method)) = (item.get(key), HttpMethod::from_str(key)) else {
            continue;
        };
        let (folder, request) = parse_operation(path, method, operation, path_params, spec, import);
        import.result.add_request_in_folder(request, folder);
    }
}
