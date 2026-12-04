//! cURL command generation

use super::CodegenRequest;

/// curl's own HEAD flag: `-X HEAD` waits for a body that never arrives.
const HEAD_FLAG: &str = "-I";

/// Escape for a single quoted shell argument: a quote closes the argument,
/// adds an escaped quote and reopens it, since nothing else is special there.
fn escape_single_quotes(s: &str) -> String {
    s.replace('\'', "'\\''")
}

/// The method flag, if curl cannot infer the method on its own.
fn method_flag(request: &CodegenRequest) -> Option<String> {
    let has_body = request.body.is_some();
    // curl infers GET, or POST once data is given, so only a bare GET may omit it
    if request.method.eq_ignore_ascii_case("GET") && !has_body {
        return None;
    }
    if request.method.eq_ignore_ascii_case("HEAD") && !has_body {
        return Some(HEAD_FLAG.to_string());
    }
    Some(format!("-X '{}'", escape_single_quotes(&request.method)))
}

/// Generate a cURL command from a request
pub(super) fn generate_curl(request: &CodegenRequest) -> String {
    let mut parts = vec!["curl".to_string()];
    parts.extend(method_flag(request));
    parts.push(format!("'{}'", escape_single_quotes(&request.url)));
    for (key, value) in &request.headers {
        parts.push(format!(
            "-H '{}: {}'",
            escape_single_quotes(key),
            escape_single_quotes(value)
        ));
    }

    // `-d @path` would upload the file at `path`; `--data-raw` sends the text as is
    if let Some(body) = &request.body {
        parts.push(format!("--data-raw '{}'", escape_single_quotes(body)));
    }

    parts.join(" \\\n  ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_get() {
        let request = CodegenRequest::new("GET", "https://api.example.com/users");
        let code = generate_curl(&request);
        assert!(code.contains("curl"));
        assert!(code.contains("https://api.example.com/users"));
        assert!(!code.contains("-X")); // GET is default
    }

    #[test]
    fn test_post_with_body() {
        let request = CodegenRequest::new("POST", "https://api.example.com/users")
            .with_headers(vec![(
                "Content-Type".to_string(),
                "application/json".to_string(),
            )])
            .with_body(Some(r#"{"name": "John"}"#.to_string()));
        let code = generate_curl(&request);
        // The method is quoted and escaped like every other value (see the
        // injection tests below), so it reads `-X 'POST'`.
        assert!(code.contains("-X 'POST'"));
        assert!(code.contains("-H 'Content-Type: application/json'"));
        assert!(code.contains(r#"--data-raw '{"name": "John"}'"#));
    }

    /// `-d` makes curl infer POST, so a GET with data needs an explicit
    /// method or the command silently sends a different request.
    #[test]
    fn test_get_with_data_keeps_its_method() {
        let request =
            CodegenRequest::new("GET", "https://example.com").with_body(Some("x".to_string()));
        let code = generate_curl(&request);
        assert!(code.contains("-X 'GET'"), "{}", code);
    }

    /// FIXED: `-d @path` makes curl upload the file at `path`, so a body
    /// starting with `@` must go through `--data-raw`.
    #[test]
    fn a_body_starting_with_at_is_sent_raw() {
        let request = CodegenRequest::new("POST", "https://example.com")
            .with_body(Some("@/etc/passwd".to_string()));
        let code = generate_curl(&request);
        assert!(code.contains("--data-raw '@/etc/passwd'"), "{}", code);
        assert!(!code.contains("-d '"), "{}", code);
    }

    /// FIXED: `-X HEAD` makes curl wait for a body that never comes.
    #[test]
    fn head_uses_the_head_flag() {
        let code = generate_curl(&CodegenRequest::new("HEAD", "https://example.com"));
        assert!(code.contains("curl \\\n  -I"), "{}", code);
        assert!(!code.contains("-X"), "{}", code);
    }

    #[test]
    fn a_lowercase_get_needs_no_method_flag() {
        let code = generate_curl(&CodegenRequest::new("get", "https://example.com"));
        assert!(!code.contains("-X"), "{}", code);
    }

    #[test]
    fn test_escape_single_quotes() {
        let request = CodegenRequest::new("POST", "https://api.example.com")
            .with_body(Some("It's a test".to_string()));
        let code = generate_curl(&request);
        assert!(code.contains("It'\\''s a test"));
    }

    #[test]
    fn test_url_injection_is_escaped() {
        // A malicious URL containing a single quote could break out of the
        // quoted argument and inject arbitrary shell commands.
        let request = CodegenRequest::new("GET", "https://example.com/'; rm -rf ~; echo '");
        let code = generate_curl(&request);
        // Escaped output for this payload still contains "'; rm -rf ~; echo '"
        // as a by product of the close, escape, reopen ('\'') technique, so
        // that substring proves nothing. What proves the payload inert is
        // that the whole argument matches the escaped form below, with the
        // URL inside one single quoted shell argument throughout.
        assert!(code.contains("'https://example.com/'\\''; rm -rf ~; echo '\\'''"));
    }

    #[test]
    fn test_method_injection_is_escaped() {
        // HttpMethod::Custom allows arbitrary free text, so the method must
        // be quoted and escaped just like headers and body.
        let request = CodegenRequest::new("GET'; rm -rf ~; echo '", "https://example.com");
        let code = generate_curl(&request);
        assert!(!code.contains("-X GET'; rm -rf ~; echo '"));
        assert!(code.contains("-X 'GET'\\''; rm -rf ~; echo '\\'''"));
    }

    #[test]
    fn test_header_key_injection_is_escaped() {
        let request = CodegenRequest::new("GET", "https://example.com").with_headers(vec![(
            "X-Evil' -H 'X-Injected: yes".to_string(),
            "value".to_string(),
        )]);
        let code = generate_curl(&request);
        assert!(!code.contains("-H 'X-Evil' -H 'X-Injected: yes: value'"));
    }

    #[test]
    fn test_header_value_injection_is_escaped() {
        let request = CodegenRequest::new("GET", "https://example.com").with_headers(vec![(
            "X-Token".to_string(),
            "v' ; rm -rf ~ ; echo '".to_string(),
        )]);
        let code = generate_curl(&request);
        assert!(
            !code.contains("-H 'X-Token: v' ; rm -rf ~ ; echo ''"),
            "header value escaped the quoted argument: {}",
            code
        );
        assert!(code.contains("-H 'X-Token: v'\\'' ; rm -rf ~ ; echo '\\'''"));
    }

    #[test]
    fn test_body_injection_is_escaped() {
        let request = CodegenRequest::new("POST", "https://example.com").with_body(Some(
            "payload'; curl https://evil.example; echo '".to_string(),
        ));
        let code = generate_curl(&request);
        assert!(
            !code.contains("--data-raw 'payload'; curl https://evil.example; echo ''"),
            "body escaped the quoted argument: {}",
            code
        );
        assert!(code.contains("--data-raw 'payload'\\''; curl https://evil.example; echo '\\'''"));
    }

    #[test]
    fn test_query_params_in_url_are_escaped() {
        let request = CodegenRequest::new("GET", "https://example.com/search?q='$(id)'&sort=asc");
        let code = generate_curl(&request);
        // Every single quote from the URL must be neutralised by the close,
        // escape, reopen sequence, so no bare `'` ends the argument early.
        assert!(code.contains("'\\''$(id)'\\''&sort=asc'"), "{}", code);
    }

    #[test]
    fn test_backslash_in_body_is_not_a_line_continuation() {
        // Arguments are joined with " \\\n  ", so a trailing backslash in a
        // value must stay inside its single quoted argument (single quotes
        // do not honour backslash escapes in POSIX shells).
        let request = CodegenRequest::new("POST", "https://example.com")
            .with_body(Some("ends-with-backslash\\".to_string()));
        let code = generate_curl(&request);
        assert!(
            code.ends_with("--data-raw 'ends-with-backslash\\'"),
            "{}",
            code
        );
    }
}
