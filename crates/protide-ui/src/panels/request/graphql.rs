use super::*;
use gpui::Context;

/// The introspection query a schema fetch sends.
const INTROSPECTION: &str = "{__schema{types{name kind description}}}";
const INTROSPECTION_TIMEOUT_SECS: u64 = 15;

/// The schema an introspection response describes.
fn introspection_result(
    result: Result<protide_core::execution::ExecutionResult, String>,
) -> GraphqlSchemaState {
    let body = match result {
        Ok(data) => data.body,
        Err(e) => return GraphqlSchemaState::Error(e),
    };
    match serde_json::from_str::<serde_json::Value>(&body) {
        Ok(json) => extract_schema_types(&json),
        Err(e) => GraphqlSchemaState::Error(format!("Parse error: {e}")),
    }
}

impl<E: WebSocketExecutor> RequestPanel<E> {
    /// The `{"query", "variables", "operationName"}` object a GraphQL request
    /// posts, its fields passed through `substitute`.
    pub(super) fn graphql_body<F>(&self, substitute: &F, cx: &gpui::App) -> String
    where
        F: Fn(&str) -> String,
    {
        let query = substitute(&self.graphql_query_editor.read(cx).value());
        let variables = substitute(&self.graphql_variables_editor.read(cx).value());
        let mut obj = serde_json::Map::new();
        obj.insert("query".to_string(), serde_json::Value::String(query));
        if !variables.trim().is_empty()
            && let Ok(v) = serde_json::from_str::<serde_json::Value>(&variables)
        {
            obj.insert("variables".to_string(), v);
        }
        if !self.graphql_operation_name.trim().is_empty() {
            let name = substitute(&self.graphql_operation_name);
            obj.insert("operationName".to_string(), serde_json::Value::String(name));
        }
        serde_json::to_string_pretty(&serde_json::Value::Object(obj)).unwrap_or_default()
    }

    /// Fetch the GraphQL schema with an introspection query to `self.url`,
    /// sending the request's headers and auth. It runs as the panel's
    /// request, so Cancel stops it and a cancelled result is dropped.
    pub(super) fn fetch_graphql_schema(&mut self, cx: &mut Context<Self>) {
        if self.is_loading() || self.url.is_empty() {
            return;
        }
        let env_state = self
            .explorer_panel
            .as_ref()
            .map(|p| p.read(cx).env_state().clone());
        let substitute = |s: &str| {
            env_state
                .as_ref()
                .map_or_else(|| s.to_string(), |env| env.substitute(s))
        };
        let req = ExecutionRequest {
            method: "POST".to_string(),
            url: self.with_auth_query(substitute(&self.url), &substitute),
            headers: self.wire_headers(&substitute),
            body: ExecutionBody::None,
            mode: ExecutionMode::GraphQL {
                query: INTROSPECTION.to_string(),
                variables: String::new(),
                operation_name: None,
            },
            pre_script: String::new(),
            post_script: String::new(),
            tests: String::new(),
            env_vars: Default::default(),
            variable_extractions: Vec::new(),
            timeout_secs: INTROSPECTION_TIMEOUT_SECS,
            verify_ssl: self.verify_ssl,
            impersonate_browser: self.impersonate_browser,
        };

        self.graphql_schema = GraphqlSchemaState::Loading;
        self.spawn_request(
            move |cancel| protide_core::execution::execute(req, cancel),
            |panel, result, cx| {
                panel.graphql_schema = introspection_result(result);
                cx.notify();
            },
            cx,
        );
    }

    /// Import a GraphQL schema from a local .graphql or .json file.
    pub(super) fn import_graphql_schema_file(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let picked = rfd::AsyncFileDialog::new()
                .add_filter("GraphQL Schema", &["graphql", "gql", "json"])
                .pick_file()
                .await;
            if let Some(file) = picked {
                let path = file.path().to_path_buf();
                let result = cx
                    .background_executor()
                    .spawn(async move { parse_schema_file(&path) })
                    .await;
                cx.update(|cx| {
                    let _ = this.update(cx, |panel, cx| {
                        panel.graphql_schema = result;
                        cx.notify();
                    });
                });
            }
        })
        .detach();
    }
}

pub(super) fn extract_schema_types(json: &serde_json::Value) -> GraphqlSchemaState {
    let types = json
        .pointer("/data/__schema/types")
        .and_then(|v| v.as_array());
    match types {
        None => GraphqlSchemaState::Error("Unexpected introspection response shape".into()),
        Some(arr) => {
            let types: Vec<GqlSchemaType> = arr
                .iter()
                .filter_map(|t| {
                    let name = t.get("name")?.as_str()?.to_string();
                    if name.starts_with("__") {
                        return None;
                    }
                    Some(GqlSchemaType {
                        name,
                        kind: t
                            .get("kind")
                            .and_then(|k| k.as_str())
                            .unwrap_or("")
                            .to_string(),
                    })
                })
                .collect();
            GraphqlSchemaState::Loaded(types)
        }
    }
}

pub(super) fn parse_schema_file(path: &std::path::Path) -> GraphqlSchemaState {
    let content = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => return GraphqlSchemaState::Error(e.to_string()),
    };

    if let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) {
        return extract_schema_types(&json);
    }

    let types: Vec<GqlSchemaType> = content
        .lines()
        .filter_map(|line| {
            let t = line.trim();
            for prefix in &[
                "type ",
                "interface ",
                "enum ",
                "union ",
                "input ",
                "scalar ",
            ] {
                if let Some(after) = t.strip_prefix(prefix) {
                    let rest = after.split_whitespace().next()?;
                    let name = rest.trim_end_matches('{').to_string();
                    if !name.starts_with("__") {
                        return Some(GqlSchemaType {
                            name,
                            kind: prefix.trim().to_uppercase(),
                        });
                    }
                }
            }
            None
        })
        .collect();

    if types.is_empty() {
        GraphqlSchemaState::Error("No type definitions found in file".into())
    } else {
        GraphqlSchemaState::Loaded(types)
    }
}
