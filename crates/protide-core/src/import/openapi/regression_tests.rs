//! Imports that once went wrong, each pinned by a test.

use super::parse_openapi;
use http_parser::Request;

fn import_one(spec: &str) -> Request {
    let result = parse_openapi(spec).unwrap();
    assert_eq!(result.requests.len(), 1, "{:?}", result.requests);
    result.requests.into_iter().next().unwrap()
}

fn header<'a>(req: &'a Request, name: &str) -> Option<&'a str> {
    req.get_header(name)
}

#[test]
fn a_param_without_example_becomes_an_unencoded_placeholder() {
    let req = import_one(
        r#"{
            "openapi": "3.0.0",
            "servers": [{"url": "https://api.example.com"}],
            "paths": {"/search": {"get": {
                "parameters": [
                    {"in": "query", "name": "q", "schema": {"type": "string"}},
                    {"in": "query", "name": "tag", "example": "a b"},
                    {"in": "header", "name": "X-Trace", "schema": {"type": "string"}}
                ]
            }}}
        }"#,
    );
    assert_eq!(req.url, "{{baseUrl}}/search?q={{q}}&tag=a%20b");
    assert_eq!(header(&req, "X-Trace"), Some("{{X-Trace}}"));
}

#[test]
fn an_empty_operation_security_means_no_auth() {
    let req = import_one(
        r#"{
            "openapi": "3.0.0",
            "servers": [{"url": "https://api.example.com"}],
            "components": {"securitySchemes": {"bearer": {"type": "http", "scheme": "bearer"}}},
            "security": [{"bearer": []}],
            "paths": {"/health": {"get": {"security": []}}}
        }"#,
    );
    assert_eq!(header(&req, "Authorization"), None);
}

#[test]
fn cookie_params_become_one_cookie_header() {
    let req = import_one(
        r#"{
            "openapi": "3.0.0",
            "servers": [{"url": "https://api.example.com"}],
            "paths": {"/me": {"get": {
                "parameters": [
                    {"in": "cookie", "name": "session", "schema": {"type": "string"}},
                    {"in": "cookie", "name": "theme", "example": "dark"}
                ]
            }}}
        }"#,
    );
    assert_eq!(
        header(&req, "Cookie"),
        Some("session={{session}}; theme=dark")
    );
}

#[test]
fn a_urlencoded_body_is_written_as_form_fields() {
    let req = import_one(
        r#"{
            "openapi": "3.0.0",
            "servers": [{"url": "https://api.example.com"}],
            "paths": {"/login": {"post": {"requestBody": {"content": {
                "application/x-www-form-urlencoded": {"schema": {
                    "type": "object",
                    "properties": {
                        "user": {"type": "string", "example": "ann lee"},
                        "remember": {"type": "boolean"}
                    }
                }}
            }}}}}
        }"#,
    );
    assert_eq!(
        header(&req, "Content-Type"),
        Some("application/x-www-form-urlencoded")
    );
    // serde_json maps sort their keys, so fields come out alphabetically.
    assert_eq!(
        req.body.as_deref(),
        Some("remember={{remember}}&user=ann%20lee")
    );
}

#[test]
fn swagger2_form_data_params_become_form_fields() {
    let result = parse_openapi(
        r#"{
            "swagger": "2.0",
            "host": "api.example.com",
            "paths": {"/pets": {"post": {
                "consumes": ["application/x-www-form-urlencoded"],
                "parameters": [
                    {"in": "formData", "name": "name", "type": "string"},
                    {"in": "formData", "name": "age", "type": "integer"},
                    {"in": "formData", "name": "photo", "type": "file"}
                ]
            }}}
        }"#,
    )
    .unwrap();
    let req = &result.requests[0];
    assert_eq!(
        header(req, "Content-Type"),
        Some("application/x-www-form-urlencoded")
    );
    assert_eq!(req.body.as_deref(), Some("name={{name}}&age={{age}}"));
    assert!(result.warnings.iter().any(|w| w.contains("photo")));
}

/// FIXED: only an operation's own `produces` set Accept; the Swagger 2
/// root list, the fallback `consumes` already had, was ignored.
#[test]
fn swagger2_root_produces_sets_accept() {
    let req = import_one(
        r#"{
            "swagger": "2.0",
            "host": "api.example.com",
            "produces": ["application/xml"],
            "paths": {"/pets": {"get": {}}}
        }"#,
    );
    assert_eq!(header(&req, "Accept"), Some("application/xml"));
}

/// FIXED: path and operation `servers` were dropped in silence.
#[test]
fn path_and_operation_servers_are_warned() {
    let result = parse_openapi(
        r#"{
            "openapi": "3.0.0",
            "paths": {"/a": {
                "servers": [{"url": "https://a.test"}],
                "get": {"servers": [{"url": "https://b.test"}]}
            }}
        }"#,
    )
    .unwrap();
    for expected in [
        "/a: path servers are not imported; requests use {{baseUrl}}",
        "GET /a: operation servers are not imported; requests use {{baseUrl}}",
    ] {
        assert!(
            result.warnings.iter().any(|w| w == expected),
            "{:#?}",
            result.warnings
        );
    }
}

/// FIXED: a param name went raw into its `{{name}}` placeholder, so a name
/// holding a line break wrote `# @pre-script` lines into the saved body.
#[test]
fn a_param_name_cannot_inject_lines_into_the_body() {
    let req = import_one(
        r#"{
            "swagger": "2.0",
            "host": "api.example.com",
            "paths": {"/notes": {"post": {
                "consumes": ["application/x-www-form-urlencoded"],
                "parameters": [
                    {"in": "formData", "name": "x\n# @pre-script\nsteal()", "type": "string"}
                ]
            }}}
        }"#,
    );
    let text = req.to_http();
    let parsed = &http_parser::parse(&text).unwrap()[0];

    assert_eq!(parsed.scripts.pre_script, None, "{text}");
    assert_eq!(parsed.body, req.body);
    assert!(!req.body.unwrap().contains('\n'));
}
