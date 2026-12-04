//! The `send_request` tool as MCP clients see it.

use serde_json::{Value, json};

pub(crate) const TOOL_NAME: &str = "send_request";
/// Methods `send_request` accepts; the tool schema lists the same ones.
pub(crate) const METHODS: [&str; 7] = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];

/// The `tools/list` result: one tool and its input schema.
pub(crate) fn tools_list() -> Value {
    json!({
        "tools": [{
            "name": TOOL_NAME,
            "description": "Execute an HTTP or GraphQL request. Returns status, headers, body, timing, and test assertion results.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "method": {
                        "type": "string",
                        "enum": METHODS,
                        "description": "HTTP method"
                    },
                    "url": {
                        "type": "string",
                        "description": "Request URL. Supports {{variable}} substitution with env_vars."
                    },
                    "headers": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "key": {"type": "string"},
                                "value": {"type": "string"}
                            },
                            "required": ["key", "value"]
                        }
                    },
                    "body": {
                        "type": "string",
                        "description": "Request body string (JSON, XML, plain text, etc.)"
                    },
                    "env_vars": {
                        "type": "object",
                        "additionalProperties": {"type": "string"},
                        "description": "Variables for {{variable}} substitution in url, headers, and body"
                    },
                    "mode": {
                        "type": "string",
                        "enum": ["http", "graphql"],
                        "description": "Request mode. Default: http."
                    },
                    "graphql_query": {
                        "type": "string",
                        "description": "GraphQL query string (required when mode is graphql)"
                    },
                    "graphql_variables": {
                        "type": "string",
                        "description": "GraphQL variables as a JSON string"
                    },
                    "graphql_operation_name": {
                        "type": "string",
                        "description": "GraphQL operation name (optional)"
                    },
                    "pre_script": {
                        "type": "string",
                        "description": "JavaScript run before the request is sent. Available globals: request.setUrl(url), request.setHeader(name, value), request.removeHeader(name), request.setBody(body), env.set(name, value), env.get(name), env.has(name), console.log(...)"
                    },
                    "post_script": {
                        "type": "string",
                        "description": "JavaScript run after the response arrives. Available globals: response.status, response.statusText, response.body, response.headers, response.time, response.size, response.json(), response.getHeader(name), env.set(name, value), console.log(...)"
                    },
                    "tests": {
                        "type": "string",
                        "description": "JavaScript test assertions. Use expect(value).toBe(x), .toEqual(x), .toBeTruthy(), .toBeFalsy(), .toContain(x), .toHaveLength(n), .toHaveProperty(path, value), .toMatch(pattern), .toBeGreaterThan(n), .toBeLessThan(n), and .not chaining. Example: expect(response.status).toBe(200)"
                    }
                },
                "required": ["method", "url"]
            }
        }]
    })
}
