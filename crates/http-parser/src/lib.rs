//! # http-parser
//!
//! A parser for .http files with extended protocol support for:
//! - HTTP/REST requests
//! - GraphQL queries
//! - WebSocket connections
//! - gRPC calls
//! - Socket.IO events
//! - tRPC procedures
//!
//! ## File Format
//!
//! ```http
//! ### Request name
//! # @name my-request
//! # @protocol http
//!
//! GET https://api.example.com/users
//! Authorization: Bearer {{token}}
//! Content-Type: application/json
//!
//! {"key": "value"}
//!
//! # @pre-script
//! // JavaScript code
//!
//! # @post-script
//! // JavaScript code
//!
//! # @tests
//! expect(response.status).toBe(200);
//! ```

mod ast;
mod blocks;
mod body_escape;
mod error;
mod lexer;
mod line_kind;
mod parser;
mod sio;
mod writer;
pub use writer::single_line;

#[cfg(test)]
mod adversarial_tests;

pub use ast::*;
pub use blocks::{RequestBlock, parse_blocks, replace_request};
pub use error::ParseError;
pub use line_kind::{is_header_name, set_variable};
pub use sio::SioMeta;

use lexer::Lexer;
use parser::Parser;

/// Parse a .http file content into a list of requests
pub fn parse(content: &str) -> Result<Vec<Request>, ParseError> {
    let lexer = Lexer::new(content);
    let mut parser = Parser::new(lexer);
    parser.parse()
}
