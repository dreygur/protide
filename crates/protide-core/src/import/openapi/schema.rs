use std::collections::HashSet;

use serde_json::{Map, Value};

const NULL_TYPE: &str = "null";
const COMBINATORS: [&str; 2] = ["oneOf", "anyOf"];
const BINARY_FORMAT: &str = "binary";
const SWAGGER_FILE_TYPE: &str = "file";

/// Resolve a local JSON $ref like "#/components/schemas/Foo"
pub(super) fn resolve_ref<'a>(root: &'a Value, reference: &str) -> Option<&'a Value> {
    let path = reference.strip_prefix("#/")?;
    let mut current = root;
    for segment in path.split('/') {
        let key = segment.replace("~1", "/").replace("~0", "~");
        current = current.get(&key)?;
    }
    Some(current)
}

/// Follow a local $ref; a node without one, or with a dangling one, is returned as is.
pub(super) fn deref<'a>(node: &'a Value, root: &'a Value) -> &'a Value {
    match node.get("$ref").and_then(Value::as_str) {
        Some(reference) => resolve_ref(root, reference).unwrap_or(node),
        None => node,
    }
}

/// First entry of a 3.1 `examples` array, or the `value` of the first entry
/// of an `examples` map of Example Objects.
fn first_example(examples: &Value) -> Option<&Value> {
    match examples {
        Value::Array(items) => items.first(),
        Value::Object(map) => map.values().next()?.get("value"),
        _ => None,
    }
}

/// The value a node states outright. `const` is the only valid value, so it
/// beats `example`.
pub(super) fn stated_example(node: &Value) -> Option<&Value> {
    node.get("const")
        .or_else(|| node.get("example"))
        .or_else(|| node.get("examples").and_then(first_example))
}

/// A value as request text: strings verbatim, anything else as JSON.
pub(super) fn value_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// The type a schema names; a 3.1 type array yields its first non null entry.
fn schema_type(schema: &Value) -> Option<&str> {
    let named = match schema.get("type") {
        Some(Value::String(t)) => Some(t.as_str()),
        Some(Value::Array(types)) => types
            .iter()
            .filter_map(Value::as_str)
            .find(|t| *t != NULL_TYPE),
        _ => None,
    };
    named.or_else(|| {
        if schema.get("properties").is_some() {
            Some("object")
        } else if schema.get("items").is_some() {
            Some("array")
        } else {
            None
        }
    })
}

/// Whether a form field carries file content rather than text.
pub(super) fn is_binary(schema: &Value) -> bool {
    schema_type(schema) == Some(SWAGGER_FILE_TYPE)
        || schema.get("format").and_then(Value::as_str) == Some(BINARY_FORMAT)
}

fn string_example(format: Option<&str>) -> Value {
    let text = match format {
        Some("email") => "user@example.com",
        Some("uri") | Some("url") => "https://example.com",
        Some("uuid") => "550e8400-e29b-41d4-a716-446655440000",
        Some("date") => "2024-01-01",
        Some("date-time") => "2024-01-01T00:00:00Z",
        _ => "string",
    };
    Value::String(text.to_string())
}

fn property_example(schema: &Value, root: &Value, visited: &mut HashSet<String>) -> Value {
    example(schema, root, visited).unwrap_or_else(|| string_example(None))
}

fn object_example(
    schema: &Value,
    root: &Value,
    visited: &mut HashSet<String>,
) -> Map<String, Value> {
    let mut obj = Map::new();
    if let Some(props) = schema.get("properties").and_then(Value::as_object) {
        for (key, prop) in props {
            obj.insert(key.clone(), property_example(prop, root, visited));
        }
    }
    obj
}

/// Own properties plus every allOf part that yields an object.
fn all_of_example(
    schema: &Value,
    parts: &[Value],
    root: &Value,
    visited: &mut HashSet<String>,
) -> Value {
    let mut merged = object_example(schema, root, visited);
    for part in parts {
        if let Some(Value::Object(map)) = example(part, root, visited) {
            merged.extend(map);
        }
    }
    Value::Object(merged)
}

fn example_inner(schema: &Value, root: &Value, visited: &mut HashSet<String>) -> Option<Value> {
    if let Some(value) = stated_example(schema) {
        return Some(value.clone());
    }
    if let Some(parts) = schema.get("allOf").and_then(Value::as_array) {
        return Some(all_of_example(schema, parts, root, visited));
    }
    if let Some(first) = COMBINATORS
        .iter()
        .find_map(|key| schema.get(*key)?.as_array()?.first())
    {
        return example(first, root, visited);
    }

    Some(match schema_type(schema)? {
        "object" => Value::Object(object_example(schema, root, visited)),
        "array" => Value::Array(
            schema
                .get("items")
                .map(|items| vec![property_example(items, root, visited)])
                .unwrap_or_default(),
        ),
        "string" => string_example(schema.get("format").and_then(Value::as_str)),
        "integer" => Value::from(0),
        "number" => Value::from(0.0),
        "boolean" => Value::Bool(true),
        _ => return None,
    })
}

/// Example value for a schema, `None` when it names no usable type.
///
/// `visited` holds the $refs on the current recursion path, so a self
/// referential schema (`Node { children: Node[] }`) ends in `{}` instead of
/// overflowing the stack. Every $ref, allOf parts included, passes through here.
fn example(schema: &Value, root: &Value, visited: &mut HashSet<String>) -> Option<Value> {
    let Some(reference) = schema.get("$ref").and_then(Value::as_str) else {
        return example_inner(schema, root, visited);
    };
    if !visited.insert(reference.to_string()) {
        return Some(Value::Object(Map::new()));
    }
    let value = example_inner(deref(schema, root), root, visited);
    visited.remove(reference);
    value
}

/// Example value for a schema, starting a fresh cycle guard.
pub(super) fn schema_example(schema: &Value, root: &Value) -> Option<Value> {
    example(schema, root, &mut HashSet::new())
}

/// Example value for a media type entry: its own example first, then its schema's.
pub(super) fn content_example(content: &Value, root: &Value) -> Option<Value> {
    stated_example(content)
        .cloned()
        .or_else(|| schema_example(content.get("schema")?, root))
}

/// Body text for a media type entry. A string example is sent verbatim.
pub(super) fn get_schema_example(content: &Value, root: &Value) -> Option<String> {
    match content_example(content, root)? {
        Value::String(s) => Some(s),
        other => serde_json::to_string_pretty(&other).ok(),
    }
}

/// A parameter's literal example, from the parameter or its schema. `None`
/// means the importer has to fall back to a placeholder.
pub(super) fn param_example(param: &Value, root: &Value) -> Option<String> {
    let schema = param.get("schema").map(|s| deref(s, root));
    stated_example(param)
        .or_else(|| stated_example(schema?))
        .map(value_text)
}

fn collect_properties(
    schema: &Value,
    root: &Value,
    visited: &mut HashSet<String>,
    out: &mut Map<String, Value>,
) {
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str)
        && !visited.insert(reference.to_string())
    {
        return;
    }
    let schema = deref(schema, root);
    if let Some(props) = schema.get("properties").and_then(Value::as_object) {
        out.extend(props.clone());
    }
    for part in schema
        .get("allOf")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        collect_properties(part, root, visited, out);
    }
}

/// Property schemas of an object schema, following $ref and allOf.
pub(super) fn properties(schema: &Value, root: &Value) -> Map<String, Value> {
    let mut out = Map::new();
    collect_properties(schema, root, &mut HashSet::new(), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// A self-referential schema (`Node { children: Node[] }`) previously
    /// caused unbounded recursion through generate_schema_example ->
    /// generate_property_example -> generate_schema_example... and would
    /// stack-overflow-crash the process. Cycle detection via `visited` must
    /// stop the recursion and return a placeholder instead.
    #[test]
    fn test_self_referential_schema_does_not_stack_overflow() {
        let root = json!({
            "components": {
                "schemas": {
                    "Node": {
                        "type": "object",
                        "properties": {
                            "name": { "type": "string" },
                            "children": {
                                "type": "array",
                                "items": { "$ref": "#/components/schemas/Node" }
                            }
                        }
                    }
                }
            }
        });

        let content = json!({
            "schema": { "$ref": "#/components/schemas/Node" }
        });

        // Must return without crashing / infinitely recursing.
        let example = get_schema_example(&content, &root);
        assert!(example.is_some());
        let parsed: Value = serde_json::from_str(&example.unwrap()).unwrap();
        assert!(parsed.is_object());
        assert_eq!(parsed.get("name").and_then(|v| v.as_str()), Some("string"));
        // The cyclic "children" array should contain a terminated
        // placeholder rather than infinitely nested Nodes.
        assert!(parsed.get("children").is_some());
    }

    /// Two schemas that reference each other (A -> B -> A) should also
    /// terminate instead of recursing forever.
    #[test]
    fn test_mutually_referential_schemas_does_not_stack_overflow() {
        let root = json!({
            "components": {
                "schemas": {
                    "A": {
                        "type": "object",
                        "properties": {
                            "b": { "$ref": "#/components/schemas/B" }
                        }
                    },
                    "B": {
                        "type": "object",
                        "properties": {
                            "a": { "$ref": "#/components/schemas/A" }
                        }
                    }
                }
            }
        });

        let content = json!({
            "schema": { "$ref": "#/components/schemas/A" }
        });

        let example = get_schema_example(&content, &root);
        assert!(example.is_some());
        let parsed: Value = serde_json::from_str(&example.unwrap()).unwrap();
        assert!(parsed.is_object());
    }
}
