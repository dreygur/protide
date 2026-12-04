//! The protide-mcp stdio server answers every request that carries an `id`,
//! with a JSON-RPC 2.0 error when it cannot serve it
//! (https://www.jsonrpc.org/specification#error_object). A message left
//! unanswered would leave the client waiting on that `id` forever.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// Longest a server run may take, a real HTTP round trip included, before
/// the test kills it and fails.
const RUN_LIMIT: Duration = Duration::from_secs(10);
/// Cap on every blocking socket call of the loopback server.
const SOCKET_TIMEOUT: Duration = Duration::from_secs(5);
/// Ends the head of an HTTP request.
const HEAD_END: &[u8] = b"\r\n\r\n";

/// Spawn the built protide-mcp binary, write `input` to its stdin, close
/// stdin, and collect the lines it writes to stdout until it exits. A run
/// longer than `RUN_LIMIT` is killed and fails the test.
fn run_mcp(input: &str) -> Vec<String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_protide-mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("failed to spawn protide-mcp binary");

    let mut stdin = child.stdin.take().unwrap();
    let input = input.to_string();
    // Dropping `stdin` at the end of the thread closes the pipe, so the
    // server reads EOF and exits.
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));

    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let lines: Vec<String> = BufReader::new(stdout)
            .lines()
            .map_while(Result::ok)
            .collect();
        tx.send(lines).ok();
    });

    let lines = rx.recv_timeout(RUN_LIMIT);
    if lines.is_err() {
        child.kill().expect("kill protide-mcp");
    }
    child.wait().expect("wait for protide-mcp");
    writer.join().unwrap().expect("write stdin");
    lines.expect("protide-mcp did not exit in time")
}

/// Serve `body` as a JSON `200 OK` to one connection on a loopback port and
/// return the base URL.
fn serve_once(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let Ok((mut conn, _)) = listener.accept() else {
            return;
        };
        conn.set_read_timeout(Some(SOCKET_TIMEOUT)).unwrap();
        conn.set_write_timeout(Some(SOCKET_TIMEOUT)).unwrap();
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(HEAD_END) && conn.read(&mut byte).is_ok_and(|n| n == 1) {
            head.push(byte[0]);
        }
        let reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        conn.write_all(reply.as_bytes()).ok();
    });
    format!("http://{addr}")
}

/// One JSON-RPC request line.
fn request(id: u32, method: &str, params: serde_json::Value) -> String {
    let msg = serde_json::json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
    format!("{msg}\n")
}

/// A syntactically INVALID JSON line (parse error) must, per JSON-RPC 2.0,
/// produce a response `{"jsonrpc":"2.0","id":null,"error":{"code":-32700,...}}`.
#[test]
fn malformed_json_line_gets_parse_error_response() {
    // One broken line, followed by one well-formed request so we can prove
    // the process is still alive and responsive afterwards.
    let input = "{this is not valid json\n\
                  {\"jsonrpc\":\"2.0\",\"id\":42,\"method\":\"tools/list\",\"params\":{}}\n";

    let lines = run_mcp(input);

    // FIXED: the malformed line now gets its own -32700 parse-error
    // response, followed by the normal response to the valid request.
    assert_eq!(
        lines.len(),
        2,
        "expected two responses: a parse-error for the malformed line and \
         a normal response for the valid request; got {:?}",
        lines
    );

    let parse_err: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(parse_err["id"], serde_json::Value::Null);
    assert_eq!(parse_err["error"]["code"], -32700);

    let resp: serde_json::Value = serde_json::from_str(&lines[1]).unwrap();
    assert_eq!(resp["id"], 42);
}

/// A JSON-RPC 2.0 *batch* request (a top-level JSON array of request
/// objects) is syntactically valid and each element carries a real `id`
/// that a client will block on. The server previously keyed
/// response-vs-notification dispatch off `msg.get("id")`, which returns
/// `None` for a top-level array (arrays have no `"id"` key), so the whole
/// batch was misclassified as a notification and silently discarded.
/// Batching is explicitly not supported, so the server now returns a
/// diagnostic error instead of silence.
#[test]
fn batch_request_with_real_id_gets_invalid_request_error() {
    let input = "[{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\",\"params\":{}}]\n";

    let lines = run_mcp(input);

    // FIXED: batch requests now get a real -32600 error response instead
    // of being silently dropped.
    assert_eq!(
        lines.len(),
        1,
        "expected exactly one error response for the batch request; got {:?}",
        lines
    );
    let resp: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(resp["id"], serde_json::Value::Null);
    assert_eq!(resp["error"]["code"], -32600);
}

/// FIXED: `ping`, which MCP requires a server to answer with an empty
/// result, got "Method not found".
#[test]
fn ping_gets_an_empty_result() {
    let lines = run_mcp("{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"ping\"}\n");
    assert_eq!(lines.len(), 1, "{lines:?}");
    let resp: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(resp["id"], 7);
    assert_eq!(resp["result"], serde_json::json!({}));
}

/// FIXED: an unknown tool or bad arguments came back as a tool result, and a
/// misspelt `mode` silently ran as HTTP. MCP wants -32602 for both.
#[test]
fn invalid_tool_input_gets_invalid_params() {
    let calls = [
        r#"{"name":"nope","arguments":{}}"#,
        r#"{"name":"send_request","arguments":{"method":"GET","url":"http://127.0.0.1:9","mode":"GraphQL"}}"#,
        r#"{"name":"send_request","arguments":{"method":"BREW","url":"http://127.0.0.1:9"}}"#,
        r#"{"name":"send_request","arguments":{"url":"http://127.0.0.1:9"}}"#,
    ];
    let input: String = calls
        .iter()
        .enumerate()
        .map(|(id, params)| {
            format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"tools/call\",\"params\":{params}}}\n")
        })
        .collect();
    let lines = run_mcp(&input);
    assert_eq!(lines.len(), calls.len(), "{lines:?}");
    for line in &lines {
        let resp: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(resp["error"]["code"], -32602, "{line}");
    }
}

#[test]
fn initialize_answers_and_a_notification_does_not() {
    let input = format!(
        "{}{}{}",
        request(1, "initialize", serde_json::json!({})),
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
        request(2, "no/such/method", serde_json::json!({})),
    );
    let lines = run_mcp(&input);
    assert_eq!(lines.len(), 2, "{lines:?}");
    let init: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(init["id"], 1);
    assert!(init["result"]["protocolVersion"].is_string(), "{init}");
    let unknown: serde_json::Value = serde_json::from_str(&lines[1]).unwrap();
    assert_eq!(unknown["error"]["code"], -32601);
}

/// `send_request` runs the request and reports what its scripts changed,
/// removals included.
#[test]
fn send_request_returns_the_response_and_env_changes() {
    let url = serve_once(r#"{"ok":true}"#);
    let args = serde_json::json!({
        "method": "GET",
        "url": url,
        "post_script": "env.set('kept', '1'); env.remove('gone');",
    });
    let params = serde_json::json!({"name": "send_request", "arguments": args});
    let lines = run_mcp(&request(1, "tools/call", params));
    assert_eq!(lines.len(), 1, "{lines:?}");
    let resp: serde_json::Value = serde_json::from_str(&lines[0]).unwrap();
    assert_eq!(resp["result"]["isError"], serde_json::Value::Null, "{resp}");
    let text = resp["result"]["content"][0]["text"].as_str().unwrap();
    let result: serde_json::Value = serde_json::from_str(text).unwrap();
    assert_eq!(result["status"], 200);
    assert_eq!(result["body"], r#"{"ok":true}"#);
    assert_eq!(result["env_changes"], serde_json::json!([["kept", "1"]]));
    assert_eq!(result["env_removals"], serde_json::json!(["gone"]));
}
