//! WebSocket sessions: each runs on its own thread and talks to the UI
//! through channels.

use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::handshake::client::Request;
use tokio_tungstenite::tungstenite::http::{HeaderName, HeaderValue};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

use crate::scripting::context::{ResponseData as ScriptResponseData, ScriptContext};
use crate::scripting::{ScriptEngine, ScriptOutcome};

/// Cap on opening the connection.
pub(super) const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
/// How long one socket read waits before the loop checks UI commands again.
pub(super) const POLL_INTERVAL: Duration = Duration::from_millis(50);
/// Keepalive ping cadence, so routers and NATs do not drop an idle socket.
const PING_INTERVAL: Duration = Duration::from_secs(30);

/// Direction of a WebSocket message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WsDirection {
    /// From this app to the server.
    Sent,
    /// From the server to this app.
    Received,
}

/// A single WebSocket message, as the ring buffer stores it.
#[derive(Debug, Clone)]
pub struct WsMessage {
    /// Which way the message went.
    pub direction: WsDirection,
    /// The text, or a description of a binary frame.
    pub content: String,
    /// When the message was sent or read.
    pub timestamp: chrono::DateTime<chrono::Local>,
}

/// Events emitted by the executor to the UI event loop.
#[derive(Debug)]
pub enum WsEvent {
    /// The handshake finished; messages can flow.
    Connected,
    /// A message sent or received, for the log.
    Message {
        msg: WsMessage,
        /// Env var changes produced by the on message script (may be empty).
        env_changes: Vec<(String, String)>,
        /// Env vars the on message script removed; none is in `env_changes`.
        env_removals: Vec<String>,
    },
    /// The on message script failed on a message; the connection stays open.
    ScriptError(String),
    /// The session closed normally; always the last event.
    Disconnected,
    /// The session failed, or never opened; always the last event.
    Error(String),
}

/// Commands sent from the UI into the running session.
pub enum WsCommand {
    /// Send this text frame.
    Send(String),
    /// Close the connection and end the session.
    Disconnect,
}

/// Thin session handle returned by `TungsteniteExecutor::connect`.
/// The UI owns this; dropping `cmd_tx` is equivalent to sending `Disconnect`.
pub struct WsHandle {
    /// Commands into the session.
    pub cmd_tx: mpsc::Sender<WsCommand>,
    /// Events out of the session, ending with `Disconnected` or `Error`.
    pub event_rx: mpsc::Receiver<WsEvent>,
}

/// Parameters for opening a WebSocket connection.
pub struct WsConnectionParams {
    /// `ws://` or `wss://` URL, variables already substituted.
    pub url: String,
    /// Headers sent with the upgrade request.
    pub headers: Vec<(String, String)>,
    /// Optional JS script run on every received message. In it,
    /// `response.body` is the message and `env.set()` / `env.get()` work as
    /// in any script.
    pub on_message_script: String,
    /// Variables the script starts from; its changes carry to the next
    /// message.
    pub env_vars: HashMap<String, String>,
}

/// Send `event` to the UI. A closed channel means the UI already dropped
/// the session, which ends it anyway, so that is logged, not failed.
pub(super) fn emit<T>(tx: &mpsc::Sender<T>, event: T) {
    if tx.send(event).is_err() {
        tracing::debug!("session event dropped: the UI stopped listening");
    }
}

/// Run `session` to the end on its own thread and tokio runtime, since no
/// session future may run on the UI executor. `fail` reports a runtime
/// that cannot start.
pub(super) fn spawn_session<F: std::future::Future<Output = ()>>(
    session: impl FnOnce() -> F + Send + 'static,
    fail: impl FnOnce(std::io::Error) + Send + 'static,
) {
    std::thread::spawn(move || match tokio::runtime::Runtime::new() {
        Ok(rt) => rt.block_on(session()),
        Err(e) => fail(e),
    });
}

/// Production WebSocket executor backed by `tokio-tungstenite`.
pub struct TungsteniteExecutor;

impl TungsteniteExecutor {
    /// Open a connection. Returns at once; the session runs on its own thread.
    pub fn connect(params: WsConnectionParams) -> WsHandle {
        let (cmd_tx, cmd_rx) = mpsc::channel::<WsCommand>();
        let (event_tx, event_rx) = mpsc::channel::<WsEvent>();

        let fail_tx = event_tx.clone();
        spawn_session(
            move || run_connection(params, cmd_rx, event_tx),
            move |e| {
                let msg = format!("Failed to start WebSocket runtime: {e}");
                emit(&fail_tx, WsEvent::Error(msg));
            },
        );
        WsHandle { cmd_tx, event_rx }
    }
}

/// The upgrade request for `url`, carrying the user's headers. A header the
/// user sets replaces the one tungstenite would have sent.
pub(super) fn upgrade_request(url: &str, headers: &[(String, String)]) -> Result<Request, String> {
    let mut request = url
        .into_client_request()
        .map_err(|e| format!("Invalid URL: {e}"))?;
    for (key, value) in headers {
        let name = HeaderName::from_bytes(key.as_bytes())
            .map_err(|_| format!("Invalid header name: {key:?}"))?;
        let value =
            HeaderValue::from_str(value).map_err(|_| format!("Invalid value for header {key}"))?;
        request.headers_mut().insert(name, value);
    }
    Ok(request)
}

/// How a binary frame shows in the text log: its size and base64 bytes.
pub(super) fn describe_binary(data: &[u8]) -> String {
    format!(
        "Binary frame, {} bytes, base64: {}",
        data.len(),
        STANDARD.encode(data)
    )
}

/// `e` worded for the user: a failed DNS lookup, which each platform words
/// differently, becomes one plain hint; anything else passes through.
fn friendly_ws_error(e: &tokio_tungstenite::tungstenite::Error) -> String {
    let msg = e.to_string().to_lowercase();
    if msg.contains("failed to lookup")
        || msg.contains("no such host")
        || msg.contains("nodename nor servname")
        || msg.contains("name or service not known")
        || msg.contains("could not resolve")
    {
        "Unable to resolve host. Check your internet connection.".to_string()
    } else {
        e.to_string()
    }
}

/// Run the on message script against `env`, which carries every earlier
/// message's changes, and fold this script's changes into it. Returns the
/// outcome, whose changes and removals the UI persists.
fn run_message_script(
    script: &str,
    env: &mut HashMap<String, String>,
    message_content: &str,
) -> Result<ScriptOutcome, String> {
    let engine = ScriptEngine::new();
    let resp = ScriptResponseData::new(0, "ws_message", message_content.to_string());
    let mut ctx = ScriptContext::new().with_env(env.clone());
    ctx.set_response(resp);
    let outcome = engine
        .run_post_script(script, &mut ctx)
        .map_err(|e| e.to_string())?;
    outcome.apply_env(env);
    Ok(outcome)
}

/// Why the session loop ended.
enum End {
    /// Either side closed the connection.
    Closed,
    /// The connection failed; the text says why.
    Failed(String),
}

/// One message for the log.
fn message(direction: WsDirection, content: String) -> WsMessage {
    WsMessage {
        direction,
        content,
        timestamp: chrono::Local::now(),
    }
}

/// Drain UI commands and poll the socket until either side ends it.
async fn run_session(
    ws_stream: WebSocketStream<MaybeTlsStream<TcpStream>>,
    params: &WsConnectionParams,
    cmd_rx: &mpsc::Receiver<WsCommand>,
    event_tx: &mpsc::Sender<WsEvent>,
) -> End {
    let (mut write, mut read) = ws_stream.split();
    let mut env = params.env_vars.clone();
    let mut last_ping = Instant::now();

    loop {
        if last_ping.elapsed() >= PING_INTERVAL {
            if let Err(e) = write.send(Message::Ping(Vec::new().into())).await {
                return End::Failed(friendly_ws_error(&e));
            }
            last_ping = Instant::now();
        }

        match cmd_rx.try_recv() {
            Ok(WsCommand::Send(text)) => {
                if let Err(e) = write.send(Message::Text(text.clone().into())).await {
                    return End::Failed(friendly_ws_error(&e));
                }
                emit(
                    event_tx,
                    WsEvent::Message {
                        msg: message(WsDirection::Sent, text),
                        env_changes: vec![],
                        env_removals: vec![],
                    },
                );
            }
            Ok(WsCommand::Disconnect) | Err(mpsc::TryRecvError::Disconnected) => {
                // The close handshake is a courtesy to the server; the
                // session ends either way.
                if let Err(e) = write.send(Message::Close(None)).await {
                    tracing::debug!("WebSocket close frame not sent: {e}");
                }
                return End::Closed;
            }
            Err(mpsc::TryRecvError::Empty) => {}
        }

        let received = match tokio::time::timeout(POLL_INTERVAL, read.next()).await {
            Err(_elapsed) => continue,
            Ok(None) | Ok(Some(Ok(Message::Close(_)))) => return End::Closed,
            Ok(Some(Err(e))) => return End::Failed(friendly_ws_error(&e)),
            Ok(Some(Ok(Message::Ping(data)))) => {
                if let Err(e) = write.send(Message::Pong(data)).await {
                    return End::Failed(friendly_ws_error(&e));
                }
                continue;
            }
            Ok(Some(Ok(Message::Text(text)))) => text.to_string(),
            Ok(Some(Ok(Message::Binary(data)))) => describe_binary(&data),
            Ok(Some(Ok(_))) => continue,
        };
        let outcome = if params.on_message_script.trim().is_empty() {
            Ok(ScriptOutcome::default())
        } else {
            run_message_script(&params.on_message_script, &mut env, &received)
        };
        let outcome = outcome.unwrap_or_else(|e| {
            emit(event_tx, WsEvent::ScriptError(e));
            ScriptOutcome::default()
        });
        emit(
            event_tx,
            WsEvent::Message {
                msg: message(WsDirection::Received, received),
                env_changes: outcome.env_changes,
                env_removals: outcome.env_removals,
            },
        );
    }
}

/// Connect, then run the session. The UI going away ends the session, so
/// every event send only logs a closed channel.
async fn run_connection(
    params: WsConnectionParams,
    cmd_rx: mpsc::Receiver<WsCommand>,
    event_tx: mpsc::Sender<WsEvent>,
) {
    super::tls::install_crypto_provider();
    let request = match upgrade_request(&params.url, &params.headers) {
        Ok(request) => request,
        Err(e) => return emit(&event_tx, WsEvent::Error(e)),
    };
    let ws_stream = match tokio::time::timeout(CONNECT_TIMEOUT, connect_async(request)).await {
        Err(_elapsed) => {
            let msg = format!("Connection timed out after {}s", CONNECT_TIMEOUT.as_secs());
            return emit(&event_tx, WsEvent::Error(msg));
        }
        Ok(Err(e)) => return emit(&event_tx, WsEvent::Error(friendly_ws_error(&e))),
        Ok(Ok((ws_stream, _))) => ws_stream,
    };
    emit(&event_tx, WsEvent::Connected);

    let end = match run_session(ws_stream, &params, &cmd_rx, &event_tx).await {
        End::Closed => WsEvent::Disconnected,
        End::Failed(e) => WsEvent::Error(e),
    };
    emit(&event_tx, end);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::execution::mock_ws_server::MockWsServer;
    use tokio_tungstenite::tungstenite::Message;

    /// Nothing here may touch the network: every URL below is rejected by the
    /// client before a socket is opened.
    fn connect_and_take_first_event(url: &str) -> WsEvent {
        let handle = TungsteniteExecutor::connect(WsConnectionParams {
            url: url.to_string(),
            headers: Vec::new(),
            on_message_script: String::new(),
            env_vars: HashMap::new(),
        });
        handle
            .event_rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("executor must report an event, not hang")
    }

    /// A malformed or non-WebSocket URL must surface as an `Error` event.
    /// Reporting nothing would leave the UI stuck on "connecting" forever.
    #[test]
    fn connect_reports_error_for_unusable_url() {
        for url in ["", "not a url", "http://example.invalid/", "ws://"] {
            match connect_and_take_first_event(url) {
                WsEvent::Error(msg) => assert!(!msg.is_empty(), "empty error for {url:?}"),
                other => panic!("expected Error for {url:?}, got {other:?}"),
            }
        }
    }

    /// REGRESSION: with `full-sync`, libp2p enables rustls' `aws-lc-rs` beside
    /// the `ring` the HTTP stack uses, so rustls cannot pick a provider on its
    /// own and every `wss://` connect panicked its thread. The UI only saw
    /// the channel close and showed "disconnected" with no reason.
    #[test]
    fn a_failed_tls_handshake_is_reported_not_panicked() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || drop(listener.accept()));
        match connect_and_take_first_event(&format!("wss://127.0.0.1:{port}")) {
            WsEvent::Error(msg) => assert!(!msg.is_empty()),
            other => panic!("expected Error, got {other:?}"),
        }
    }

    /// Dropping the handle (and with it `cmd_tx`) must end the session,
    /// closing the socket, rather than leaking it.
    #[test]
    fn dropping_the_handle_closes_the_session() {
        let server = MockWsServer::spawn(Vec::new());
        drop(connect_to(&server, Vec::new(), ""));
        assert_closed(&server);
    }

    #[test]
    fn a_sent_message_reaches_the_server_and_is_logged() {
        let server = MockWsServer::spawn(Vec::new());
        let handle = connect_to(&server, Vec::new(), "");
        handle
            .cmd_tx
            .send(WsCommand::Send("hi".to_string()))
            .expect("session alive");
        match next(&handle) {
            WsEvent::Message { msg, .. } => {
                assert_eq!(msg.direction, WsDirection::Sent);
                assert_eq!(msg.content, "hi");
            }
            other => panic!("expected the sent message, got {other:?}"),
        }
        drop(handle);
        assert_closed(&server);
        assert_eq!(server.recording().texts, ["hi"]);
    }

    /// Wait, bounded, for the server to record a Close frame.
    fn assert_closed(server: &MockWsServer) {
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !server.recording().closed && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(
            server.recording().closed,
            "no Close frame reached the server"
        );
    }

    fn connect_to(server: &MockWsServer, headers: Vec<(String, String)>, script: &str) -> WsHandle {
        let handle = TungsteniteExecutor::connect(WsConnectionParams {
            url: server.url(),
            headers,
            on_message_script: script.to_string(),
            env_vars: HashMap::new(),
        });
        match next(&handle) {
            WsEvent::Connected => handle,
            other => panic!("expected Connected, got {other:?}"),
        }
    }

    fn next(handle: &WsHandle) -> WsEvent {
        handle
            .event_rx
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("no WebSocket event before the timeout")
    }

    fn next_message(handle: &WsHandle) -> (WsMessage, Vec<(String, String)>) {
        match next(handle) {
            WsEvent::Message {
                msg, env_changes, ..
            } => (msg, env_changes),
            other => panic!("expected Message, got {other:?}"),
        }
    }

    /// REGRESSION: the headers the UI built never reached the upgrade.
    #[test]
    fn connect_sends_configured_headers() {
        let server = MockWsServer::spawn(Vec::new());
        let header = ("X-Token".to_string(), "abc123".to_string());
        let _handle = connect_to(&server, vec![header], "");
        assert_eq!(server.recording().header("X-Token"), Some("abc123"));
    }

    /// REGRESSION: every message's script started from the env the
    /// connection opened with, so changes never carried to the next one.
    #[test]
    fn message_script_env_carries_to_the_next_message() {
        let frames = vec![Message::Text("a".into()), Message::Text("b".into())];
        let server = MockWsServer::spawn(frames);
        let script = "env.set('n', String(Number(env.get('n') ?? 0) + 1));";
        let handle = connect_to(&server, Vec::new(), script);
        next_message(&handle);
        let (_, changes) = next_message(&handle);
        assert_eq!(changes, vec![("n".to_string(), "2".to_string())]);
    }

    /// REGRESSION: binary frames were dropped, so the log stayed silent.
    #[test]
    fn a_binary_frame_is_logged() {
        let server = MockWsServer::spawn(vec![Message::Binary(vec![0, 255].into())]);
        let handle = connect_to(&server, Vec::new(), "");
        let (msg, _) = next_message(&handle);
        assert_eq!(msg.direction, WsDirection::Received);
        assert!(msg.content.contains("AP8="), "{}", msg.content);
    }

    /// REGRESSION: a connection that died showed "Disconnected" with no
    /// reason.
    #[test]
    fn a_dropped_connection_reports_its_cause() {
        let server = MockWsServer::spawn_dropping(Vec::new());
        let handle = connect_to(&server, Vec::new(), "");
        match next(&handle) {
            WsEvent::Error(msg) => assert!(!msg.is_empty()),
            other => panic!("expected Error, got {other:?}"),
        }
    }

    /// REGRESSION: Disconnect dropped the socket without a Close frame.
    #[test]
    fn disconnect_sends_a_close_frame() {
        let server = MockWsServer::spawn(Vec::new());
        let handle = connect_to(&server, Vec::new(), "");
        handle
            .cmd_tx
            .send(WsCommand::Disconnect)
            .expect("session alive");
        assert!(matches!(next(&handle), WsEvent::Disconnected));
        assert_closed(&server);
    }

    fn io_ws_error(message: &str) -> tokio_tungstenite::tungstenite::Error {
        tokio_tungstenite::tungstenite::Error::Io(std::io::Error::other(message.to_string()))
    }

    #[test]
    fn dns_failures_get_an_actionable_message() {
        for raw in [
            "failed to lookup address information: nodename nor servname provided",
            "Name or service not known",
            "Could not resolve host",
        ] {
            assert_eq!(
                friendly_ws_error(&io_ws_error(raw)),
                "Unable to resolve host. Check your internet connection.",
                "input: {raw}"
            );
        }
    }

    /// Any other error must be passed through verbatim - swallowing the
    /// detail would leave the user with nothing to debug.
    #[test]
    fn other_errors_are_passed_through_verbatim() {
        let err = io_ws_error("connection reset by peer");
        assert_eq!(friendly_ws_error(&err), err.to_string());
    }

    #[test]
    fn message_script_sees_body_and_returns_env_changes_and_removals() {
        let mut env = HashMap::from([("gone".to_string(), "x".to_string())]);
        let outcome = run_message_script(
            "env.set('last', JSON.parse(response.body).id); env.remove('gone');",
            &mut env,
            r#"{"id":"42"}"#,
        )
        .expect("the script runs");
        assert_eq!(
            outcome.env_changes,
            vec![("last".to_string(), "42".to_string())]
        );
        assert_eq!(outcome.env_removals, vec!["gone".to_string()]);
        assert!(!env.contains_key("gone"));
    }

    /// A broken script never kills the connection, and its error is
    /// returned for the UI to show.
    #[test]
    fn broken_message_script_reports_its_error() {
        assert!(run_message_script("this is not ( valid js", &mut HashMap::new(), "{}").is_err());
        let thrown = run_message_script("throw new Error('boom');", &mut HashMap::new(), "{}");
        assert!(thrown.is_err_and(|e| e.contains("boom")));
    }
}
