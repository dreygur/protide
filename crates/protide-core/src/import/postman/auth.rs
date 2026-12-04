//! Maps Postman auth onto request headers or the query string.

use base64::{Engine, engine::general_purpose::STANDARD};
use http_parser::KeyValue;
use serde_json::Value;

use super::types::{PostmanAuth, PostmanAuthParam};

const AUTHORIZATION: &str = "Authorization";
const NO_AUTH: &str = "noauth";
const QUERY_PLACEMENT: &str = "query";

/// A value as text: strings verbatim, anything else as JSON.
pub(super) fn value_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn param(params: Option<&Vec<PostmanAuthParam>>, key: &str) -> String {
    params
        .into_iter()
        .flatten()
        .find(|p| p.key.as_deref() == Some(key))
        .and_then(|p| p.value.as_ref())
        .map(value_text)
        .unwrap_or_default()
}

fn append_query(url: &mut String, key: &str, value: &str) {
    let separator = if url.contains('?') { '&' } else { '?' };
    url.push(separator);
    url.push_str(&format!(
        "{}={}",
        urlencoding::encode(key),
        urlencoding::encode(value)
    ));
}

/// Apply `auth` to the request. A type Protide cannot express comes back
/// as `Err` with its name, for the import warnings.
pub(super) fn apply_auth(
    auth: &PostmanAuth,
    headers: &mut Vec<KeyValue>,
    url: &mut String,
) -> Result<(), String> {
    match auth.kind.as_deref().unwrap_or(NO_AUTH) {
        NO_AUTH => {}
        "bearer" => {
            let token = param(auth.bearer.as_ref(), "token");
            headers.push(KeyValue::new(AUTHORIZATION, format!("Bearer {token}")));
        }
        "basic" => {
            let user = param(auth.basic.as_ref(), "username");
            let pass = param(auth.basic.as_ref(), "password");
            let encoded = STANDARD.encode(format!("{user}:{pass}"));
            headers.push(KeyValue::new(AUTHORIZATION, format!("Basic {encoded}")));
        }
        "apikey" => {
            let key = param(auth.apikey.as_ref(), "key");
            let value = param(auth.apikey.as_ref(), "value");
            if param(auth.apikey.as_ref(), "in") == QUERY_PLACEMENT {
                append_query(url, &key, &value);
            } else {
                headers.push(KeyValue::new(key, value));
            }
        }
        other => return Err(other.to_string()),
    }
    Ok(())
}
