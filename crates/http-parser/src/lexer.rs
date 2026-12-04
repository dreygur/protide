//! Lexer for .http files
//!
//! Tokenizes .http file content into a stream of tokens for the parser.

use crate::ast::HttpMethod;
use crate::body_escape::{self, Spot};
use crate::line_kind::{is_header_name, method_of, set_parts, without_version};

/// Schemes that make a line unambiguously a URL rather than a header.
const URL_SCHEMES: [&str; 5] = ["http://", "https://", "ws://", "wss://", "grpc://"];
/// Opens a line that starts a new request block.
const SEPARATOR: &str = "###";
/// Opens an annotation line, which also ends a script.
const ANNOTATION_START: &str = "# @";
/// Opens a `{{variable}}`.
const VAR_OPEN: &str = "{{";
/// Annotation keywords that open a script block.
const SCRIPT_MARKERS: [(&str, ScriptType); 3] = [
    ("pre-script", ScriptType::PreScript),
    ("post-script", ScriptType::PostScript),
    ("tests", ScriptType::Tests),
];

/// Token types for the .http file format
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    /// Request separator (###)
    RequestSeparator,
    /// Comment line starting with # (not an annotation)
    Comment(String),
    /// Annotation like @name, @protocol, etc.
    Annotation(String, Option<String>),
    /// HTTP method (GET, POST, etc.)
    Method(HttpMethod),
    /// URL
    Url(String),
    /// Header line (Key: Value)
    Header(String, String),
    /// Body content line
    Body(String),
    /// Empty line
    EmptyLine,
    /// Opens a script block that runs until the next annotation or `###`.
    ScriptMarker(ScriptType),
    /// Script content line
    ScriptLine(String),
    /// Variable extraction (# @set name = expression)
    SetVariable(String, String),
    /// End of file
    Eof,
}

/// Which script block a marker opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScriptType {
    PreScript,
    PostScript,
    Tests,
}

/// A token paired with the source line it came from, counted from 1.
///
/// Tokens are attached to their line number at the moment they're emitted by
/// the lexer, rather than derived later from the lexer's current cursor
/// position. This matters because the parser (see `Parser::new`) eagerly
/// reads one token ahead, so by the time a token is examined the lexer's
/// cursor has already moved past it. Asking for the "current" line then
/// would report the position of the *next* unread token, not the token in
/// hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TokenSpan {
    pub(crate) token: Token,
    pub(crate) line: usize,
}

/// Lexer for .http files
pub(crate) struct Lexer<'a> {
    lines: Vec<&'a str>,
    current_line: usize,
    in_script: Option<ScriptType>,
    in_body: bool,
    /// The URL of a request line, returned by the call after its method.
    pending_token: Option<TokenSpan>,
    /// *URL position*: a bare `Token::Method` was just emitted, so the next
    /// line is the URL. Only there may a line opening with `{{` be one.
    expect_url: bool,
    /// A request line was read since the last `###`.
    in_request: bool,
    /// A blank line followed that request line. Headers never come after
    /// one, so a header or URL shaped line here opens the body.
    after_blank: bool,
}

impl<'a> Lexer<'a> {
    pub(crate) fn new(content: &'a str) -> Self {
        // A UTF-8 BOM is not whitespace, so left in place it would glue itself
        // to the first token (typically the method keyword) and make an
        // otherwise valid file unparseable. Editors on Windows write it freely.
        let content = content.strip_prefix('\u{feff}').unwrap_or(content);
        Self {
            lines: content.lines().collect(),
            current_line: 0,
            in_script: None,
            in_body: false,
            pending_token: None,
            expect_url: false,
            in_request: false,
            after_blank: false,
        }
    }

    /// The next token, tagged with its source line counted from 1.
    pub(crate) fn next_token(&mut self) -> TokenSpan {
        if let Some(token) = self.pending_token.take() {
            return token;
        }

        if self.current_line >= self.lines.len() {
            return TokenSpan {
                token: Token::Eof,
                line: self.current_line + 1,
            };
        }

        // The tokens this call produces belong to the line about to be
        // consumed, so its number is taken before the cursor moves.
        let line_num = self.current_line + 1;
        let line = self.lines[self.current_line];
        self.current_line += 1;
        // URL position lasts exactly one line: consuming any line spends it.
        let expect_url = std::mem::take(&mut self.expect_url);
        let span = |token| TokenSpan {
            token,
            line: line_num,
        };

        if self.in_script.is_some() {
            let trimmed = line.trim();
            if trimmed.starts_with(SEPARATOR) || trimmed.starts_with(ANNOTATION_START) {
                self.in_script = None;
                // The marker belongs to what follows the script: read it again.
                self.current_line -= 1;
                return self.next_token();
            }
            return span(Token::ScriptLine(body_escape::unescape(line, Spot::Script)));
        }

        let trimmed = line.trim();

        if trimmed.is_empty() {
            if self.in_body {
                return span(Token::Body(line.to_string()));
            }
            self.after_blank = self.in_request;
            return span(Token::EmptyLine);
        }

        if trimmed.starts_with(SEPARATOR) {
            self.in_body = false;
            self.in_request = false;
            self.after_blank = false;
            // Title (if any) becomes a comment; separator itself has no text.
            return span(Token::RequestSeparator);
        }

        // A `#` line always ends the body.
        if trimmed.starts_with('#') {
            self.in_body = false;
            let comment = trimmed.trim_start_matches('#').trim();

            if comment.starts_with('@') {
                return span(self.parse_annotation(comment));
            }

            return span(Token::Comment(comment.to_string()));
        }

        if self.in_body {
            return span(Token::Body(line.to_string()));
        }

        if let Some(method) = method_of(trimmed) {
            // A URL on the method's own line becomes a pending token; a bare
            // method instead puts the lexer in URL position for the next line.
            let url = trimmed
                .split_once(char::is_whitespace)
                .map(|(_, rest)| without_version(rest.trim()))
                .filter(|u| !u.is_empty());
            self.expect_url = url.is_none();
            self.in_request = true;
            self.after_blank = false;
            if let Some(url) = url {
                self.pending_token = Some(span(Token::Url(url.to_string())));
            }
            return span(Token::Method(method));
        }

        if self.after_blank {
            self.in_body = true;
            return span(Token::Body(line.to_string()));
        }

        // A line beginning with a URL scheme is a URL, never a header. Decided
        // *before* the header rule because `find(':')` would otherwise split
        // `https://api.test/x` into key `https` and value `//api.test/x`, and
        // inside a header block that is silent, putting a header named after the
        // scheme on the wire. No real header name is a scheme followed by `//`,
        // so claiming these lines here is safe. The `{{var}}` URL form below
        // must stay *after* the header rule, or `Authorization: Bearer {{token}}`
        // would lex as a URL.
        if URL_SCHEMES.iter().any(|scheme| trimmed.starts_with(scheme)) {
            return span(Token::Url(without_version(trimmed).to_string()));
        }

        // `{` and `"` are not token characters, so a JSON line never passes.
        // In URL position `{{host}}:8080/x` is the URL, not a header.
        if let Some((key, value)) = trimmed.split_once(':')
            && is_header_name(key.trim())
            && !(expect_url && key.starts_with(VAR_OPEN))
        {
            return span(Token::Header(
                key.trim().to_string(),
                value.trim().to_string(),
            ));
        }

        // A line carrying `{{var}}` is a URL only in URL position, the one place
        // the parser accepts a URL token. Outside it the line is a body: a body
        // is never in URL position, so `{{payload}}`, JSON and `note={{note}}`
        // form bodies all stay bodies.
        if expect_url && trimmed.contains(VAR_OPEN) {
            return span(Token::Url(without_version(trimmed).to_string()));
        }

        self.in_body = true;
        span(Token::Body(line.to_string()))
    }

    fn parse_annotation(&mut self, comment: &str) -> Token {
        let annotation = comment.trim_start_matches('@');
        let keyword = annotation.split(' ').next().unwrap_or(annotation);
        if let Some(&(_, script_type)) = SCRIPT_MARKERS.iter().find(|(k, _)| *k == keyword) {
            self.in_script = Some(script_type);
            return Token::ScriptMarker(script_type);
        }

        if let Some((name, expr)) = set_parts(annotation) {
            return Token::SetVariable(name.to_string(), expr.to_string());
        }

        let parts: Vec<&str> = annotation.splitn(2, char::is_whitespace).collect();
        let key = parts[0].to_string();
        let value = parts.get(1).map(|s| s.trim().to_string());

        Token::Annotation(key, value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lexer_simple_get() {
        let content = "GET https://api.example.com/users";
        let mut lexer = Lexer::new(content);

        assert!(matches!(
            lexer.next_token().token,
            Token::Method(HttpMethod::Get)
        ));
    }

    #[test]
    fn test_lexer_with_headers() {
        let content = r#"GET https://api.example.com/users
Authorization: Bearer token123
Content-Type: application/json"#;

        let mut lexer = Lexer::new(content);
        assert!(matches!(lexer.next_token().token, Token::Method(_)));
        assert!(matches!(lexer.next_token().token, Token::Url(_)));
        assert!(matches!(lexer.next_token().token, Token::Header(k, _) if k == "Authorization"));
        assert!(matches!(lexer.next_token().token, Token::Header(k, _) if k == "Content-Type"));
    }

    #[test]
    fn test_lexer_annotations() {
        let content = r#"### My Request
# @name my-request
# @protocol graphql
GET https://api.example.com"#;

        let mut lexer = Lexer::new(content);
        assert!(matches!(lexer.next_token().token, Token::RequestSeparator));
        assert!(
            matches!(lexer.next_token().token, Token::Annotation(k, Some(v)) if k == "name" && v == "my-request")
        );
        assert!(
            matches!(lexer.next_token().token, Token::Annotation(k, Some(v)) if k == "protocol" && v == "graphql")
        );
    }
}
