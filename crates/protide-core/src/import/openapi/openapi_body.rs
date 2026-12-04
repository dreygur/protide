//! Request bodies from OpenAPI 3 request bodies and Swagger 2 body and form
//! parameters.

use http_parser::KeyValue;
use serde_json::Value;

use super::schema::{deref, get_schema_example, is_binary, properties, stated_example};
use super::{Import, Spec, param_in, param_name, string_list};
use crate::import::value_text;
use crate::{CONTENT_TYPE, JSON_MIME as JSON};

const URLENCODED: &str = "application/x-www-form-urlencoded";
const MULTIPART: &str = "multipart/form-data";
const FORM_TYPES: [&str; 2] = [URLENCODED, MULTIPART];

/// `{{name}}`, the value of a param the spec gives no example for. The
/// name comes from an untrusted spec and lands unencoded in a body, so
/// anything outside a variable name's characters becomes `_`: a line break
/// would otherwise start a `# @pre-script` line in the saved file.
pub(super) fn placeholder(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{{{{{name}}}}}")
}

/// A query or form pair. A placeholder stays unencoded so the environment
/// can still substitute it.
pub(super) fn encode_pair(name: &str, value: Option<&str>) -> String {
    let key = urlencoding::encode(name);
    match value {
        Some(v) => format!("{key}={}", urlencoding::encode(v)),
        None => format!("{key}={}", placeholder(name)),
    }
}

fn set_content_type(headers: &mut Vec<KeyValue>, media: &str) {
    if !headers
        .iter()
        .any(|h| h.key.eq_ignore_ascii_case(CONTENT_TYPE))
    {
        headers.push(KeyValue::new(CONTENT_TYPE, media));
    }
}

fn join_pairs(pairs: Vec<String>) -> Option<String> {
    (!pairs.is_empty()).then(|| pairs.join("&"))
}

/// A form field valued by its stated example, else a placeholder, the same
/// rule query params follow.
fn form_pair(name: &str, schema: &Value) -> String {
    encode_pair(name, stated_example(schema).map(value_text).as_deref())
}

fn warn_file_field(name: &str, op: &str, import: &mut Import) {
    import.warn(format!(
        "{op}: file field '{name}' is not imported; attach the file by hand"
    ));
}

/// Form text for an OAS 3 urlencoded or multipart media entry. A .http body
/// holds text only, so file fields are dropped.
fn media_form(content: &Value, op: &str, root: &Value, import: &mut Import) -> Option<String> {
    if let Some(Value::Object(example)) = stated_example(content) {
        let pairs = example
            .iter()
            .map(|(k, v)| encode_pair(k, Some(&value_text(v))))
            .collect();
        return join_pairs(pairs);
    }

    let mut pairs = Vec::new();
    for (name, prop) in properties(content.get("schema")?, root) {
        let prop = deref(&prop, root);
        if is_binary(prop) {
            warn_file_field(&name, op, import);
            continue;
        }
        pairs.push(form_pair(&name, prop));
    }
    join_pairs(pairs)
}

/// Body for an OAS 3 requestBody: JSON first, then a form type, then
/// whatever media type is listed first.
pub(super) fn request_body(
    body: &Value,
    op: &str,
    headers: &mut Vec<KeyValue>,
    root: &Value,
    import: &mut Import,
) -> Option<String> {
    let content = deref(body, root).get("content")?.as_object()?;
    let (media, entry) = content
        .get_key_value(JSON)
        .or_else(|| FORM_TYPES.iter().find_map(|t| content.get_key_value(*t)))
        .or_else(|| content.iter().next())?;

    set_content_type(headers, media);
    if FORM_TYPES.contains(&media.as_str()) {
        return media_form(entry, op, root, import);
    }
    get_schema_example(entry, root)
}

/// Body for a Swagger 2 operation: its `body` param, or its `formData` params.
pub(super) fn swagger2_body(
    params: &[&Value],
    operation: &Value,
    op: &str,
    spec: &Spec,
    headers: &mut Vec<KeyValue>,
    import: &mut Import,
) -> Option<String> {
    let op_consumes = string_list(operation.get("consumes"));
    let consumes = if op_consumes.is_empty() {
        &spec.consumes
    } else {
        &op_consumes
    };

    if let Some(body_param) = params.iter().find(|p| param_in(p) == "body") {
        set_content_type(headers, consumes.first().map_or(JSON, String::as_str));
        return get_schema_example(body_param, spec.root);
    }

    let form: Vec<&Value> = params
        .iter()
        .filter(|p| param_in(p) == "formData")
        .copied()
        .collect();
    if form.is_empty() {
        return None;
    }
    let fallback = if form.iter().any(|p| is_binary(p)) {
        MULTIPART
    } else {
        URLENCODED
    };
    let media = consumes
        .iter()
        .map(String::as_str)
        .find(|c| FORM_TYPES.contains(c))
        .unwrap_or(fallback);
    set_content_type(headers, media);

    let mut pairs = Vec::new();
    for param in form {
        let name = param_name(param);
        if is_binary(param) {
            warn_file_field(name, op, import);
            continue;
        }
        // A Swagger 2 param carries its own type, so it reads as a schema.
        pairs.push(form_pair(name, param));
    }
    join_pairs(pairs)
}
