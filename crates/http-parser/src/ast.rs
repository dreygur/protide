//! AST types for parsed .http files

use serde::{Deserialize, Serialize};

/// Protocol type for the request
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    #[default]
    Http,
    GraphQL,
    WebSocket,
    Grpc,
    SocketIO,
    Trpc,
}

/// HTTP method
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    #[default]
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Head,
    Options,
    Connect,
    Trace,
    // Not HTTP methods: they pick the WebSocket and gRPC protocols.
    #[serde(rename = "WEBSOCKET")]
    WebSocket,
    #[serde(rename = "GRPC")]
    Grpc,
}

/// Short spelling read as `WEBSOCKET`.
const WS_ALIAS: &str = "WS";

impl HttpMethod {
    /// Every method, the one list the lexer, the parser and the editor
    /// tooling read.
    pub const ALL: [HttpMethod; 11] = [
        Self::Get,
        Self::Post,
        Self::Put,
        Self::Patch,
        Self::Delete,
        Self::Head,
        Self::Options,
        Self::Connect,
        Self::Trace,
        Self::WebSocket,
        Self::Grpc,
    ];

    /// The method spelled `s`, in any ASCII case; `WS` reads as `WEBSOCKET`.
    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Option<Self> {
        if s.eq_ignore_ascii_case(WS_ALIAS) {
            return Some(Self::WebSocket);
        }
        Self::ALL
            .into_iter()
            .find(|m| m.as_str().eq_ignore_ascii_case(s))
    }

    /// The keyword as written in a .http file, which `from_str` reads back.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
            Self::Head => "HEAD",
            Self::Options => "OPTIONS",
            Self::Connect => "CONNECT",
            Self::Trace => "TRACE",
            Self::WebSocket => "WEBSOCKET",
            Self::Grpc => "GRPC",
        }
    }
}

/// A name and value, such as a header or a file variable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyValue {
    pub key: String,
    pub value: String,
    /// A disabled pair is kept in the file, commented out, but never sent.
    pub enabled: bool,
}

impl KeyValue {
    /// An enabled pair.
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            enabled: true,
        }
    }
}

/// Request metadata from annotations
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RequestMeta {
    /// Request name (@name)
    pub name: Option<String>,
    /// Description (@description)
    pub description: Option<String>,
    /// Protocol override (@protocol)
    pub protocol: Option<Protocol>,
    /// Proto file path for gRPC (@proto)
    pub proto_path: Option<String>,
    /// Dependencies on other requests (@depends)
    pub depends: Vec<String>,
    /// Variables to set from response (@set)
    pub variable_extractions: Vec<VariableExtraction>,
    /// Socket.IO settings (@namespace, @event, @room and the rest)
    #[serde(default)]
    pub sio: crate::sio::SioMeta,
}

/// Variable extraction from response
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VariableExtraction {
    /// Variable name to set
    pub name: String,
    /// JSONPath or XPath expression
    pub expression: String,
}

/// Scripts attached to a request
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Scripts {
    /// JavaScript run before the request is sent
    pub pre_script: Option<String>,
    /// JavaScript run after the response arrives
    pub post_script: Option<String>,
    /// Test assertions (JavaScript)
    pub tests: Option<String>,
}

/// A parsed HTTP request
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Request {
    /// Request metadata from annotations
    pub meta: RequestMeta,
    /// HTTP method
    pub method: HttpMethod,
    /// Request URL (may contain variables like {{base_url}})
    pub url: String,
    /// HTTP headers
    pub headers: Vec<KeyValue>,
    /// Request body (if any)
    pub body: Option<String>,
    /// Scripts (pre, post, tests)
    pub scripts: Scripts,
    /// Line of the request line, counted from 1; 0 for a request built in code
    pub line: usize,
}

impl Request {
    /// A request with no headers, body, scripts or annotations.
    pub fn new(method: HttpMethod, url: String) -> Self {
        Self {
            meta: RequestMeta::default(),
            method,
            url,
            headers: Vec::new(),
            body: None,
            scripts: Scripts::default(),
            line: 0,
        }
    }

    /// Get the effective protocol (from meta or inferred from method)
    pub fn protocol(&self) -> Protocol {
        if let Some(p) = self.meta.protocol {
            return p;
        }
        match self.method {
            HttpMethod::WebSocket => Protocol::WebSocket,
            HttpMethod::Grpc => Protocol::Grpc,
            _ => Protocol::Http,
        }
    }

    /// Check if request has a body
    pub fn has_body(&self) -> bool {
        self.body.as_ref().is_some_and(|b| !b.trim().is_empty())
    }

    /// Value of the first enabled header named `name`, in any case
    pub fn get_header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|h| h.key.eq_ignore_ascii_case(name) && h.enabled)
            .map(|h| h.value.as_str())
    }

    /// Method and URL, as an unnamed request is shown.
    pub fn summary(&self) -> String {
        format!("{} {}", self.method.as_str(), self.url)
    }

    /// Display name: `@name`, else method and URL.
    pub fn label(&self) -> String {
        self.meta.name.clone().unwrap_or_else(|| self.summary())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn method_round_trips_through_as_str() {
        for m in &HttpMethod::ALL {
            assert_eq!(
                HttpMethod::from_str(m.as_str()),
                Some(*m),
                "{} must parse back to itself",
                m.as_str()
            );
        }
    }

    #[test]
    fn method_parsing_is_case_insensitive() {
        assert_eq!(HttpMethod::from_str("get"), Some(HttpMethod::Get));
        assert_eq!(HttpMethod::from_str("GeT"), Some(HttpMethod::Get));
        assert_eq!(HttpMethod::from_str("dElEtE"), Some(HttpMethod::Delete));
        assert_eq!(HttpMethod::from_str("ws"), Some(HttpMethod::WebSocket));
        assert_eq!(HttpMethod::from_str("Ws"), Some(HttpMethod::WebSocket));
        assert_eq!(HttpMethod::from_str("grpc"), Some(HttpMethod::Grpc));
    }

    #[test]
    fn method_parsing_rejects_junk_without_panicking() {
        // Empty, padded, near misses, non ASCII and multibyte input; none
        // may panic or match.
        for junk in [
            "",
            " ",
            "\t",
            " GET",
            "GET ",
            "G",
            "GETS",
            "GE T",
            "получить",
            "🚀",
            "İ",
            "ß",
            "GET\u{0}",
            "\u{feff}GET",
        ] {
            assert_eq!(
                HttpMethod::from_str(junk),
                None,
                "{junk:?} must not parse as a method"
            );
        }
    }

    #[test]
    fn protocol_is_inferred_from_method_unless_overridden() {
        let infer = |m| Request::new(m, String::new()).protocol();
        assert_eq!(infer(HttpMethod::Get), Protocol::Http);
        assert_eq!(infer(HttpMethod::Delete), Protocol::Http);
        assert_eq!(infer(HttpMethod::WebSocket), Protocol::WebSocket);
        assert_eq!(infer(HttpMethod::Grpc), Protocol::Grpc);

        // An explicit @protocol always wins, even when it contradicts the method.
        let mut r = Request::new(HttpMethod::Grpc, String::new());
        r.meta.protocol = Some(Protocol::Trpc);
        assert_eq!(r.protocol(), Protocol::Trpc);
    }

    #[test]
    fn has_body_ignores_whitespace_only_bodies() {
        let with = |b: Option<&str>| {
            let mut r = Request::new(HttpMethod::Post, String::new());
            r.body = b.map(str::to_string);
            r.has_body()
        };
        assert!(!with(None));
        assert!(!with(Some("")));
        assert!(!with(Some("   \n\t\r\n  ")));
        assert!(with(Some("{}")));
        assert!(with(Some("  🚀  ")));
    }

    #[test]
    fn get_header_matches_case_insensitively_and_skips_disabled() {
        let mut r = Request::new(HttpMethod::Get, String::new());
        r.headers = vec![
            KeyValue::new("Content-Type", "application/json"),
            KeyValue {
                key: "X-Off".to_string(),
                value: "hidden".to_string(),
                enabled: false,
            },
        ];

        assert_eq!(r.get_header("content-TYPE"), Some("application/json"));
        assert_eq!(r.get_header("Content-Type"), Some("application/json"));
        assert_eq!(
            r.get_header("X-Off"),
            None,
            "disabled headers are invisible"
        );
        assert_eq!(r.get_header("X-Missing"), None);
        assert_eq!(r.get_header(""), None);
    }

    #[test]
    fn get_header_returns_the_first_enabled_duplicate() {
        let mut r = Request::new(HttpMethod::Get, String::new());
        r.headers = vec![
            KeyValue::new("Accept", "first"),
            KeyValue::new("accept", "second"),
        ];
        assert_eq!(r.get_header("Accept"), Some("first"));
    }
}
