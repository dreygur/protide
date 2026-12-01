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
fn a_multipart_body_drops_binary_fields_with_a_warning() {
    let result = parse_openapi(
        r#"{
            "openapi": "3.0.0",
            "servers": [{"url": "https://api.example.com"}],
            "paths": {"/upload": {"post": {"requestBody": {"content": {
                "multipart/form-data": {"schema": {
                    "type": "object",
                    "properties": {
                        "title": {"type": "string", "example": "cat"},
                        "file": {"type": "string", "format": "binary"}
                    }
                }}
            }}}}}
        }"#,
    )
    .unwrap();
    let req = &result.requests[0];
    assert_eq!(header(req, "Content-Type"), Some("multipart/form-data"));
    assert_eq!(req.body.as_deref(), Some("title=cat"));
    assert!(
        result.warnings.iter().any(|w| w.contains("file")),
        "{:?}",
        result.warnings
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

fn body_json(spec_schema: &str) -> serde_json::Value {
    let spec = format!(
        r##"{{
            "openapi": "3.1.0",
            "servers": [{{"url": "https://api.example.com"}}],
            "components": {{"schemas": {{
                "Base": {{"type": "object", "properties": {{"id": {{"type": "integer"}}}}}},
                "Tree": {{"allOf": [
                    {{"$ref": "#/components/schemas/Base"}},
                    {{"properties": {{"parent": {{"$ref": "#/components/schemas/Tree"}}}}}}
                ]}}
            }}}},
            "paths": {{"/x": {{"post": {{"requestBody": {{"content": {{
                "application/json": {{"schema": {spec_schema}}}
            }}}}}}}}}}
        }}"##
    );
    let req = import_one(&spec);
    serde_json::from_str(req.body.as_deref().expect("body")).expect("json body")
}

#[test]
fn one_of_and_any_of_use_the_first_branch() {
    let body = body_json(
        r#"{"oneOf": [{"type": "object", "properties": {"a": {"type": "integer"}}}, {"type": "string"}]}"#,
    );
    assert_eq!(body, serde_json::json!({"a": 0}));
    let body = body_json(
        r#"{"type": "object", "properties": {"v": {"anyOf": [{"type": "boolean"}, {"type": "string"}]}}}"#,
    );
    assert_eq!(body, serde_json::json!({"v": true}));
}

#[test]
fn all_of_merges_inside_properties_and_stops_on_cycles() {
    let body = body_json(
        r##"{"type": "object", "properties": {"node": {"$ref": "#/components/schemas/Tree"}}}"##,
    );
    assert_eq!(body, serde_json::json!({"node": {"id": 0, "parent": {}}}));
}

#[test]
fn a_type_array_uses_the_first_non_null_type() {
    let body =
        body_json(r#"{"type": "object", "properties": {"n": {"type": ["null", "integer"]}}}"#);
    assert_eq!(body, serde_json::json!({"n": 0}));
}

#[test]
fn const_wins_and_examples_fill_in_for_example() {
    let body = body_json(
        r#"{"type": "object", "properties": {
            "kind": {"type": "string", "const": "user", "example": "other"},
            "name": {"type": "string", "examples": ["Ann", "Bob"]}
        }}"#,
    );
    assert_eq!(body, serde_json::json!({"kind": "user", "name": "Ann"}));
}

#[test]
fn param_examples_map_supplies_the_value() {
    let req = import_one(
        r#"{
            "openapi": "3.0.0",
            "servers": [{"url": "https://api.example.com"}],
            "paths": {"/s": {"get": {"parameters": [
                {"in": "query", "name": "q", "examples": {"first": {"value": "red"}}}
            ]}}}
        }"#,
    );
    assert_eq!(req.url, "{{baseUrl}}/s?q=red");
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
