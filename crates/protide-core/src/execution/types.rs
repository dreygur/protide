//! What `execute` takes and returns.

use std::collections::HashMap;
use std::time::Duration;

use http_parser::VariableExtraction;

use crate::scripting::results::TestResult;

/// Body of an HTTP request
#[derive(Debug, Clone)]
pub enum ExecutionBody {
    /// No body.
    None,
    /// Text sent as is; scripts can read and replace it.
    Text(String),
    /// A multipart form, files read at send time.
    Multipart(Vec<FormPart>),
    /// Raw bytes, such as a file chosen as the body.
    Binary(Vec<u8>),
}

impl ExecutionBody {
    /// The body as text, for scripts; `None` unless it is `Text`.
    pub fn as_text(&self) -> Option<String> {
        match self {
            ExecutionBody::Text(s) => Some(s.clone()),
            _ => None,
        }
    }
}

/// One field of a multipart form.
#[derive(Debug, Clone)]
pub struct FormPart {
    /// The field name.
    pub name: String,
    /// What the field carries.
    pub value: FormPartValue,
}

/// The content of a multipart field.
#[derive(Debug, Clone)]
pub enum FormPartValue {
    /// A plain text value.
    Text(String),
    /// A file attached by path, read when the request is sent.
    File(std::path::PathBuf),
}

/// Protocol mode for the request
#[derive(Debug, Clone)]
pub enum ExecutionMode {
    /// A plain HTTP request.
    Http,
    /// A GraphQL operation, sent as a JSON POST body.
    GraphQL {
        query: String,
        /// Variables as JSON text; blank sends none.
        variables: String,
        operation_name: Option<String>,
    },
}

/// Everything needed to execute a request, every value already
/// substituted from the environment by the caller.
pub struct ExecutionRequest {
    /// HTTP method, any case.
    pub method: String,
    /// Full URL, query included.
    pub url: String,
    /// Headers in send order.
    pub headers: Vec<(String, String)>,
    /// The body; ignored for GraphQL, which builds its own.
    pub body: ExecutionBody,
    /// Plain HTTP or GraphQL.
    pub mode: ExecutionMode,
    /// Script run before sending; it may change the request.
    pub pre_script: String,
    /// Script run on the response.
    pub post_script: String,
    /// Test script run on the response, after the post script.
    pub tests: String,
    /// Active environment variables for script context
    pub env_vars: HashMap<String, String>,
    /// `@set` lines: variables to take from the response with JSONPath.
    pub variable_extractions: Vec<VariableExtraction>,
    /// Cap on the whole request, in seconds.
    pub timeout_secs: u64,
    /// Whether TLS certificates are checked.
    pub verify_ssl: bool,
    /// Send Chrome's browser headers (User-Agent, Accept, sec-ch-ua and the
    /// rest), with explicit user headers winning. Headers only: the TLS and
    /// HTTP/2 fingerprint stay reqwest's own.
    pub impersonate_browser: bool,
}

/// Serialize `d` as whole milliseconds, the unit API consumers expect.
fn ser_duration_millis<S: serde::Serializer>(d: &Duration, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_u64(d.as_millis() as u64)
}

/// Full result of executing a request
#[derive(Debug, Clone, serde::Serialize)]
pub struct ExecutionResult {
    /// HTTP status code.
    pub status: u16,
    /// Reason phrase for `status`.
    pub status_text: String,
    /// Response headers in wire order.
    pub headers: Vec<(String, String)>,
    /// Response body as text.
    pub body: String,
    /// Time from send to the whole body; serialized as milliseconds.
    #[serde(serialize_with = "ser_duration_millis")]
    pub time: Duration,
    /// Body size in bytes.
    pub size: usize,
    /// Outcome of each `expect` in the test script.
    pub test_results: Vec<TestResult>,
    /// Lines the scripts logged, and script errors.
    pub console_output: Vec<String>,
    /// Variables the scripts set, each at its final value.
    pub env_changes: Vec<(String, String)>,
    /// Variables the scripts removed. Disjoint from `env_changes`: each key
    /// lands in whichever list its last script operation chose.
    pub env_removals: Vec<String>,
    /// Variables the `@set` lines took from the response.
    pub extracted_vars: Vec<(String, String)>,
    /// Error messages for `@set` extractions that failed (for example a
    /// JSONPath that matched nothing). Kept separate from `extracted_vars`
    /// so callers can surface failures instead of them vanishing silently.
    pub extraction_errors: Vec<String>,
}
