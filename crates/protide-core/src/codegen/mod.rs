//! Code generation module
//!
//! Generates client code from HTTP requests in various languages.

mod curl;
mod go;
mod javascript;
mod python;
mod rust;

use curl::generate_curl;
use go::generate_go;
use javascript::generate_javascript;
use python::generate_python;
use rust::generate_rust;

/// Supported code generation languages
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    Curl,
    Python,
    JavaScript,
    Go,
    Rust,
}

impl Language {
    /// The short label the code generation panel shows for this language.
    pub fn name(&self) -> &'static str {
        match self {
            Language::Curl => "cURL",
            Language::Python => "Python",
            Language::JavaScript => "JS",
            Language::Go => "Go",
            Language::Rust => "Rust",
        }
    }

    /// Every language, in the order the panel lists them.
    pub fn all() -> &'static [Language] {
        &[
            Language::Curl,
            Language::Python,
            Language::JavaScript,
            Language::Go,
            Language::Rust,
        ]
    }
}

/// Request data for code generation
#[derive(Debug, Clone)]
pub struct CodegenRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
    /// Content type implied by the body editor mode, used when no header sets one.
    pub content_type: Option<String>,
}

impl CodegenRequest {
    pub fn new(method: &str, url: &str) -> Self {
        Self {
            method: method.to_string(),
            url: url.to_string(),
            headers: Vec::new(),
            body: None,
            content_type: None,
        }
    }

    pub fn with_headers(mut self, headers: Vec<(String, String)>) -> Self {
        self.headers = headers;
        self
    }

    pub fn with_body(mut self, body: Option<String>) -> Self {
        self.body = body;
        self
    }

    pub fn with_content_type(mut self, content_type: &str) -> Self {
        self.content_type = Some(content_type.to_string());
        self
    }
}

/// Escape `s` for a one line string literal closed by `quote`. Go, Python,
/// Rust and JavaScript share these escapes.
fn escape_literal(s: &str, quote: char) -> String {
    s.replace('\\', "\\\\")
        .replace(quote, &format!("\\{quote}"))
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

/// Whether the request's Content-Type says JSON.
fn is_json(request: &CodegenRequest) -> bool {
    request
        .headers
        .iter()
        .any(|(k, v)| k.eq_ignore_ascii_case("content-type") && v.contains("application/json"))
}

/// The app sends a body for every method except GET and DELETE.
fn sends_body(method: &str) -> bool {
    !method.eq_ignore_ascii_case("GET") && !method.eq_ignore_ascii_case("DELETE")
}

/// The request exactly as the app would put it on the wire: no body where
/// none is sent, and the body type's Content-Type unless the user set one.
fn as_sent(request: &CodegenRequest) -> CodegenRequest {
    let body = request
        .body
        .clone()
        .filter(|b| !b.trim().is_empty() && sends_body(&request.method));
    let mut headers = request.headers.clone();
    if body.is_some()
        && let Some(content_type) = &request.content_type
    {
        crate::execution::add_default_header(&mut headers, "Content-Type", content_type);
    }
    CodegenRequest {
        headers,
        body,
        ..request.clone()
    }
}

/// Generate code for a request in the specified language
pub fn generate(request: &CodegenRequest, language: Language) -> String {
    let request = &as_sent(request);
    match language {
        Language::Curl => generate_curl(request),
        Language::Python => generate_python(request),
        Language::JavaScript => generate_javascript(request),
        Language::Go => generate_go(request),
        Language::Rust => generate_rust(request),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every generator must survive hostile/degenerate input without
    /// panicking: control characters, lone quotes, newlines, NUL, emoji and
    /// an empty method/url/header/body.
    #[test]
    fn test_all_generators_survive_adversarial_input() {
        let hostile = [
            "\"",
            "'",
            "\\",
            "\n\r\t",
            "\u{0}\u{7}\u{1b}[31m",
            "🙈🙉🙊",
            "",
            "{{unclosed",
        ];
        for payload in hostile {
            let request = CodegenRequest::new(payload, payload)
                .with_headers(vec![(payload.to_string(), payload.to_string())])
                .with_body(Some(payload.to_string()));
            for lang in Language::all() {
                let code = generate(&request, *lang);
                assert!(
                    !code.is_empty(),
                    "{} produced empty output for payload {:?}",
                    lang.name(),
                    payload
                );
            }
        }
    }

    /// Non-ASCII text must survive codegen intact rather than being mangled
    /// or dropped by the escaping routines.
    #[test]
    fn test_all_generators_preserve_unicode() {
        let request = CodegenRequest::new("POST", "https://例え.テスト/ユーザー?q=🙂")
            .with_headers(vec![("X-Ünïcödé".to_string(), "välüe-🎉".to_string())])
            .with_body(Some("{\"naïve\": \"café ☕\"}".to_string()));
        for lang in Language::all() {
            let code = generate(&request, *lang);
            assert!(
                code.contains("例え.テスト"),
                "{} dropped unicode host: {}",
                lang.name(),
                code
            );
            assert!(
                code.contains("välüe-🎉"),
                "{} dropped unicode header value: {}",
                lang.name(),
                code
            );
            assert!(
                code.contains("café ☕"),
                "{} dropped unicode body: {}",
                lang.name(),
                code
            );
        }
    }

    /// The app sends no body for GET or DELETE, so no generator may emit one.
    #[test]
    fn test_no_generator_emits_a_body_the_app_does_not_send() {
        for method in ["GET", "DELETE", "get"] {
            let request = CodegenRequest::new(method, "https://example.com")
                .with_body(Some("stale-body-marker".to_string()))
                .with_content_type("application/json");
            for lang in Language::all() {
                let code = generate(&request, *lang);
                assert!(
                    !code.contains("stale-body-marker") && !code.contains("application/json"),
                    "{} emitted a body for {}: {}",
                    lang.name(),
                    method,
                    code
                );
            }
        }
    }

    #[test]
    fn test_all_generators_add_the_body_content_type_when_unset() {
        for ct in ["application/json", "application/xml"] {
            let request = CodegenRequest::new("POST", "https://example.com")
                .with_body(Some("<a/>".to_string()))
                .with_content_type(ct);
            for lang in Language::all() {
                let code = generate(&request, *lang);
                assert!(
                    code.contains("Content-Type") && code.contains(ct),
                    "{} omitted Content-Type {}: {}",
                    lang.name(),
                    ct,
                    code
                );
            }
        }
    }

    #[test]
    fn test_a_user_content_type_wins_over_the_body_type() {
        let request = CodegenRequest::new("PUT", "https://example.com")
            .with_headers(vec![("content-type".to_string(), "text/csv".to_string())])
            .with_body(Some("a,b".to_string()))
            .with_content_type("application/json");
        for lang in Language::all() {
            let code = generate(&request, *lang);
            assert!(
                code.contains("text/csv") && !code.contains("application/json"),
                "{} overrode the user Content-Type: {}",
                lang.name(),
                code
            );
        }
    }

    #[test]
    fn test_no_content_type_is_added_without_a_body() {
        let request = CodegenRequest::new("POST", "https://example.com")
            .with_body(Some("  ".to_string()))
            .with_content_type("application/json");
        for lang in Language::all() {
            let code = generate(&request, *lang);
            assert!(
                !code.contains("application/json"),
                "{} added Content-Type without a body: {}",
                lang.name(),
                code
            );
        }
    }

    /// A body large enough to matter must not be truncated by any generator.
    #[test]
    fn test_all_generators_keep_large_bodies_intact() {
        let body = "x".repeat(200_000);
        let request = CodegenRequest::new("POST", "https://example.com").with_body(Some(body));
        for lang in Language::all() {
            let code = generate(&request, *lang);
            assert!(
                code.contains(&"x".repeat(200_000)),
                "{} truncated a large body",
                lang.name()
            );
        }
    }
}
