//! Mock route definitions and matching

use std::collections::HashMap;

/// HTTP methods for mock routes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
    Options,
    Any,
}

impl HttpMethod {
    /// Check if method matches
    pub fn matches(&self, method: &str) -> bool {
        match self {
            HttpMethod::Any => true,
            HttpMethod::Get => method.eq_ignore_ascii_case("GET"),
            HttpMethod::Post => method.eq_ignore_ascii_case("POST"),
            HttpMethod::Put => method.eq_ignore_ascii_case("PUT"),
            HttpMethod::Patch => method.eq_ignore_ascii_case("PATCH"),
            HttpMethod::Delete => method.eq_ignore_ascii_case("DELETE"),
            HttpMethod::Head => method.eq_ignore_ascii_case("HEAD"),
            HttpMethod::Options => method.eq_ignore_ascii_case("OPTIONS"),
        }
    }

    /// The method named `name` (any case), or `Any` for one not listed.
    pub fn from_name(name: &str) -> Self {
        Self::all()
            .iter()
            .copied()
            .find(|m| *m != HttpMethod::Any && m.matches(name))
            .unwrap_or(HttpMethod::Any)
    }

    /// Get display name
    pub fn as_str(&self) -> &'static str {
        match self {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Patch => "PATCH",
            HttpMethod::Delete => "DELETE",
            HttpMethod::Head => "HEAD",
            HttpMethod::Options => "OPTIONS",
            HttpMethod::Any => "ANY",
        }
    }

    /// All methods for UI dropdown
    pub fn all() -> &'static [HttpMethod] {
        &[
            HttpMethod::Any,
            HttpMethod::Get,
            HttpMethod::Post,
            HttpMethod::Put,
            HttpMethod::Patch,
            HttpMethod::Delete,
            HttpMethod::Head,
            HttpMethod::Options,
        ]
    }
}

impl std::fmt::Display for HttpMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

/// Mock response configuration
#[derive(Debug, Clone)]
pub struct MockResponse {
    /// HTTP status code
    pub status: u16,
    /// Response headers
    pub headers: HashMap<String, String>,
    /// Response body, served byte for byte. Bytes rather than text so a
    /// recorded image or compressed body replays unchanged.
    pub body: Vec<u8>,
    /// Optional delay in milliseconds
    pub delay_ms: u64,
}

impl MockResponse {
    /// Create a new mock response with a text body
    pub fn new(status: u16, body: impl Into<String>) -> Self {
        Self::from_bytes(status, body.into().into_bytes())
    }

    /// Create a mock response with a body of raw bytes
    pub fn from_bytes(status: u16, body: Vec<u8>) -> Self {
        Self {
            status,
            headers: HashMap::new(),
            body,
            delay_ms: 0,
        }
    }

    /// Create a 200 OK response
    pub fn ok(body: impl Into<String>) -> Self {
        Self::new(200, body)
    }

    /// Add a header
    pub fn with_header(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.insert(key.into(), value.into());
        self
    }

    /// Set delay
    pub fn with_delay(mut self, delay_ms: u64) -> Self {
        self.delay_ms = delay_ms;
        self
    }
}

impl Default for MockResponse {
    fn default() -> Self {
        Self::ok("")
    }
}

/// A mock route definition
#[derive(Debug, Clone)]
pub struct MockRoute {
    /// Route name for display
    pub name: String,
    /// HTTP method to match
    pub method: HttpMethod,
    /// Path pattern (supports * wildcard)
    pub path: String,
    /// Response to return (used when proxy_target is None)
    pub response: MockResponse,
    /// Whether route is enabled
    pub enabled: bool,
    /// Optional proxy target URL. When set, the request is forwarded here
    /// instead of returning the static response: with
    /// `https://api.example.com`, a request to /users goes to
    /// `https://api.example.com/users`.
    pub proxy_target: Option<String>,
}

impl MockRoute {
    /// Create a new mock route
    pub fn new(method: HttpMethod, path: impl Into<String>, response: MockResponse) -> Self {
        let path = path.into();
        Self {
            name: format!("{} {}", method, path),
            method,
            path,
            response,
            enabled: true,
            proxy_target: None,
        }
    }

    /// Create a proxy route that forwards requests to `target_url`.
    pub fn proxy(
        method: HttpMethod,
        path: impl Into<String>,
        target_url: impl Into<String>,
    ) -> Self {
        let path = path.into();
        let target = target_url.into();
        Self {
            name: format!("{} {} to {}", method, path, target),
            method,
            path,
            response: MockResponse::default(),
            enabled: true,
            proxy_target: Some(target),
        }
    }

    /// Whether this route uses proxy forwarding
    pub fn is_proxy(&self) -> bool {
        self.proxy_target.is_some()
    }

    /// Check if this route matches the given method and path
    pub fn matches(&self, method: &str, path: &str) -> bool {
        if !self.enabled {
            return false;
        }

        if !self.method.matches(method) {
            return false;
        }

        self.path_matches(path)
    }

    /// Check if path matches the pattern
    fn path_matches(&self, path: &str) -> bool {
        let pattern = &self.path;

        // Exact match
        if pattern == path {
            return true;
        }

        if pattern.contains('*') {
            return wildcard_match(pattern, path);
        }

        // Path with or without trailing slash
        if pattern.ends_with('/') {
            pattern.trim_end_matches('/') == path
        } else {
            format!("{}/", pattern) == path
        }
    }
}

/// Whether `path` matches `pattern`, each `*` standing for any run of
/// characters. The pieces between stars must appear in order; the first
/// match of each is taken, which is enough since a star absorbs the rest.
fn wildcard_match(pattern: &str, path: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    let [first, middle @ .., last] = parts.as_slice() else {
        return pattern == path;
    };
    let Some(rest) = path.strip_prefix(first) else {
        return false;
    };
    let Some(mut remaining) = rest.strip_suffix(last) else {
        return false;
    };
    for part in middle.iter().filter(|p| !p.is_empty()) {
        match remaining.find(part) {
            Some(idx) => remaining = &remaining[idx + part.len()..],
            None => return false,
        }
    }
    true
}

impl Default for MockRoute {
    fn default() -> Self {
        Self {
            name: "New Route".to_string(),
            method: HttpMethod::Get,
            path: "/".to_string(),
            response: MockResponse::ok(""),
            enabled: true,
            proxy_target: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_method_matches() {
        assert!(HttpMethod::Get.matches("GET"));
        assert!(HttpMethod::Get.matches("get"));
        assert!(!HttpMethod::Get.matches("POST"));
        assert!(HttpMethod::Any.matches("GET"));
        assert!(HttpMethod::Any.matches("POST"));
    }

    #[test]
    fn test_path_exact_match() {
        let route = MockRoute::new(HttpMethod::Get, "/api/users", MockResponse::ok("[]"));
        assert!(route.matches("GET", "/api/users"));
        assert!(!route.matches("GET", "/api/posts"));
    }

    #[test]
    fn test_path_wildcard() {
        let route = MockRoute::new(HttpMethod::Get, "/api/*", MockResponse::ok(""));
        assert!(route.matches("GET", "/api/users"));
        assert!(route.matches("GET", "/api/posts"));
        assert!(!route.matches("GET", "/other"));
    }

    #[test]
    fn test_path_wildcard_middle() {
        let route = MockRoute::new(HttpMethod::Get, "/api/*/details", MockResponse::ok(""));
        assert!(route.matches("GET", "/api/users/details"));
        assert!(route.matches("GET", "/api/123/details"));
    }

    #[test]
    fn test_disabled_route() {
        let mut route = MockRoute::new(HttpMethod::Get, "/test", MockResponse::ok(""));
        route.enabled = false;
        assert!(!route.matches("GET", "/test"));
    }
}
