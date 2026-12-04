//! What a single line of a .http file is shaped like: a request line, a
//! header, a URL. The lexer decides with these, and the writer and the body
//! escape use the same rules so what they write reads back unchanged.

/// RFC 9110 token characters besides letters and digits.
const TOKEN_PUNCT: &str = "!#$%&'*+-.^_`|~";
/// Opens the protocol version other .http tools write after the URL.
const VERSION_PREFIX: &str = "HTTP/";
const VAR_OPEN: &str = "{{";
const VAR_CLOSE: &str = "}}";

fn is_http_method(s: &str) -> bool {
    matches!(
        s,
        "GET"
            | "POST"
            | "PUT"
            | "PATCH"
            | "DELETE"
            | "HEAD"
            | "OPTIONS"
            | "CONNECT"
            | "TRACE"
            | "WEBSOCKET"
            | "WS"
            | "GRPC"
    )
}

/// The uppercased method keyword `trimmed` opens with, if it is one.
pub(crate) fn method_of(trimmed: &str) -> Option<String> {
    let upper = trimmed.split_whitespace().next()?.to_uppercase();
    is_http_method(&upper).then_some(upper)
}

/// Whether `trimmed` opens with a method keyword, so lexes as a request line.
pub(crate) fn opens_with_method(trimmed: &str) -> bool {
    method_of(trimmed).is_some()
}

/// A character of a header name: an RFC 9110 token character, letters
/// beyond ASCII included so the editor keeps what was typed.
pub(crate) fn is_header_char(c: char) -> bool {
    c.is_alphanumeric() || TOKEN_PUNCT.contains(c)
}

/// The `{{variable}}` that `s` opens with. The name holds no whitespace and
/// no `:`, so the variable cannot split a header line.
pub(crate) fn leading_var(s: &str) -> Option<&str> {
    let name_len = s.strip_prefix(VAR_OPEN)?.find(VAR_CLOSE)?;
    let var = &s[..VAR_OPEN.len() + name_len + VAR_CLOSE.len()];
    let name = &var[VAR_OPEN.len()..VAR_OPEN.len() + name_len];
    let plain = !name.is_empty() && !name.contains(|c: char| c == ':' || c.is_whitespace());
    plain.then_some(var)
}

/// Whether `key` reads back as a header name: token characters and
/// `{{variable}}`s, which the client substitutes before sending.
pub(crate) fn is_header_name(key: &str) -> bool {
    let mut rest = key;
    while let Some(c) = rest.chars().next() {
        let len = match leading_var(rest) {
            Some(var) => var.len(),
            None if is_header_char(c) => c.len_utf8(),
            None => return false,
        };
        rest = &rest[len..];
    }
    !key.is_empty()
}

/// `url` without a trailing `HTTP/1.1` style version.
pub(crate) fn without_version(url: &str) -> &str {
    let Some((head, last)) = url.rsplit_once(char::is_whitespace) else {
        return url;
    };
    let is_version = last
        .strip_prefix(VERSION_PREFIX)
        .is_some_and(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit() || c == '.'));
    if is_version { head.trim_end() } else { url }
}
