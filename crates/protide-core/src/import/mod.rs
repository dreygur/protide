//! Reads requests from other tools' formats so a user can bring an existing
//! collection into Protide. Supports importing from:
//! - cURL commands
//! - Postman Collection v2.1
//! - OpenAPI/Swagger specifications
//! - Bruno .bru files

mod bruno;
mod curl;
mod openapi;
mod postman;

pub use bruno::parse_bruno;
pub use curl::parse_curl;
pub use openapi::parse_openapi;
pub use postman::parse_postman;

use crate::models::Environment;
use http_parser::Request;

/// Why an import produced no requests at all. A problem with one item of a
/// collection is a warning on `ImportResult` instead.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error("Could not detect import format. Supported: cURL, Postman, OpenAPI, Bruno .bru")]
    UnknownFormat,
    #[error("Failed to parse Postman collection: {0}")]
    PostmanJson(#[source] serde_json::Error),
    #[error("Failed to parse OpenAPI JSON: {0}")]
    OpenApiJson(#[source] serde_json::Error),
    #[error("Failed to parse OpenAPI YAML: {0}")]
    OpenApiYaml(#[source] serde_yaml::Error),
    #[error("Failed to interpret OpenAPI spec: not an object")]
    OpenApiNotObject,
    /// The source named, such as "cURL command" or "Bruno file", has no URL.
    #[error("No URL found in {0}")]
    NoUrl(&'static str),
    #[error("Unknown HTTP method: {0}")]
    UnknownMethod(String),
    /// A quote in a cURL command never closes; the field names its kind.
    #[error("Unterminated {0} quote")]
    UnterminatedQuote(&'static str),
}

/// A JSON value as request text: strings verbatim, anything else as JSON.
/// Private to `import`, so every importer below shares it.
fn value_text(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// Method blocks one of which a .bru file holds next to its `meta {` block.
const BRUNO_METHOD_BLOCKS: [&str; 5] = ["get {", "post {", "put {", "delete {", "patch {"];

/// Supported import formats
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFormat {
    /// One or more `curl` command lines.
    Curl,
    /// A Postman Collection v2.1 JSON document.
    Postman,
    /// An OpenAPI 3 or Swagger 2 document, JSON or YAML.
    OpenApi,
    /// A single Bruno .bru file.
    Bruno,
}

impl ImportFormat {
    /// The format of a JSON document, from its top level keys.
    fn of_json(json: &serde_json::Value) -> Option<Self> {
        if json.get("info").and_then(|i| i.get("schema")).is_some() {
            return Some(Self::Postman);
        }
        if json.get("openapi").is_some() || json.get("swagger").is_some() {
            return Some(Self::OpenApi);
        }
        None
    }

    /// Detect format from content
    pub fn detect(content: &str) -> Option<Self> {
        let trimmed = content.trim();

        if curl::starts_curl(trimmed) {
            return Some(Self::Curl);
        }

        // JSON first: a Postman or OpenAPI document can hold Bruno looking
        // text (`meta {`, `post {`) inside a body or script.
        let json_format = serde_json::from_str::<serde_json::Value>(trimmed)
            .ok()
            .and_then(|json| Self::of_json(&json));
        if json_format.is_some() {
            return json_format;
        }

        if trimmed.contains("meta {") && BRUNO_METHOD_BLOCKS.iter().any(|b| trimmed.contains(b)) {
            return Some(Self::Bruno);
        }

        // OpenAPI written as YAML
        if trimmed.contains("openapi:") || trimmed.contains("swagger:") {
            return Some(Self::OpenApi);
        }

        None
    }
}

/// Import result containing parsed requests
#[derive(Debug, Default)]
pub struct ImportResult {
    /// Collection name (if available)
    pub name: Option<String>,
    /// Parsed requests
    pub requests: Vec<Request>,
    /// Optional subfolder for each request (same length as requests)
    pub request_folders: Vec<Option<String>>,
    /// Any warnings during import
    pub warnings: Vec<String>,
    /// Environments the source defines, such as one per OpenAPI server
    pub environments: Vec<Environment>,
}

impl ImportResult {
    /// An empty result.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a request at the collection root, keeping `request_folders` in step.
    pub fn add_request(&mut self, request: Request) {
        self.requests.push(request);
        self.request_folders.push(None);
    }

    /// Add a request under `folder`, a `/` separated path, or the root.
    pub fn add_request_in_folder(&mut self, request: Request, folder: Option<String>) {
        self.requests.push(request);
        self.request_folders.push(folder);
    }

    /// Record something the import left out or changed, to show the user.
    pub fn add_warning(&mut self, warning: impl Into<String>) {
        self.warnings.push(warning.into());
    }
}

/// Import from whichever supported format `content` is detected as.
pub fn import(content: &str) -> Result<ImportResult, ImportError> {
    let format = ImportFormat::detect(content).ok_or(ImportError::UnknownFormat)?;

    match format {
        ImportFormat::Curl => parse_curl(content),
        ImportFormat::Postman => parse_postman(content),
        ImportFormat::OpenApi => parse_openapi(content),
        ImportFormat::Bruno => parse_bruno(content),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FIXED: the Bruno substring check ran before the JSON parse, so a
    /// Postman collection quoting Bruno text was imported as Bruno.
    #[test]
    fn a_postman_collection_quoting_bruno_text_is_postman() {
        let json = r#"{"info": {"schema": "v2.1"}, "item": [{"name": "meta {", "request":
            {"method": "POST", "url": "https://x.test", "body": {"mode": "raw", "raw": "post {"}}}]}"#;
        assert_eq!(ImportFormat::detect(json), Some(ImportFormat::Postman));
    }
}
