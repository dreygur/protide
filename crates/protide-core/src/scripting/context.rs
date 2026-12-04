//! Script execution context with request/response data

use std::collections::HashMap;

/// Request data accessible in scripts
#[derive(Debug, Clone, Default)]
pub struct RequestData {
    /// HTTP method as sent.
    pub method: String,
    /// Full URL.
    pub url: String,
    /// Headers by name; a later duplicate replaces an earlier one.
    pub headers: HashMap<String, String>,
    /// Text body, if the request has one.
    pub body: Option<String>,
}

/// Response data accessible in scripts
#[derive(Debug, Clone)]
pub struct ResponseData {
    /// HTTP status code.
    pub status: u16,
    /// Reason phrase for `status`.
    pub status_text: String,
    /// Headers by lowercase name, so scripts can look them up in any case.
    pub headers: HashMap<String, String>,
    /// Body as text.
    pub body: String,
    /// Round trip time in milliseconds.
    pub time_ms: u64,
    /// Body size in bytes.
    pub size: usize,
}

/// Mutable context passed to scripts
#[derive(Debug, Clone, Default)]
pub struct ScriptContext {
    /// Request data, which the pre request script may change
    pub request: RequestData,
    /// Response data, for the post response script and tests
    pub response: Option<ResponseData>,
    /// Environment variables, updated by each script run on this context
    pub env: HashMap<String, String>,
}

impl ScriptContext {
    /// An empty context: no request data, no response, no variables.
    pub fn new() -> Self {
        Self::default()
    }

    /// The context with `request` as the script's `request` object.
    pub fn with_request(mut self, request: RequestData) -> Self {
        self.request = request;
        self
    }

    /// The context with `env` as the variables scripts read.
    pub fn with_env(mut self, env: HashMap<String, String>) -> Self {
        self.env = env;
        self
    }

    /// Make `response` the script's `response` object.
    pub fn set_response(&mut self, response: ResponseData) {
        self.response = Some(response);
    }
}

impl RequestData {
    /// A request with no headers and no body.
    pub fn new(method: &str, url: &str) -> Self {
        Self {
            method: method.to_string(),
            url: url.to_string(),
            headers: HashMap::new(),
            body: None,
        }
    }

    /// Add `headers`; a later duplicate name replaces an earlier one.
    pub fn with_headers(mut self, headers: Vec<(String, String)>) -> Self {
        for (k, v) in headers {
            self.headers.insert(k, v);
        }
        self
    }

    /// Set the text body.
    pub fn with_body(mut self, body: String) -> Self {
        self.body = Some(body);
        self
    }
}

impl ResponseData {
    /// A response with no headers, zero time and zero size.
    pub fn new(status: u16, status_text: &str, body: String) -> Self {
        Self {
            status,
            status_text: status_text.to_string(),
            headers: HashMap::new(),
            body,
            time_ms: 0,
            size: 0,
        }
    }

    /// Add `headers`, names lowercased so lookups ignore case.
    pub fn with_headers(mut self, headers: Vec<(String, String)>) -> Self {
        for (k, v) in headers {
            self.headers.insert(k.to_lowercase(), v);
        }
        self
    }

    /// Set the round trip time in milliseconds.
    pub fn with_time(mut self, time_ms: u64) -> Self {
        self.time_ms = time_ms;
        self
    }

    /// Set the body size in bytes.
    pub fn with_size(mut self, size: usize) -> Self {
        self.size = size;
        self
    }
}
