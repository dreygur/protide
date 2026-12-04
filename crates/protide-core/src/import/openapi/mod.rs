//! OpenAPI/Swagger specification parser
//!
//! Parses OpenAPI 3.x and Swagger 2.0 specifications into HTTP requests,
//! plus one environment per server holding `baseUrl` and the path params.

mod openapi_body;
mod openapi_operations;
mod openapi_paths;
mod openapi_security;
mod openapi_servers;
mod schema;

use std::collections::HashMap;

use indexmap::IndexMap;
use serde_json::Value;

use super::{ImportError, ImportResult};
use openapi_paths::parse_path_item;
use openapi_security::{SecuritySchemeInfo, extract_security_schemes};
use openapi_servers::server_environments;

/// What every operation reads from the document root.
struct Spec<'a> {
    root: &'a Value,
    schemes: HashMap<String, SecuritySchemeInfo>,
    /// Swagger 2 `consumes`, the fallback for operations that name none
    consumes: Vec<String>,
    /// Swagger 2 `produces`, the fallback for operations that name none
    produces: Vec<String>,
    /// Root `security`, applied to operations without their own
    security: Vec<Value>,
}

/// The import being built, plus path params gathered for the environments.
struct Import {
    result: ImportResult,
    /// Path param name to its example, first seen wins
    path_vars: IndexMap<String, String>,
}

impl Import {
    /// Record a dropped item once; the same gap tends to repeat per operation.
    fn warn(&mut self, warning: String) {
        if !self.result.warnings.contains(&warning) {
            self.result.add_warning(warning);
        }
    }
}

/// Where a parameter goes: path, query, header, cookie, body or formData.
fn param_in(param: &Value) -> &str {
    param.get("in").and_then(Value::as_str).unwrap_or("")
}

/// A parameter's name, empty when the spec leaves it out.
fn param_name(param: &Value) -> &str {
    param.get("name").and_then(Value::as_str).unwrap_or("")
}

/// The strings of a JSON array, skipping anything else; empty when absent.
fn string_list(node: Option<&Value>) -> Vec<String> {
    node.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// Every $ref that points outside this document, which the importer cannot follow.
fn collect_external_refs(node: &Value, out: &mut Vec<String>) {
    let external = node
        .get("$ref")
        .and_then(Value::as_str)
        .filter(|r| !r.starts_with('#'));
    if let Some(reference) = external
        && !out.iter().any(|r| r == reference)
    {
        out.push(reference.to_string());
    }
    match node {
        Value::Object(map) => map.values().for_each(|v| collect_external_refs(v, out)),
        Value::Array(items) => items.iter().for_each(|v| collect_external_refs(v, out)),
        _ => {}
    }
}

/// Warn about what the importer cannot follow: external `$ref`s and webhooks.
fn warn_unsupported(root: &Value, import: &mut Import) {
    let mut external = Vec::new();
    collect_external_refs(root, &mut external);
    for reference in external {
        import.warn(format!("external $ref '{reference}' is not resolved"));
    }
    if let Some(webhooks) = root.get("webhooks").and_then(Value::as_object) {
        for name in webhooks.keys() {
            import.warn(format!("webhook '{name}' is not imported"));
        }
    }
}

/// Parse an OpenAPI 3 or Swagger 2 document, JSON or YAML, into one request
/// per operation and one environment per server.
pub fn parse_openapi(input: &str) -> Result<ImportResult, ImportError> {
    let root: Value = if input.trim().starts_with('{') {
        serde_json::from_str(input).map_err(ImportError::OpenApiJson)?
    } else {
        serde_yaml::from_str(input).map_err(ImportError::OpenApiYaml)?
    };
    if !root.is_object() {
        return Err(ImportError::OpenApiNotObject);
    }

    let mut import = Import {
        result: ImportResult::new(),
        path_vars: IndexMap::new(),
    };
    import.result.name = root
        .pointer("/info/title")
        .and_then(Value::as_str)
        .map(str::to_string);
    warn_unsupported(&root, &mut import);

    let spec = Spec {
        root: &root,
        schemes: extract_security_schemes(&root, &mut import),
        consumes: string_list(root.get("consumes")),
        produces: string_list(root.get("produces")),
        security: root
            .get("security")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default(),
    };
    let mut environments = server_environments(&root, &mut import);

    if let Some(paths) = root.get("paths").and_then(Value::as_object) {
        for (path, item) in paths {
            parse_path_item(path, item, &spec, &mut import);
        }
    }

    for env in &mut environments {
        for (name, value) in &import.path_vars {
            env.variables
                .entry(name.clone())
                .or_insert_with(|| value.clone());
        }
    }
    import.result.environments = environments;
    Ok(import.result)
}

#[cfg(test)]
mod fixture_tests;
#[cfg(test)]
mod regression_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use http_parser::HttpMethod;

    #[test]
    fn test_openapi3_simple() {
        let json = r#"{
            "openapi": "3.0.0",
            "info": {"title": "Test API"},
            "servers": [{"url": "https://api.example.com"}],
            "paths": {
                "/users": {
                    "get": {
                        "operationId": "getUsers",
                        "summary": "Get all users"
                    }
                }
            }
        }"#;

        let result = parse_openapi(json).unwrap();
        assert_eq!(result.name, Some("Test API".to_string()));
        assert_eq!(result.requests.len(), 1);
        assert_eq!(result.requests[0].method, HttpMethod::Get);
        assert_eq!(result.requests[0].url, "{{baseUrl}}/users");
        assert_eq!(result.requests[0].meta.name, Some("getUsers".to_string()));
        assert_eq!(
            result.environments[0].get("baseUrl").map(String::as_str),
            Some("https://api.example.com")
        );
    }

    #[test]
    fn test_swagger2_simple() {
        let json = r#"{
            "swagger": "2.0",
            "info": {"title": "Test API"},
            "host": "api.example.com",
            "basePath": "/v1",
            "schemes": ["https"],
            "paths": {
                "/users": {
                    "post": {
                        "operationId": "createUser"
                    }
                }
            }
        }"#;

        let result = parse_openapi(json).unwrap();
        assert_eq!(result.requests.len(), 1);
        assert_eq!(result.requests[0].method, HttpMethod::Post);
        assert_eq!(result.requests[0].url, "{{baseUrl}}/users");
        assert_eq!(
            result.environments[0].get("baseUrl").map(String::as_str),
            Some("https://api.example.com/v1")
        );
    }

    #[test]
    fn test_multiple_methods() {
        let json = r#"{
            "openapi": "3.0.0",
            "info": {"title": "Test"},
            "servers": [{"url": "https://api.example.com"}],
            "paths": {
                "/users/{id}": {
                    "get": {"operationId": "getUser"},
                    "put": {"operationId": "updateUser"},
                    "delete": {"operationId": "deleteUser"}
                }
            }
        }"#;

        let result = parse_openapi(json).unwrap();
        assert_eq!(result.requests.len(), 3);
    }

    #[test]
    fn test_request_body_example() {
        let json = r#"{
            "openapi": "3.0.0",
            "info": {"title": "Test"},
            "servers": [{"url": "https://api.example.com"}],
            "paths": {
                "/users": {
                    "post": {
                        "operationId": "createUser",
                        "requestBody": {
                            "content": {
                                "application/json": {
                                    "example": {"name": "John", "email": "john@example.com"}
                                }
                            }
                        }
                    }
                }
            }
        }"#;

        let result = parse_openapi(json).unwrap();
        assert_eq!(result.requests.len(), 1);
        assert!(result.requests[0].body.is_some());
        assert!(
            result.requests[0]
                .headers
                .iter()
                .any(|h| h.key == "Content-Type" && h.value == "application/json")
        );
    }

    #[test]
    fn test_path_params_converted() {
        let json = r#"{
            "openapi": "3.0.0",
            "info": {"title": "Test"},
            "servers": [{"url": "https://api.example.com"}],
            "paths": {
                "/users/{id}/posts/{postId}": {
                    "get": {"operationId": "getPost"}
                }
            }
        }"#;

        let result = parse_openapi(json).unwrap();
        assert_eq!(
            result.requests[0].url,
            "{{baseUrl}}/users/{{id}}/posts/{{postId}}"
        );
    }

    #[test]
    fn test_query_params_appended_to_url() {
        let json = r#"{
            "openapi": "3.0.0",
            "info": {"title": "Test"},
            "servers": [{"url": "https://api.example.com"}],
            "paths": {
                "/users": {
                    "get": {
                        "operationId": "listUsers",
                        "parameters": [
                            {"in": "query", "name": "page", "schema": {"type": "integer"}},
                            {"in": "query", "name": "limit", "schema": {"type": "integer"}}
                        ]
                    }
                }
            }
        }"#;

        let result = parse_openapi(json).unwrap();
        let url = &result.requests[0].url;
        assert_eq!(url, "{{baseUrl}}/users?page={{page}}&limit={{limit}}");
    }

    #[test]
    fn test_ref_resolution_in_schema() {
        let json = r##"{
            "openapi": "3.0.0",
            "info": {"title": "Test"},
            "servers": [{"url": "https://api.example.com"}],
            "components": {
                "schemas": {
                    "User": {
                        "type": "object",
                        "properties": {
                            "id": {"type": "integer"},
                            "name": {"type": "string"}
                        }
                    }
                }
            },
            "paths": {
                "/users": {
                    "post": {
                        "operationId": "createUser",
                        "requestBody": {
                            "content": {
                                "application/json": {
                                    "schema": {"$ref": "#/components/schemas/User"}
                                }
                            }
                        }
                    }
                }
            }
        }"##;

        let result = parse_openapi(json).unwrap();
        let body = result.requests[0]
            .body
            .as_ref()
            .expect("body must exist for $ref schema");
        let parsed: serde_json::Value =
            serde_json::from_str(body).expect("body must be valid JSON");
        assert!(
            parsed.get("id").is_some(),
            "id property missing from generated body"
        );
        assert!(
            parsed.get("name").is_some(),
            "name property missing from generated body"
        );
    }

    #[test]
    fn test_path_level_parameters() {
        let json = r#"{
            "openapi": "3.0.0",
            "info": {"title": "Test"},
            "servers": [{"url": "https://api.example.com"}],
            "paths": {
                "/users": {
                    "parameters": [
                        {"in": "header", "name": "X-Tenant", "schema": {"type": "string"}}
                    ],
                    "get": {"operationId": "listUsers"},
                    "post": {"operationId": "createUser"}
                }
            }
        }"#;

        let result = parse_openapi(json).unwrap();
        assert_eq!(result.requests.len(), 2);
        for req in &result.requests {
            assert!(
                req.headers.iter().any(|h| h.key == "X-Tenant"),
                "path-level X-Tenant header missing from {}",
                req.meta.name.as_deref().unwrap_or("?")
            );
        }
    }

    #[test]
    fn test_tags_become_folder() {
        let json = r#"{
            "openapi": "3.0.0",
            "info": {"title": "Test"},
            "servers": [{"url": "https://api.example.com"}],
            "paths": {
                "/users": {
                    "get": {
                        "operationId": "listUsers",
                        "tags": ["users"]
                    },
                    "post": {
                        "operationId": "createUser",
                        "tags": ["users"]
                    }
                },
                "/posts": {
                    "get": {
                        "operationId": "listPosts",
                        "tags": ["posts"]
                    }
                }
            }
        }"#;

        let result = parse_openapi(json).unwrap();
        assert_eq!(result.requests.len(), 3);
        assert_eq!(result.request_folders.len(), 3);
        assert!(
            result
                .request_folders
                .iter()
                .any(|f| f.as_deref() == Some("users"))
        );
        assert!(
            result
                .request_folders
                .iter()
                .any(|f| f.as_deref() == Some("posts"))
        );
    }

    #[test]
    fn test_bearer_security_scheme() {
        let json = r#"{
            "openapi": "3.0.0",
            "info": {"title": "Test"},
            "servers": [{"url": "https://api.example.com"}],
            "components": {
                "securitySchemes": {
                    "bearerAuth": {
                        "type": "http",
                        "scheme": "bearer"
                    }
                }
            },
            "security": [{"bearerAuth": []}],
            "paths": {
                "/users": {
                    "get": {"operationId": "listUsers"}
                }
            }
        }"#;

        let result = parse_openapi(json).unwrap();
        assert!(
            result.requests[0]
                .headers
                .iter()
                .any(|h| h.key == "Authorization" && h.value.starts_with("Bearer")),
            "Bearer auth header missing"
        );
    }

    #[test]
    fn test_allof_schema() {
        let json = r##"{
            "openapi": "3.0.0",
            "info": {"title": "Test"},
            "servers": [{"url": "https://api.example.com"}],
            "components": {
                "schemas": {
                    "Base": {
                        "type": "object",
                        "properties": {
                            "id": {"type": "integer"}
                        }
                    }
                }
            },
            "paths": {
                "/items": {
                    "post": {
                        "operationId": "createItem",
                        "requestBody": {
                            "content": {
                                "application/json": {
                                    "schema": {
                                        "allOf": [
                                            {"$ref": "#/components/schemas/Base"},
                                            {
                                                "type": "object",
                                                "properties": {
                                                    "name": {"type": "string"}
                                                }
                                            }
                                        ]
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }"##;

        let result = parse_openapi(json).unwrap();
        let body = result.requests[0]
            .body
            .as_ref()
            .expect("allOf body must exist");
        let parsed: serde_json::Value =
            serde_json::from_str(body).expect("body must be valid JSON");
        assert!(parsed.get("id").is_some(), "id from allOf Base missing");
        assert!(
            parsed.get("name").is_some(),
            "name from allOf inline missing"
        );
    }
}
