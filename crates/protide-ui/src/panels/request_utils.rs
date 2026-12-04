//! Utility functions for the request panel
//!
//! URL encoding and decoding, variable checks and gRPC URL splitting.

use protide_core::models::{Environment, EnvironmentState};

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

    /// Query style: a space is `+`, and every reserved character, `+` and
    /// `%` included, is percent encoded.
    #[test]
    fn test_url_encode() {
        assert_eq!(url_encode("hello world"), "hello+world");
        assert_eq!(url_encode("foo=bar&b"), "foo%3Dbar%26b");
        assert_eq!(url_encode("100%+?#/:"), "100%25%2B%3F%23%2F%3A");
        assert_eq!(url_encode("test"), "test");
    }

    /// `+` and `%20` both read as a space; a broken escape stays as typed.
    #[test]
    fn test_url_decode() {
        assert_eq!(url_decode("hello+world"), "hello world");
        assert_eq!(url_decode("hello%20world"), "hello world");
        assert_eq!(url_decode("foo%3Dbar"), "foo=bar");
        assert_eq!(url_decode("%"), "%");
        assert_eq!(url_decode("%2"), "%2");
        assert_eq!(url_decode("%GG"), "%GG");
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
}
