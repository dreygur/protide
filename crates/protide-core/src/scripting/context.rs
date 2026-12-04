//! Script execution context with request/response data

use std::collections::HashMap;

/// Request data accessible in scripts
#[derive(Debug, Clone, Default)]
pub struct RequestData {
    pub method: String,
    pub url: String,
    pub headers: HashMap<String, String>,
    pub body: Option<String>,
}

/// Response data accessible in scripts
#[derive(Debug, Clone)]
pub struct ResponseData {
    pub status: u16,
    pub status_text: String,
    pub headers: HashMap<String, String>,
    pub body: String,
    pub time_ms: u64,
    pub size: usize,
}

/// Mutable context passed to scripts
#[derive(Debug, Clone, Default)]
pub struct ScriptContext {
    /// Request data (mutable in pre-script)
    pub request: RequestData,
    /// Response data (available in post-script/tests)
    pub response: Option<ResponseData>,
    /// Environment variables, updated by each script run on this context
    pub env: HashMap<String, String>,
}

impl ScriptContext {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_request(mut self, request: RequestData) -> Self {
        self.request = request;
        self
    }

    pub fn with_env(mut self, env: HashMap<String, String>) -> Self {
        self.env = env;
        self
    }

    pub fn set_response(&mut self, response: ResponseData) {
        self.response = Some(response);
    }
}

impl RequestData {
    pub fn new(method: &str, url: &str) -> Self {
        Self {
            method: method.to_string(),
            url: url.to_string(),
            headers: HashMap::new(),
            body: None,
        }
    }

    pub fn with_headers(mut self, headers: Vec<(String, String)>) -> Self {
        for (k, v) in headers {
            self.headers.insert(k, v);
        }
        self
    }

    pub fn with_body(mut self, body: String) -> Self {
        self.body = Some(body);
        self
    }
}

impl ResponseData {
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

    pub fn with_headers(mut self, headers: Vec<(String, String)>) -> Self {
        for (k, v) in headers {
            self.headers.insert(k.to_lowercase(), v);
        }
        self
    }

    pub fn with_time(mut self, time_ms: u64) -> Self {
        self.time_ms = time_ms;
        self
    }

    pub fn with_size(mut self, size: usize) -> Self {
        self.size = size;
        self
    }
}
