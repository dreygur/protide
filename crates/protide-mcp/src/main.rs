//! Protide MCP server: JSON-RPC 2.0 over stdio (Model Context Protocol)
//!
//! Usage: pipe JSON-RPC messages to stdin, one per line.
//! Responses are written to stdout, one per line.
//!
//! Exposed tools:
//!   send_request  Execute an HTTP/GraphQL request and return the full response.

use std::collections::HashMap;
use std::io::{self, BufRead, Read, Write};

use serde::Deserialize;
use serde_json::{Value, json};

use protide_core::execution::{ExecutionBody, ExecutionMode, ExecutionRequest};

mod schema;
use schema::{METHODS, TOOL_NAME, tools_list};

const JSONRPC_VERSION: &str = "2.0";
const PROTOCOL_VERSION: &str = "2024-11-05";
const PARSE_ERROR: i32 = -32700;
const INVALID_REQUEST: i32 = -32600;
const METHOD_NOT_FOUND: i32 = -32601;
const INVALID_PARAMS: i32 = -32602;
const REQUEST_TIMEOUT_SECS: u64 = 30;
/// Maximum accepted length (in bytes) for a single incoming stdin line.
/// Generous for any legitimate `send_request` payload, but bounded so a
/// single adversarial line can't force unbounded buffering.
const MAX_LINE_BYTES: usize = 10 * 1024 * 1024;

#[derive(serde::Serialize)]
struct Response {
    jsonrpc: &'static str,
    id: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Value>,
}

impl Response {
    fn ok(id: Value, result: Value) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION,
            id,
            result: Some(result),
            error: None,
        }
    }
    fn rpc_error(id: Value, code: i32, message: &str) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION,
            id,
            result: None,
            error: Some(json!({"code": code, "message": message})),
        }
    }
    fn tool_error(id: Value, message: impl Into<String>) -> Self {
        Self::ok(
            id,
            json!({"content": [{"type": "text", "text": message.into()}], "isError": true}),
        )
    }
}

/// How `send_request` sends: plain HTTP unless asked for GraphQL. Any other
/// value is rejected rather than silently run as HTTP.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    #[default]
    Http,
    Graphql,
}

#[derive(Debug, Deserialize)]
struct SendRequestArgs {
    method: String,
    url: String,
    #[serde(default)]
    headers: Vec<HeaderPair>,
    body: Option<String>,
    #[serde(default)]
    env_vars: HashMap<String, String>,
    #[serde(default)]
    pre_script: String,
    #[serde(default)]
    post_script: String,
    #[serde(default)]
    tests: String,
    #[serde(default)]
    mode: Mode,
    #[serde(default)]
    graphql_query: String,
    #[serde(default)]
    graphql_variables: String,
    #[serde(default)]
    graphql_operation_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct HeaderPair {
    key: String,
    value: String,
}

/// One line read from the client.
#[derive(Debug, PartialEq, Eq)]
enum Incoming {
    Line(String),
    /// Longer than `MAX_LINE_BYTES`; the rest of it was skipped unread.
    TooLong,
    Eof,
}

/// Discards input up to and including the next newline, a buffer at a time.
fn skip_line(reader: &mut impl BufRead) -> io::Result<()> {
    loop {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            return Ok(());
        }
        if let Some(i) = chunk.iter().position(|&b| b == b'\n') {
            reader.consume(i + 1);
            return Ok(());
        }
        let len = chunk.len();
        reader.consume(len);
    }
}

/// Reads one line, holding at most `MAX_LINE_BYTES + 1` bytes of it.
fn read_line(reader: &mut impl BufRead) -> io::Result<Incoming> {
    let mut buf = Vec::new();
    let limit = MAX_LINE_BYTES as u64 + 1;
    if reader.by_ref().take(limit).read_until(b'\n', &mut buf)? == 0 {
        return Ok(Incoming::Eof);
    }
    let ended = buf.last() == Some(&b'\n');
    if !ended && buf.len() > MAX_LINE_BYTES {
        skip_line(reader)?;
        return Ok(Incoming::TooLong);
    }
    if ended {
        buf.pop();
    }
    Ok(Incoming::Line(String::from_utf8_lossy(&buf).into_owned()))
}

fn call_tool(id: Value, params: &Value) -> Response {
    let name = params["name"].as_str().unwrap_or("");
    if name != TOOL_NAME {
        return Response::rpc_error(id, INVALID_PARAMS, &format!("Unknown tool: {name}"));
    }

    let args: SendRequestArgs = match serde_json::from_value(params["arguments"].clone()) {
        Ok(a) => a,
        Err(e) => {
            return Response::rpc_error(id, INVALID_PARAMS, &format!("Invalid arguments: {e}"));
        }
    };
    if !METHODS.contains(&args.method.as_str()) {
        let message = format!("Invalid arguments: unsupported method {}", args.method);
        return Response::rpc_error(id, INVALID_PARAMS, &message);
    }

    let mode = match args.mode {
        Mode::Graphql => ExecutionMode::GraphQL {
            query: args.graphql_query,
            variables: args.graphql_variables,
            operation_name: args.graphql_operation_name,
        },
        Mode::Http => ExecutionMode::Http,
    };

    let req = ExecutionRequest {
        method: args.method,
        url: args.url,
        headers: args.headers.into_iter().map(|h| (h.key, h.value)).collect(),
        body: args
            .body
            .map(ExecutionBody::Text)
            .unwrap_or(ExecutionBody::None),
        mode,
        pre_script: args.pre_script,
        post_script: args.post_script,
        tests: args.tests,
        env_vars: args.env_vars,
        variable_extractions: vec![],
        timeout_secs: REQUEST_TIMEOUT_SECS,
        verify_ssl: true,
        impersonate_browser: false,
    };

    // Own thread so a panic in the executor fails this call, not the server.
    let result =
        std::thread::spawn(move || protide_core::execution::execute(req, &Default::default()))
            .join()
            .unwrap_or(Err(protide_core::execution::ExecutionError::Panicked));

    match result {
        Ok(r) => {
            let body = serde_json::to_string_pretty(&r).unwrap_or_else(|e| e.to_string());
            Response::ok(id, json!({"content": [{"type": "text", "text": body}]}))
        }
        Err(e) => Response::tool_error(id, e.to_string()),
    }
}

/// The response to one line, or `None` for a notification or blank line.
fn handle(line: &str) -> Option<Response> {
    if line.trim().is_empty() {
        return None;
    }
    let Ok(msg) = serde_json::from_str::<Value>(line) else {
        return Some(Response::rpc_error(Value::Null, PARSE_ERROR, "Parse error"));
    };
    if msg.is_array() {
        let message = "Invalid Request: batch requests are not supported";
        return Some(Response::rpc_error(Value::Null, INVALID_REQUEST, message));
    }
    // Notifications (no id field) require no response
    let id = msg.get("id").cloned()?;
    let params = msg.get("params").cloned().unwrap_or(Value::Null);

    Some(match msg["method"].as_str().unwrap_or("") {
        "initialize" => Response::ok(
            id,
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {"tools": {}},
                "serverInfo": {
                    "name": "protide",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        ),
        "ping" => Response::ok(id, json!({})),
        "tools/list" => Response::ok(id, tools_list()),
        "tools/call" => call_tool(id, &params),
        _ => Response::rpc_error(id, METHOD_NOT_FOUND, "Method not found"),
    })
}

fn reply(out: &mut impl Write, resp: &Response) -> io::Result<()> {
    serde_json::to_writer(&mut *out, resp)?;
    writeln!(out)?;
    out.flush()
}

fn main() {
    let mut input = io::stdin().lock();
    let mut out = io::stdout().lock();

    loop {
        let resp = match read_line(&mut input) {
            Ok(Incoming::Eof) => break,
            Ok(Incoming::TooLong) => {
                let message = "Invalid Request: line exceeds maximum allowed size";
                Some(Response::rpc_error(Value::Null, INVALID_REQUEST, message))
            }
            Ok(Incoming::Line(line)) => handle(&line),
            Err(e) => {
                eprintln!("[-] reading stdin failed: {e}");
                break;
            }
        };
        if let Some(resp) = resp
            && let Err(e) = reply(&mut out, &resp)
        {
            eprintln!("[-] writing stdout failed: {e}");
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// FIXED: the size check ran after `lines()` had buffered the whole line,
    /// so an endless line was read into memory until the process died.
    #[test]
    fn an_overlong_line_is_cut_at_the_limit_and_skipped() {
        let endless = io::repeat(b'a').take(3 * MAX_LINE_BYTES as u64);
        let mut input = io::BufReader::new(endless.chain(&b"\n{}\n"[..]));
        assert_eq!(read_line(&mut input).unwrap(), Incoming::TooLong);
        assert_eq!(read_line(&mut input).unwrap(), Incoming::Line("{}".into()));
        assert_eq!(read_line(&mut input).unwrap(), Incoming::Eof);
    }
}
