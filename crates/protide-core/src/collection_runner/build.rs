//! Turning a parsed request into what the executor sends.

use std::collections::HashMap;

use http_parser::{Protocol, Request};

use super::RunSettings;
use crate::execution::{ExecutionBody, ExecutionMode, ExecutionRequest};

/// Substitute `{{var}}` in `input` using `env`.
///
/// Delegates to `Environment::substitute`, which performs a single left to right
/// scan rather than N sequential whole string replaces. That avoids cascading
/// substitution when a variable's value itself contains `{{...}}` shaped text
/// (for example a value captured via `@set` from a prior response in the chain).
pub(crate) fn substitute(input: &str, env: &HashMap<String, String>) -> String {
    let mut environment = crate::models::Environment::new(String::new());
    environment.variables = env.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
    environment.substitute(input)
}

/// The GraphQL query, variables and operation name held in a JSON body.
fn graphql_mode(body: &str) -> Result<ExecutionMode, String> {
    let json: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("GraphQL body is not valid JSON: {}", e))?;
    let variables = json
        .get("variables")
        .map(serde_json::Value::to_string)
        .unwrap_or_default();
    Ok(ExecutionMode::GraphQL {
        query: json["query"].as_str().unwrap_or("").to_string(),
        variables,
        operation_name: json["operationName"].as_str().map(str::to_string),
    })
}

/// Body and mode for `req`, or why the runner cannot send it.
fn body_and_mode(req: &Request, body: String) -> Result<(ExecutionBody, ExecutionMode), String> {
    match req.protocol() {
        Protocol::Http if body.is_empty() => Ok((ExecutionBody::None, ExecutionMode::Http)),
        Protocol::Http => Ok((ExecutionBody::Text(body), ExecutionMode::Http)),
        Protocol::GraphQL => Ok((ExecutionBody::None, graphql_mode(&body)?)),
        other => Err(format!(
            "{:?} requests are not supported in the collection runner",
            other
        )),
    }
}

/// Build an ExecutionRequest from a parsed request and the current env.
pub(super) fn build_execution_request(
    req: &Request,
    env: &HashMap<String, String>,
    settings: &RunSettings,
) -> Result<ExecutionRequest, String> {
    let sub = |s: &str| substitute(s, env);
    let headers = req
        .headers
        .iter()
        .filter(|h| h.enabled)
        .map(|h| (sub(&h.key), sub(&h.value)))
        .collect();
    let body = req.body.as_deref().map(sub).unwrap_or_default();
    let (body, mode) = body_and_mode(req, body)?;

    Ok(ExecutionRequest {
        method: req.method.as_str().to_string(),
        url: sub(&req.url),
        headers,
        body,
        mode,
        pre_script: req.scripts.pre_script.clone().unwrap_or_default(),
        post_script: req.scripts.post_script.clone().unwrap_or_default(),
        tests: req.scripts.tests.clone().unwrap_or_default(),
        env_vars: env.clone(),
        variable_extractions: req.meta.variable_extractions.clone(),
        timeout_secs: settings.timeout_secs,
        verify_ssl: settings.verify_ssl,
        impersonate_browser: false,
    })
}
