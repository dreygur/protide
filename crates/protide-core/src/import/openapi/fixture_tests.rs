//! End to end imports of the specs under `tests/fixtures/openapi`.

use super::parse_openapi;
use crate::import::ImportResult;
use http_parser::{HttpMethod, Request};
use serde_json::{Value, json};

const PETSTORE_30: &str = include_str!("../../../tests/fixtures/openapi/petstore-3.0.yaml");
const NOTES_31: &str = include_str!("../../../tests/fixtures/openapi/notes-3.1.yaml");
const SHOP_SWAGGER_20: &str = include_str!("../../../tests/fixtures/openapi/shop-swagger-2.0.json");

fn request<'a>(result: &'a ImportResult, name: &str) -> &'a Request {
    result
        .requests
        .iter()
        .find(|r| r.meta.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("no request named {name}"))
}

fn json_body(req: &Request) -> Value {
    serde_json::from_str(req.body.as_deref().expect("body")).expect("json body")
}

fn env_vars(result: &ImportResult, index: usize) -> (String, Vec<(&str, &str)>) {
    let env = &result.environments[index];
    let vars = env
        .variables
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    (env.name.clone(), vars)
}

fn assert_warned(result: &ImportResult, expected: &str) {
    assert!(
        result.warnings.iter().any(|w| w == expected),
        "missing warning {expected:?} in {:#?}",
        result.warnings
    );
}

#[test]
fn petstore_30_yaml_imports_end_to_end() {
    let result = parse_openapi(PETSTORE_30).unwrap();
    assert_eq!(result.name.as_deref(), Some("Petstore"));
    assert_eq!(result.requests.len(), 6);

    assert_eq!(
        env_vars(&result, 0),
        (
            "Production".to_string(),
            vec![("baseUrl", "https://eu.petstore.test/v1"), ("petId", "42")]
        )
    );
    assert_eq!(
        env_vars(&result, 1),
        (
            "http://localhost:8080/".to_string(),
            vec![("baseUrl", "http://localhost:8080"), ("petId", "42")]
        )
    );

    let list = request(&result, "listPets");
    assert_eq!(list.url, "{{baseUrl}}/pets?limit=20&tag={{tag}}");
    assert_eq!(list.get_header("X-Request-Id"), Some("{{X-Request-Id}}"));
    assert_eq!(list.get_header("Authorization"), Some("Bearer {{token}}"));

    let create = request(&result, "createPet");
    assert_eq!(create.get_header("Content-Type"), Some("application/json"));
    assert_eq!(
        json_body(create),
        json!({"id": 0, "name": "Rex", "owner": "string"})
    );

    let get = request(&result, "getPet");
    assert_eq!(get.url, "{{baseUrl}}/pets/{{petId}}");
    assert_eq!(get.get_header("Cookie"), Some("session={{session}}"));

    assert_eq!(
        request(&result, "deletePet").get_header("Authorization"),
        None
    );

    let upload = request(&result, "uploadPhoto");
    assert_eq!(
        upload.get_header("Content-Type"),
        Some("multipart/form-data")
    );
    assert_eq!(upload.body.as_deref(), Some("caption=On%20the%20beach"));

    let trace = request(&result, "traceDiag");
    assert_eq!(trace.method, HttpMethod::Trace);
    assert_eq!(trace.url, "{{baseUrl}}/diag");

    assert_warned(&result, "/diag: unknown method 'query' is not imported");
    assert_warned(
        &result,
        "security scheme 'digestAuth' (http) is not supported",
    );
    assert_warned(
        &result,
        "alternative security requirement 'apiKey' is not applied",
    );
    assert_warned(
        &result,
        "external $ref './common.yaml#/components/schemas/Owner' is not resolved",
    );
    assert_warned(
        &result,
        "POST /pets/{petId}/photo: file field 'photo' is not imported; attach the file by hand",
    );
    assert_eq!(result.warnings.len(), 5, "{:#?}", result.warnings);
}

#[test]
fn notes_31_yaml_imports_end_to_end() {
    let result = parse_openapi(NOTES_31).unwrap();
    assert_eq!(result.requests.len(), 2);
    assert_eq!(
        env_vars(&result, 0),
        (
            "Same origin".to_string(),
            vec![("baseUrl", "/api/v2"), ("noteId", "n_1")]
        )
    );

    let create = request(&result, "createNote");
    assert_eq!(create.get_header("Authorization"), Some("Bearer {{token}}"));
    assert_eq!(
        json_body(create),
        json!({"body": "milk, eggs", "kind": "note", "pinned": true, "title": "Groceries"})
    );

    let share = request(&result, "shareNote");
    assert_eq!(share.url, "{{baseUrl}}/notes/{{noteId}}/share");
    assert_eq!(share.get_header("Cookie"), Some("sid={{api_key}}"));
    assert_eq!(
        share.get_header("Content-Type"),
        Some("application/x-www-form-urlencoded")
    );
    assert_eq!(
        share.body.as_deref(),
        Some("email={{email}}&note=have%20a%20look")
    );

    assert_warned(
        &result,
        "server URL '/api/v2' is relative; set baseUrl to an absolute URL",
    );
    assert_warned(&result, "webhook 'noteCreated' is not imported");
    assert_warned(
        &result,
        "security scheme 'mtls' (mutualTLS) is not supported",
    );
    assert_eq!(result.warnings.len(), 3, "{:#?}", result.warnings);
}

#[test]
fn shop_swagger_20_json_imports_end_to_end() {
    let result = parse_openapi(SHOP_SWAGGER_20).unwrap();
    assert_eq!(result.requests.len(), 2);
    assert_eq!(
        env_vars(&result, 0),
        (
            "https://shop.test/v1".to_string(),
            vec![("baseUrl", "https://shop.test/v1"), ("orderId", "")]
        )
    );

    let order = request(&result, "createOrder");
    assert_eq!(order.url, "{{baseUrl}}/orders");
    assert_eq!(order.get_header("Content-Type"), Some("application/json"));
    assert_eq!(order.get_header("Accept"), Some("application/json"));
    assert_eq!(
        order.get_header("Authorization"),
        Some("Basic {{credentials}}")
    );
    assert_eq!(json_body(order), json!({"qty": 0, "sku": "SKU-1"}));

    let invoice = request(&result, "uploadInvoice");
    assert_eq!(
        invoice.url,
        "{{baseUrl}}/orders/{{orderId}}/invoice?api_key={{api_key}}"
    );
    assert_eq!(invoice.get_header("Authorization"), None);
    assert_eq!(
        invoice.get_header("Content-Type"),
        Some("multipart/form-data")
    );
    assert_eq!(invoice.body.as_deref(), Some("note={{note}}"));

    assert_warned(
        &result,
        "POST /orders/{orderId}/invoice: file field 'pdf' is not imported; attach the file by hand",
    );
    assert_eq!(result.warnings.len(), 1, "{:#?}", result.warnings);
}

#[test]
fn every_fixture_writes_back_as_parseable_http() {
    for spec in [PETSTORE_30, NOTES_31, SHOP_SWAGGER_20] {
        for req in parse_openapi(spec).unwrap().requests {
            let text = req.to_http();
            let parsed = http_parser::parse(&text).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
            assert_eq!(parsed[0].url, req.url, "{text}");
            assert_eq!(parsed[0].method, req.method, "{text}");
            assert_eq!(parsed[0].body, req.body, "{text}");
        }
    }
}
