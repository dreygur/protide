//! A spec's servers as environments that set `baseUrl`.

use serde_json::Value;

use super::Import;
use crate::models::Environment;

/// The variable every imported request URL starts with.
pub(super) const BASE_URL_VAR: &str = "baseUrl";

/// OpenAPI 3 treats a missing `servers` list as one server at "/".
const DEFAULT_SERVER_URL: &str = "/";
const DEFAULT_SCHEME: &str = "https";

/// Replace each `{name}` with the default of the server variable it names.
fn substitute_variables(url: &str, variables: Option<&Value>) -> String {
    let Some(variables) = variables.and_then(Value::as_object) else {
        return url.to_string();
    };
    variables.iter().fold(url.to_string(), |acc, (name, var)| {
        match var.get("default").and_then(Value::as_str) {
            Some(default) => acc.replace(&format!("{{{name}}}"), default),
            None => acc,
        }
    })
}

/// An environment setting `baseUrl` to `url`, warning when the URL is
/// relative since a request cannot be sent to it.
fn environment(name: &str, url: &str, import: &mut Import) -> Environment {
    if !url.contains("://") {
        import.warn(format!(
            "server URL '{url}' is relative; set {BASE_URL_VAR} to an absolute URL"
        ));
    }
    let mut env = Environment::new(name);
    env.set(BASE_URL_VAR, url.trim_end_matches('/'));
    env
}

/// Swagger 2's one server, built from `schemes`, `host` and `basePath`.
fn swagger2_environment(root: &Value, import: &mut Import) -> Environment {
    let base_path = root.get("basePath").and_then(Value::as_str).unwrap_or("");
    let url = match root.get("host").and_then(Value::as_str) {
        Some(host) => {
            let scheme = root
                .pointer("/schemes/0")
                .and_then(Value::as_str)
                .unwrap_or(DEFAULT_SCHEME);
            format!("{scheme}://{host}{base_path}")
        }
        None => base_path.to_string(),
    };
    let name = if url.is_empty() {
        DEFAULT_SERVER_URL
    } else {
        &url
    };
    environment(name, &url, import)
}

/// One environment per server, named by its description or else its URL.
pub(super) fn server_environments(root: &Value, import: &mut Import) -> Vec<Environment> {
    if root.get("swagger").is_some() {
        return vec![swagger2_environment(root, import)];
    }

    let servers = root
        .get("servers")
        .and_then(Value::as_array)
        .filter(|s| !s.is_empty());
    let Some(servers) = servers else {
        return vec![environment(DEFAULT_SERVER_URL, DEFAULT_SERVER_URL, import)];
    };
    servers
        .iter()
        .filter_map(|server| {
            let raw = server.get("url").and_then(Value::as_str)?;
            let url = substitute_variables(raw, server.get("variables"));
            let name = server
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or(&url)
                .to_string();
            Some(environment(&name, &url, import))
        })
        .collect()
}
