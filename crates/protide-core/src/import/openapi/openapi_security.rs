use std::collections::HashMap;

use http_parser::KeyValue;
use serde_json::Value;

use super::Import;

const AUTHORIZATION: &str = "Authorization";
const SECURITY_SOURCES: [&str; 2] = ["/components/securitySchemes", "/securityDefinitions"];

#[derive(Debug, Clone)]
pub(super) enum SecuritySchemeInfo {
    /// http bearer, oauth2 and openIdConnect all send a bearer token
    BearerHttp,
    BasicHttp,
    ApiKeyHeader(String),
    ApiKeyQuery(String),
    ApiKeyCookie(String),
}

/// Where a request's auth lands.
pub(super) struct AuthTarget<'a> {
    pub(super) headers: &'a mut Vec<KeyValue>,
    pub(super) query: &'a mut Vec<String>,
    pub(super) cookies: &'a mut Vec<String>,
}

fn parse_security_scheme(def: &Value) -> Option<SecuritySchemeInfo> {
    let field = |key: &str| def.get(key).and_then(Value::as_str).unwrap_or("");
    match field("type") {
        "http" => match field("scheme").to_ascii_lowercase().as_str() {
            "bearer" => Some(SecuritySchemeInfo::BearerHttp),
            "basic" => Some(SecuritySchemeInfo::BasicHttp),
            _ => None,
        },
        // Swagger 2 spells basic auth as its own type
        "basic" => Some(SecuritySchemeInfo::BasicHttp),
        "oauth2" | "openIdConnect" => Some(SecuritySchemeInfo::BearerHttp),
        "apiKey" | "apikey" => {
            let name = field("name").to_string();
            if name.is_empty() {
                return None;
            }
            match field("in") {
                "header" => Some(SecuritySchemeInfo::ApiKeyHeader(name)),
                "query" => Some(SecuritySchemeInfo::ApiKeyQuery(name)),
                "cookie" => Some(SecuritySchemeInfo::ApiKeyCookie(name)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Security schemes from OAS 3 components and Swagger 2 securityDefinitions.
/// A scheme the importer cannot express is dropped with a warning.
pub(super) fn extract_security_schemes(
    root: &Value,
    import: &mut Import,
) -> HashMap<String, SecuritySchemeInfo> {
    let mut schemes = HashMap::new();
    for source in SECURITY_SOURCES {
        let Some(defs) = root.pointer(source).and_then(Value::as_object) else {
            continue;
        };
        for (name, def) in defs {
            match parse_security_scheme(def) {
                Some(info) => {
                    schemes.insert(name.clone(), info);
                }
                None => import.warn(format!(
                    "security scheme '{name}' ({}) is not supported",
                    def.get("type").and_then(Value::as_str).unwrap_or("no type")
                )),
            }
        }
    }
    schemes
}

fn push_header(headers: &mut Vec<KeyValue>, key: &str, value: &str) {
    if !headers.iter().any(|h| h.key.eq_ignore_ascii_case(key)) {
        headers.push(KeyValue::new(key, value));
    }
}

fn apply_scheme(info: &SecuritySchemeInfo, target: &mut AuthTarget) {
    match info {
        SecuritySchemeInfo::BearerHttp => {
            push_header(target.headers, AUTHORIZATION, "Bearer {{token}}")
        }
        SecuritySchemeInfo::BasicHttp => {
            push_header(target.headers, AUTHORIZATION, "Basic {{credentials}}")
        }
        SecuritySchemeInfo::ApiKeyHeader(name) => push_header(target.headers, name, "{{api_key}}"),
        SecuritySchemeInfo::ApiKeyQuery(name) => {
            let prefix = format!("{name}=");
            if !target.query.iter().any(|q| q.starts_with(&prefix)) {
                target.query.push(format!("{prefix}{{{{api_key}}}}"));
            }
        }
        SecuritySchemeInfo::ApiKeyCookie(name) => {
            target.cookies.push(format!("{name}={{{{api_key}}}}"))
        }
    }
}

/// Apply the first security requirement, every scheme in it, since a
/// requirement's schemes must all be sent. Later requirements are
/// alternatives the request cannot hold at once, so they are reported.
pub(super) fn apply_security(
    requirements: &[Value],
    schemes: &HashMap<String, SecuritySchemeInfo>,
    target: &mut AuthTarget,
    import: &mut Import,
) {
    let Some(first) = requirements.first().and_then(Value::as_object) else {
        return;
    };
    for name in first.keys() {
        match schemes.get(name) {
            Some(info) => apply_scheme(info, target),
            None => import.warn(format!(
                "security scheme '{name}' is not defined or not supported"
            )),
        }
    }
    for alternative in requirements[1..].iter().filter_map(Value::as_object) {
        let names: Vec<&str> = alternative.keys().map(String::as_str).collect();
        if !names.is_empty() {
            import.warn(format!(
                "alternative security requirement '{}' is not applied",
                names.join(" + ")
            ));
        }
    }
}
