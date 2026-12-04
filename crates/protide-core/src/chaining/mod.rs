//! Request chaining and variable extraction
//!
//! Supports extracting values from responses using JSONPath expressions
//! and setting them as environment variables for subsequent requests.

use http_parser::VariableExtraction;
use jsonpath_rust::{JsonPath, JsonPathValue};
use serde_json::Value;

/// Why a value could not be extracted. Clone, as each failed extraction of
/// one body carries the same parse error.
#[derive(Debug, Clone, thiserror::Error)]
pub enum ChainError {
    /// The response body is not JSON.
    #[error("Response is not valid JSON: {0}")]
    NotJson(String),
    /// The expression is not JSONPath.
    #[error("Invalid JSONPath '{expr}': {detail}")]
    InvalidPath { expr: String, detail: String },
    /// The expression matched nothing in the body.
    #[error("No match found for JSONPath '{expr}'")]
    NoMatch { expr: String },
}

/// Result of extracting a variable from a response
#[derive(Debug, Clone)]
pub struct ExtractionResult {
    /// Variable name
    pub name: String,
    /// Extracted value (as string)
    pub value: String,
    /// Whether extraction was successful
    pub success: bool,
    /// Why the extraction failed, when it did
    pub error: Option<ChainError>,
}

/// `body` parsed as JSON.
fn parse_body(body: &str) -> Result<Value, ChainError> {
    serde_json::from_str(body).map_err(|e| ChainError::NotJson(e.to_string()))
}

/// Convert a JSON value to a string for use as a variable
fn value_to_string(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Null => String::new(),
        // For objects and arrays, serialize as JSON
        _ => value.to_string(),
    }
}

/// The first match of `expr` in `json`, as a variable value.
fn extract_single(json: &Value, expr: &str) -> Result<String, ChainError> {
    let path = JsonPath::try_from(expr).map_err(|e| ChainError::InvalidPath {
        expr: expr.to_string(),
        detail: e.to_string(),
    })?;

    // `find_slice` never returns an empty Vec: when nothing matches
    // (out of bounds index, field access on a scalar, etc.) it returns
    // `vec![JsonPathValue::NoValue]` as a placeholder. That's distinct from a
    // real match whose value happens to be JSON `null`, so the variant is
    // checked rather than treating "found anything at all" as success.
    match path.find_slice(json).into_iter().next() {
        Some(JsonPathValue::NoValue) | None => Err(ChainError::NoMatch {
            expr: expr.to_string(),
        }),
        Some(found) => Ok(value_to_string(&found.to_data())),
    }
}

/// Extract variables from a JSON response body
pub fn extract_variables(body: &str, extractions: &[VariableExtraction]) -> Vec<ExtractionResult> {
    let json = parse_body(body);
    extractions
        .iter()
        .map(|extraction| {
            let value = json
                .as_ref()
                .map_err(ChainError::clone)
                .and_then(|json| extract_single(json, &extraction.expression));
            match value {
                Ok(value) => ExtractionResult {
                    name: extraction.name.clone(),
                    value,
                    success: true,
                    error: None,
                },
                Err(error) => ExtractionResult {
                    name: extraction.name.clone(),
                    value: String::new(),
                    success: false,
                    error: Some(error),
                },
            }
        })
        .collect()
}

/// Extract a value using a JSONPath expression (convenience function)
pub fn extract_jsonpath(body: &str, jsonpath: &str) -> Result<String, ChainError> {
    extract_single(&parse_body(body)?, jsonpath)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_array_element() {
        let json = r#"{"items": [{"id": 1}, {"id": 2}]}"#;
        let result = extract_jsonpath(json, "$.items[0].id").unwrap();
        assert_eq!(result, "1");
    }

    /// REGRESSION: a path matching nothing returned `Ok("")`, so the
    /// response panel showed an empty success.
    #[test]
    fn extract_jsonpath_reports_no_match() {
        let result = extract_jsonpath(r#"{"id": 1}"#, "$.missing");
        assert!(result.is_err(), "{result:?}");
    }

    #[test]
    fn test_extract_invalid_json() {
        let result = extract_jsonpath("not json", "$.id");
        assert!(result.is_err());
    }

    #[test]
    fn test_extract_variables() {
        let json = r#"{"token": "abc123", "user": {"id": 42}}"#;
        let extractions = vec![
            VariableExtraction {
                name: "auth_token".to_string(),
                expression: "$.token".to_string(),
            },
            VariableExtraction {
                name: "user_id".to_string(),
                expression: "$.user.id".to_string(),
            },
        ];

        let results = extract_variables(json, &extractions);

        assert_eq!(results.len(), 2);
        assert!(results[0].success);
        assert_eq!(results[0].name, "auth_token");
        assert_eq!(results[0].value, "abc123");
        assert!(results[1].success);
        assert_eq!(results[1].name, "user_id");
        assert_eq!(results[1].value, "42");
    }

    /// `jsonpath-rust`'s `find_slice` returns `vec![JsonPathValue::NoValue]`
    /// (not an empty result set) for an array index out of bounds. That's a
    /// placeholder for "nothing matched", distinct from a real match whose
    /// value happens to be JSON `null`. `extract_single` must report this as
    /// a failed extraction rather than a successful empty string, so a
    /// chained `@set` that points at the wrong array index (for example one
    /// past the end of a short page of results) surfaces an actionable error
    /// instead of silently "succeeding" with "".
    #[test]
    fn test_out_of_bounds_array_index_reports_false_success() {
        let json = r#"{"items": [1, 2, 3]}"#;
        let extractions = vec![VariableExtraction {
            name: "x".to_string(),
            expression: "$.items[10]".to_string(),
        }];
        let result = &extract_variables(json, &extractions)[0];
        assert!(!result.success);
        assert_eq!(result.value, "");
        assert!(result.error.is_some());
    }

    /// Same `NoValue` placeholder is returned when the JSONPath expects an
    /// object field but the response root (or matched node) is a scalar,
    /// e.g. the endpoint returns a bare JSON string/number instead of the
    /// expected object shape. This must also be reported as a failure.
    #[test]
    fn test_field_path_on_scalar_root_reports_false_success() {
        let json = r#""hello""#;
        let extractions = vec![VariableExtraction {
            name: "x".to_string(),
            expression: "$.foo".to_string(),
        }];
        let result = &extract_variables(json, &extractions)[0];
        assert!(!result.success);
        assert_eq!(result.value, "");
        assert!(result.error.is_some());
    }

    /// A field that is genuinely `null` in the response must still be
    /// distinguished from a failed extraction: it's a real match, so it
    /// should report success with an empty string value.
    #[test]
    fn test_field_with_real_null_value_reports_success() {
        let json = r#"{"x": null}"#;
        let extractions = vec![VariableExtraction {
            name: "x".to_string(),
            expression: "$.x".to_string(),
        }];
        let result = &extract_variables(json, &extractions)[0];
        assert!(result.success);
        assert_eq!(result.value, "");
        assert!(result.error.is_none());
    }
}
