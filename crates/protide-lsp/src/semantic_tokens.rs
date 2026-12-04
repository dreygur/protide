use crate::symbols::{offset_in, utf16_len};
use std::ops::Range;
use tower_lsp::lsp_types::SemanticToken;

pub const TOK_KEYWORD: u32 = 0;
pub const TOK_STRING: u32 = 1;
pub const TOK_PROPERTY: u32 = 2;
pub const TOK_PARAMETER: u32 = 3;
pub const TOK_COMMENT: u32 = 4;
pub const TOK_NUMBER: u32 = 5;

const VAR_OPEN: &str = "{{";
const VAR_CLOSE: &str = "}}";

/// A token within one line, in bytes: start, length, type.
type Span = (usize, usize, u32);

/// The text after the method when `s` is a request line.
pub fn try_request_line(s: &str) -> Option<&str> {
    let methods = [
        "GET ",
        "POST ",
        "PUT ",
        "PATCH ",
        "DELETE ",
        "HEAD ",
        "OPTIONS ",
        "WEBSOCKET ",
        "GRPC ",
    ];
    for m in &methods {
        if let Some(rest) = s.strip_prefix(m) {
            return Some(rest);
        }
    }
    None
}

/// Delta encodes one token against the previous one.
pub fn make_token(
    line: u32,
    prev_line: u32,
    start: u32,
    prev_start: u32,
    len: u32,
    tok_type: u32,
) -> SemanticToken {
    let delta_line = line - prev_line;
    let delta_start = if delta_line == 0 {
        start - prev_start
    } else {
        start
    };
    SemanticToken {
        delta_line,
        delta_start,
        length: len,
        token_type: tok_type,
        token_modifiers_bitset: 0,
    }
}

fn variables(line: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut from = 0;
    while let Some(open) = line[from..].find(VAR_OPEN).map(|i| from + i) {
        let Some(close) = line[open + VAR_OPEN.len()..].find(VAR_CLOSE) else {
            break;
        };
        let len = VAR_OPEN.len() + close + VAR_CLOSE.len();
        spans.push((open, len, TOK_PARAMETER));
        from = open + len;
    }
    spans
}

/// Standalone numeric literals: port numbers, status codes.
fn numbers(line: &str) -> Vec<Span> {
    let bytes = line.as_bytes();
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut spans = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if !bytes[i].is_ascii_digit() || (i > 0 && is_word(bytes[i - 1])) {
            i += 1;
            continue;
        }
        let end = line[i..]
            .find(|c: char| !c.is_ascii_digit())
            .map_or(line.len(), |n| i + n);
        if bytes.get(end).is_none_or(|&b| !is_word(b)) {
            spans.push((i, end - i, TOK_NUMBER));
        }
        i = end;
    }
    spans
}

/// `spans` in order with any span that overlaps an earlier one dropped.
fn disjoint(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_unstable();
    let mut end = 0;
    spans.retain(|&(start, len, _)| {
        let keep = start >= end;
        if keep {
            end = start + len;
        }
        keep
    });
    spans
}

/// `base` over `range` with the `inner` spans inside it cut out, so no two
/// tokens overlap.
fn carve(range: Range<usize>, inner: Vec<Span>, base: u32) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut at = range.start;
    for span in inner {
        if span.0 > at {
            spans.push((at, span.0 - at, base));
        }
        at = span.0 + span.1;
        spans.push(span);
    }
    if range.end > at {
        spans.push((at, range.end - at, base));
    }
    spans
}

/// Non overlapping spans of one line, in order. A comment or separator is
/// one token; a URL is a string with its variables cut out.
fn line_spans(line: &str) -> Vec<Span> {
    let trimmed = line.trim_start();
    let indent = line.len() - trimmed.len();
    if trimmed.starts_with("###") {
        return vec![(0, line.len(), TOK_KEYWORD)];
    }
    if trimmed.starts_with('#') {
        return vec![(0, line.len(), TOK_COMMENT)];
    }
    if let Some(rest) = try_request_line(trimmed) {
        let url = rest.trim();
        let url_start = offset_in(line, url);
        let url_end = url_start + url.len();
        let vars: Vec<Span> = variables(line)
            .into_iter()
            .filter(|&(s, n, _)| s >= url_start && s + n <= url_end)
            .collect();
        let mut spans = vec![(indent, trimmed.len() - rest.len() - 1, TOK_KEYWORD)];
        spans.extend(carve(url_start..url_end, vars, TOK_STRING));
        return spans;
    }
    let mut inline = variables(line);
    inline.extend(numbers(line));
    let inline = disjoint(inline);
    if let Some(colon) = trimmed.find(':').filter(|_| !trimmed.starts_with('{')) {
        let name_end = indent + colon;
        let mut spans = vec![(indent, colon, TOK_PROPERTY)];
        spans.extend(inline.into_iter().filter(|&(s, _, _)| s >= name_end));
        return spans;
    }
    inline
}

/// Semantic tokens of `content`, columns in UTF-16 units as LSP requires.
pub fn tokenize(content: &str) -> Vec<SemanticToken> {
    let mut tokens = Vec::new();
    let mut prev_line = 0u32;
    let mut prev_start = 0u32;

    for (line_num, line) in content.lines().enumerate() {
        let ln = line_num as u32;
        for (start, len, tok_type) in line_spans(line) {
            let col = utf16_len(&line[..start]);
            let width = utf16_len(&line[start..start + len]);
            tokens.push(make_token(ln, prev_line, col, prev_start, width, tok_type));
            prev_line = ln;
            prev_start = col;
        }
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indented_request_line_gets_correct_method_and_url_token_spans() {
        let tokens = tokenize("  GET https://example.com");
        assert_eq!(
            tokens.len(),
            2,
            "expected a KEYWORD token and a STRING token"
        );

        let method = &tokens[0];
        assert_eq!(
            method.delta_start, 2,
            "method token should start after the 2-space indent"
        );
        assert_eq!(
            method.length, 3,
            "method token length should be just 'GET' (3), not indent + 'GET'"
        );

        let url = &tokens[1];
        // Same line as the method token, so delta_start is relative to the
        // method token's start (2), not absolute from column 0.
        assert_eq!(url.delta_line, 0);
        assert_eq!(
            url.delta_start, 4,
            "URL token should start right after 'GET ' (3 + 1 space)"
        );
        assert_eq!(url.length, "https://example.com".len() as u32);
    }

    /// Tokens as absolute `(line, start, length, type)`.
    fn absolute(content: &str) -> Vec<(u32, u32, u32, u32)> {
        let (mut line, mut start) = (0, 0);
        tokenize(content)
            .iter()
            .map(|t| {
                if t.delta_line > 0 {
                    start = 0;
                }
                line += t.delta_line;
                start += t.delta_start;
                (line, start, t.length, t.token_type)
            })
            .collect()
    }

    /// FIXED: the length was measured from column 0, so an indented header
    /// name token swallowed the colon and the space after it.
    #[test]
    fn an_indented_header_name_token_covers_only_the_name() {
        assert_eq!(absolute("  X-Key: v"), vec![(0, 2, 5, TOK_PROPERTY)]);
    }

    /// FIXED: columns were bytes, but LSP counts UTF-16 units.
    #[test]
    fn token_columns_are_utf16_units() {
        let tokens = absolute("GET https://例え.com/{{id}}");
        assert!(tokens.contains(&(0, 19, 6, TOK_PARAMETER)), "{tokens:?}");
    }

    /// FIXED: numbers and variables were emitted inside comment, URL and
    /// header name tokens, which LSP does not allow.
    #[test]
    fn tokens_never_overlap() {
        let tokens = absolute("# port 8080\nGET {{base}}/v1/2\nX-1: 2\n");
        for pair in tokens.windows(2) {
            let ((l1, s1, n1, _), (l2, s2, _, _)) = (pair[0], pair[1]);
            assert!(l1 < l2 || s1 + n1 <= s2, "{tokens:?}");
        }
        assert!(tokens.contains(&(1, 4, 8, TOK_PARAMETER)), "{tokens:?}");
        assert!(tokens.contains(&(1, 12, 5, TOK_STRING)), "{tokens:?}");
    }

    #[test]
    fn unindented_request_line_still_works() {
        let tokens = tokenize("POST https://example.com/users");
        assert_eq!(tokens.len(), 2);
        assert_eq!(tokens[0].delta_start, 0);
        assert_eq!(tokens[0].length, 4);
        assert_eq!(tokens[1].delta_start, 5);
        assert_eq!(tokens[1].length, "https://example.com/users".len() as u32);
    }
}
