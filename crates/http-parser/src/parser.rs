//! Parser for .http files
//!
//! Parses tokenized .http content into structured Request objects.

use crate::ast::*;
use crate::body_escape;
use crate::error::ParseError;
use crate::lexer::{Lexer, ScriptType, Token, TokenSpan};
use crate::line_kind::is_header_name;

/// What `UnexpectedToken` says was expected where a request line belongs.
const EXPECT_METHOD: &str = "HTTP method";
/// What `UnexpectedToken` says was expected after a bare method.
const EXPECT_URL: &str = "URL";

/// Where annotations are read: scripts may only follow the body.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    BeforeRequest,
    AfterBody,
}

/// What stands where a request line was expected.
enum Start {
    /// The method and the line it is on.
    Request(HttpMethod, usize),
    /// A `###`: the request starts over.
    Separator,
    Eof,
}

fn parse_protocol(s: &str) -> Option<Protocol> {
    match s.to_lowercase().as_str() {
        "http" | "rest" => Some(Protocol::Http),
        "graphql" | "gql" => Some(Protocol::GraphQL),
        "websocket" | "ws" => Some(Protocol::WebSocket),
        "grpc" => Some(Protocol::Grpc),
        "socketio" | "socket.io" => Some(Protocol::SocketIO),
        "trpc" => Some(Protocol::Trpc),
        _ => None,
    }
}

/// Parse a comment's text (already stripped of the leading `#`) as a
/// disabled header line (`Key: Value`), using the same key validity rules
/// as the lexer's real `Header` token so a disabled header reads back
/// exactly like an enabled one. Returns `None` for comments that don't
/// look like a header, so freeform comments are left untouched.
fn parse_disabled_header(text: &str) -> Option<(String, String)> {
    let (key, value) = text.split_once(':')?;
    let key = key.trim();
    is_header_name(key).then(|| (key.to_string(), value.trim().to_string()))
}

/// Parser for .http files
pub(crate) struct Parser<'a> {
    lexer: Lexer<'a>,
    current_token: TokenSpan,
}

impl<'a> Parser<'a> {
    /// A parser holding the first token, so `parse` starts with one in hand.
    pub(crate) fn new(mut lexer: Lexer<'a>) -> Self {
        let current_token = lexer.next_token();
        Self {
            lexer,
            current_token,
        }
    }

    fn advance(&mut self) {
        self.current_token = self.lexer.next_token();
    }

    /// Source line of the token in hand, which the lexer read one token ago.
    fn line_number(&self) -> usize {
        self.current_token.line
    }

    fn unexpected(&self, expected: &str) -> ParseError {
        ParseError::UnexpectedToken {
            line: self.line_number(),
            expected: expected.to_string(),
            got: format!("{:?}", self.current_token.token),
        }
    }

    fn skip_whitespace(&mut self) {
        while matches!(
            self.current_token.token,
            Token::EmptyLine | Token::Comment(_) | Token::RequestSeparator
        ) {
            self.advance();
        }
    }

    fn skip_empty_lines(&mut self) {
        while matches!(self.current_token.token, Token::EmptyLine) {
            self.advance();
        }
    }

    fn parse_annotation(
        &mut self,
        meta: &mut RequestMeta,
        key: String,
        value: Option<String>,
    ) -> Result<(), ParseError> {
        match key.as_str() {
            "name" => meta.name = value,
            "description" => meta.description = value,
            "protocol" => {
                if let Some(v) = value {
                    let line = self.line_number();
                    let protocol = parse_protocol(&v)
                        .ok_or(ParseError::InvalidProtocol { line, protocol: v })?;
                    meta.protocol = Some(protocol);
                }
            }
            "proto" => meta.proto_path = value,
            "depends" => {
                if let Some(v) = value {
                    meta.depends
                        .extend(v.split(',').map(|s| s.trim().to_string()));
                }
            }
            // Socket.IO settings; any other annotation is ignored.
            _ => meta.sio.apply(&key, value),
        }
        Ok(())
    }

    fn parse_script_block(&mut self) -> String {
        let mut lines = Vec::new();
        while let Token::ScriptLine(line) = &self.current_token.token {
            lines.push(line.clone());
            self.advance();
        }
        lines.join("\n")
    }

    fn read_script(&mut self, scripts: &mut Scripts, script_type: ScriptType) {
        self.advance();
        let script = Some(self.parse_script_block());
        match script_type {
            ScriptType::PreScript => scripts.pre_script = script,
            ScriptType::PostScript => scripts.post_script = script,
            ScriptType::Tests => scripts.tests = script,
        }
    }

    /// Annotations, `@set` lines, comments and blank lines; after the body,
    /// scripts too.
    fn read_meta(
        &mut self,
        meta: &mut RequestMeta,
        scripts: &mut Scripts,
        place: Place,
    ) -> Result<(), ParseError> {
        loop {
            match &self.current_token.token {
                Token::Annotation(key, value) => {
                    let (key, value) = (key.clone(), value.clone());
                    self.parse_annotation(meta, key, value)?;
                }
                Token::SetVariable(name, expr) => {
                    meta.variable_extractions.push(VariableExtraction {
                        name: name.clone(),
                        expression: expr.clone(),
                    });
                }
                Token::ScriptMarker(script_type) if place == Place::AfterBody => {
                    let script_type = *script_type;
                    self.read_script(scripts, script_type);
                    continue;
                }
                Token::Comment(_) | Token::EmptyLine => {}
                _ => return Ok(()),
            }
            self.advance();
        }
    }

    fn read_method(&mut self) -> Result<Start, ParseError> {
        let start = match &self.current_token.token {
            Token::Method(m) => Start::Request(*m, self.line_number()),
            Token::RequestSeparator => Start::Separator,
            Token::Eof => return Ok(Start::Eof),
            _ => return Err(self.unexpected(EXPECT_METHOD)),
        };
        self.advance();
        Ok(start)
    }

    /// The URL, on the method's line or the next one.
    fn read_url(&mut self, start_line: usize) -> Result<String, ParseError> {
        let url = match &self.current_token.token {
            Token::Url(u) => u.clone(),
            // Blame the request line, not the token in hand: at EOF that
            // token sits one line past the document, which protide-lsp
            // turns into a diagnostic range outside the file.
            Token::Header(_, _) | Token::EmptyLine | Token::Eof => {
                return Err(ParseError::MissingUrl { line: start_line });
            }
            _ => return Err(self.unexpected(EXPECT_URL)),
        };
        self.advance();
        Ok(url)
    }

    /// A header commented out as `# Key: Value` reads as a disabled header,
    /// so whether a header is enabled survives a save and load. Only comments
    /// inside the header block count, so comments elsewhere are unaffected.
    fn read_headers(&mut self) -> Vec<KeyValue> {
        let mut headers = Vec::new();
        loop {
            let header = match &self.current_token.token {
                Token::Header(key, value) => KeyValue::new(key.clone(), value.clone()),
                Token::Comment(text) => match parse_disabled_header(text) {
                    Some((key, value)) => KeyValue {
                        key,
                        value,
                        enabled: false,
                    },
                    None => return headers,
                },
                _ => return headers,
            };
            headers.push(header);
            self.advance();
        }
    }

    fn read_body(&mut self) -> Option<String> {
        let mut body_lines = Vec::new();
        while let Token::Body(line) = &self.current_token.token {
            body_lines.push(line.clone());
            self.advance();
        }
        body_escape::unescape_body(&body_lines)
    }

    /// Parse a single request. A `###` where the request line was expected
    /// restarts from scratch, discarding annotations gathered so far. It is a
    /// loop iteration, not a recursive call: input is untrusted, and a file
    /// alternating annotations with separators would otherwise recurse once
    /// per separator and abort the process on a stack overflow.
    fn parse_request(&mut self) -> Result<Option<Request>, ParseError> {
        loop {
            let mut meta = RequestMeta::default();
            let mut scripts = Scripts::default();
            self.read_meta(&mut meta, &mut scripts, Place::BeforeRequest)?;
            let (method, start_line) = match self.read_method()? {
                Start::Request(method, line) => (method, line),
                Start::Separator => continue,
                Start::Eof => return Ok(None),
            };
            let url = self.read_url(start_line)?;
            let headers = self.read_headers();
            self.skip_empty_lines();
            let body = self.read_body();
            self.skip_empty_lines();
            self.read_meta(&mut meta, &mut scripts, Place::AfterBody)?;
            return Ok(Some(Request {
                meta,
                method,
                url,
                headers,
                body,
                scripts,
                line: start_line,
            }));
        }
    }

    /// Every request in the file, or the first error.
    pub(crate) fn parse(&mut self) -> Result<Vec<Request>, ParseError> {
        let mut requests = Vec::new();
        self.skip_whitespace();
        while self.current_token.token != Token::Eof {
            if let Some(request) = self.parse_request()? {
                requests.push(request);
            }
            self.skip_whitespace();
        }
        Ok(requests)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    #[test]
    fn test_parse_simple_get() {
        let content = r#"GET https://api.example.com/users"#;
        let requests = parse(content).unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, HttpMethod::Get);
        assert_eq!(requests[0].url, "https://api.example.com/users");
    }

    #[test]
    fn test_parse_with_headers() {
        let content = r#"
GET https://api.example.com/users
Authorization: Bearer token123
Content-Type: application/json
"#;
        let requests = parse(content).unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].headers.len(), 2);
        assert_eq!(
            requests[0].get_header("Authorization"),
            Some("Bearer token123")
        );
    }

    #[test]
    fn test_parse_with_body() {
        let content = r#"
POST https://api.example.com/users
Content-Type: application/json

{"name": "John", "email": "john@example.com"}
"#;
        let requests = parse(content).unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, HttpMethod::Post);
        assert!(requests[0].body.is_some());
        assert!(requests[0].body.as_ref().unwrap().contains("John"));
    }

    #[test]
    fn test_parse_with_annotations() {
        let content = r#"
### Create User
# @name create-user
# @description Creates a new user account

POST https://api.example.com/users
Content-Type: application/json

{"name": "John"}
"#;
        let requests = parse(content).unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].meta.name, Some("create-user".to_string()));
        assert!(requests[0].meta.description.is_some());
    }

    #[test]
    fn test_parse_multiple_requests() {
        let content = r#"
### Get Users
GET https://api.example.com/users

###

### Create User
POST https://api.example.com/users
Content-Type: application/json

{"name": "John"}
"#;
        let requests = parse(content).unwrap();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].method, HttpMethod::Get);
        assert_eq!(requests[1].method, HttpMethod::Post);
    }

    #[test]
    fn test_parse_graphql() {
        let content = r#"
### Get User by ID
# @protocol graphql

POST https://api.example.com/graphql
Content-Type: application/json

{"query": "query { user(id: 1) { name } }"}
"#;
        let requests = parse(content).unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].protocol(), Protocol::GraphQL);
    }

    #[test]
    fn test_parse_with_variable_extraction() {
        let content = r#"
### Login
# @name login

POST https://api.example.com/auth/login
Content-Type: application/json

{"email": "test@example.com", "password": "secret"}

# @set access_token = $.token
# @set user_id = $.user.id
"#;
        let requests = parse(content).unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].meta.variable_extractions.len(), 2);
        assert_eq!(
            requests[0].meta.variable_extractions[0].name,
            "access_token"
        );
    }

    #[test]
    fn parse_e2e_http_api_tests() {
        let content = include_str!("../../../e2e/http/http-api-tests.http");
        let r = parse(content).expect("http-api-tests.http failed to parse");
        assert!(r.len() >= 13, "expected ≥13 requests, got {}", r.len());
    }

    #[test]
    fn parse_e2e_http_scripting() {
        let content = include_str!("../../../e2e/http/http-scripting.http");
        let r = parse(content).expect("http-scripting.http failed to parse");
        assert!(r.len() >= 10);
    }

    #[test]
    fn parse_e2e_graphql() {
        let content = include_str!("../../../e2e/graphql/graphql-tests.http");
        let r = parse(content).expect("graphql-tests.http failed to parse");
        assert!(!r.is_empty());
        assert!(r.iter().all(|req| req.protocol() == Protocol::GraphQL));
    }

    #[test]
    fn parse_e2e_websocket() {
        let content = include_str!("../../../e2e/websocket/websocket-echo.http");
        let r = parse(content).expect("websocket-echo.http failed to parse");
        assert!(r.len() >= 5);
    }

    #[test]
    fn parse_e2e_socketio() {
        let content = include_str!("../../../e2e/socketio/socketio-echo.http");
        let r = parse(content).expect("socketio-echo.http failed to parse");
        assert!(r.len() >= 5);
    }

    #[test]
    fn parse_e2e_grpc() {
        let content = include_str!("../../../e2e/grpc/grpc-employee.http");
        let r = parse(content).expect("grpc-employee.http failed to parse");
        assert!(r.len() >= 5);
    }

    #[test]
    fn parse_e2e_trpc() {
        let content = include_str!("../../../e2e/trpc/trpc-example.http");
        let r = parse(content).expect("trpc-example.http failed to parse");
        assert!(r.len() >= 7);
    }

    #[test]
    fn test_parse_disabled_header() {
        let content = r#"
GET https://api.example.com/users
Authorization: Bearer token123
# X-Disabled: should-not-be-sent
Content-Type: application/json
"#;
        let requests = parse(content).unwrap();
        assert_eq!(requests.len(), 1);
        let headers = &requests[0].headers;
        assert_eq!(headers.len(), 3);
        assert_eq!(headers[0].key, "Authorization");
        assert!(headers[0].enabled);
        assert_eq!(headers[1].key, "X-Disabled");
        assert_eq!(headers[1].value, "should-not-be-sent");
        assert!(!headers[1].enabled);
        assert_eq!(headers[2].key, "Content-Type");
        assert!(headers[2].enabled);
    }

    #[test]
    fn test_parse_header_block_comment_not_mistaken_for_header() {
        // A comment in the header block that doesn't look like `Key: Value`
        // (no colon, or an invalid key) must stop header parsing exactly as
        // before, rather than being swallowed as a disabled header.
        let content = r#"
GET https://api.example.com/users
Authorization: Bearer token123
# just a note, no colon shape
"#;
        let requests = parse(content).unwrap();
        assert_eq!(requests[0].headers.len(), 1);
    }
}
