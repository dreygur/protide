//! Utility functions for the request panel
//!
//! Contains URL encoding/decoding, base64, and HTTP status helpers.

use protide_core::models::{Environment, EnvironmentState};

/// HTTP status code to text description
pub fn status_text(status: u16) -> &'static str {
    match status {
        100 => "Continue",
        101 => "Switching Protocols",
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        204 => "No Content",
        301 => "Moved Permanently",
        302 => "Found",
        304 => "Not Modified",
        307 => "Temporary Redirect",
        308 => "Permanent Redirect",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        422 => "Unprocessable Entity",
        429 => "Too Many Requests",
        500 => "Internal Server Error",
        501 => "Not Implemented",
        502 => "Bad Gateway",
        503 => "Service Unavailable",
        504 => "Gateway Timeout",
        _ => "Unknown",
    }
}

/// URL encode a string for query parameters
pub fn url_encode(input: &str) -> String {
    let mut result = String::new();
    for c in input.chars() {
        match c {
            'A'..='Z' | 'a'..='z' | '0'..='9' | '-' | '_' | '.' | '~' => result.push(c),
            ' ' => result.push('+'),
            _ => {
                for b in c.to_string().as_bytes() {
                    result.push_str(&format!("%{:02X}", b));
                }
            }
        }
    }
    result
}

/// `url_encode`, except `{{variable}}` spans stay as typed, so text saved
/// to a file still substitutes when it is sent.
pub fn url_encode_template(input: &str) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some(start) = rest.find("{{") {
        let Some(len) = rest[start..].find("}}") else {
            break;
        };
        let end = start + len + "}}".len();
        out.push_str(&url_encode(&rest[..start]));
        out.push_str(&rest[start..end]);
        rest = &rest[end..];
    }
    out.push_str(&url_encode(rest));
    out
}

/// URL decode a string from query parameters
pub fn url_decode(input: &str) -> String {
    let mut bytes: Vec<u8> = Vec::with_capacity(input.len());
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        match c {
            '+' => bytes.push(b' '),
            '%' => {
                let hex: String = chars.by_ref().take(2).collect();
                if hex.len() == 2 {
                    if let Ok(byte) = u8::from_str_radix(&hex, 16) {
                        bytes.push(byte);
                    } else {
                        bytes.push(b'%');
                        bytes.extend_from_slice(hex.as_bytes());
                    }
                } else {
                    bytes.push(b'%');
                    bytes.extend_from_slice(hex.as_bytes());
                }
            }
            _ => {
                let mut buf = [0u8; 4];
                bytes.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
    }

    String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// Base64 encode data (for Basic auth)
pub fn base64_encode(data: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(data)
}

/// Names of the `{{variables}}` in `input` that the active environment does
/// not define, so they would be sent literally.
pub fn undefined_variables(env: Option<&EnvironmentState>, input: &str) -> Vec<String> {
    let active = env.and_then(|e| e.active());
    Environment::find_variables(input)
        .into_iter()
        .filter(|name| active.and_then(|a| a.get(name)).is_none())
        .collect()
}

/// A gRPC URL split into its server (`scheme://host[:port]`) and the
/// `package.Service/Method` path after it, if any.
pub fn split_grpc_url(url: &str) -> (&str, Option<&str>) {
    match url.match_indices('/').nth(2) {
        Some((i, _)) => (&url[..i], Some(&url[i + 1..]).filter(|p| !p.is_empty())),
        None => (url, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_url_encode() {
        assert_eq!(url_encode("hello world"), "hello+world");
        assert_eq!(url_encode("foo=bar"), "foo%3Dbar");
        assert_eq!(url_encode("test"), "test");
    }

    #[test]
    fn test_url_decode() {
        assert_eq!(url_decode("hello+world"), "hello world");
        assert_eq!(url_decode("foo%3Dbar"), "foo=bar");
        assert_eq!(url_decode("test"), "test");
    }

    #[test]
    fn test_base64_encode() {
        assert_eq!(base64_encode(b"hello"), "aGVsbG8=");
        assert_eq!(base64_encode(b"user:pass"), "dXNlcjpwYXNz");
    }

    #[test]
    fn undefined_variables_lists_only_names_the_environment_lacks() {
        let env = EnvironmentState::new();
        assert_eq!(
            undefined_variables(Some(&env), "{{base_url}}/{{missing}}"),
            vec!["missing".to_string()]
        );
        assert_eq!(
            undefined_variables(None, "{{base_url}}"),
            vec!["base_url".to_string()]
        );
        assert!(undefined_variables(Some(&env), "plain").is_empty());
    }

    #[test]
    fn test_status_text() {
        assert_eq!(status_text(200), "OK");
        assert_eq!(status_text(404), "Not Found");
        assert_eq!(status_text(500), "Internal Server Error");
    }
}
