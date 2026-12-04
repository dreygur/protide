//! Socket.IO client tests against the loopback [`SioTestServer`].

use std::time::Duration;

use super::sio::*;
use super::sio_test_server::SioTestServer;

const EVENT_TIMEOUT: Duration = Duration::from_secs(10);

fn params(server: &SioTestServer) -> SioConnectionParams {
    SioConnectionParams {
        url: server.url(),
        namespace: "/".to_string(),
        headers: Vec::new(),
        auth: None,
    }
}

fn next_event(handle: &SioHandle) -> SioUiEvent {
    handle
        .event_rx
        .recv_timeout(EVENT_TIMEOUT)
        .expect("no Socket.IO event before the timeout")
}

fn expect_connected(handle: &SioHandle) -> String {
    match next_event(handle) {
        SioUiEvent::Connected { namespace } => namespace,
        other => panic!("expected Connected, got {other:?}"),
    }
}

/// Next event log entry, skipping the echo of what we sent.
fn next_received(handle: &SioHandle) -> SioEvent {
    loop {
        match next_event(handle) {
            SioUiEvent::Event(e) if e.direction == SioDirection::Received => return e,
            SioUiEvent::Event(_) => {}
            other => panic!("expected a received event, got {other:?}"),
        }
    }
}

fn connect(params: SioConnectionParams) -> SioHandle {
    let handle = TungsteniteSocketIoExecutor::connect(params);
    expect_connected(&handle);
    handle
}

fn emit(handle: &SioHandle, namespace: &str, event_name: &str, payload: &str) {
    handle
        .cmd_tx
        .send(SioCommand::Emit {
            namespace: namespace.to_string(),
            event_name: event_name.to_string(),
            payload: payload.to_string(),
            ack_id: None,
        })
        .expect("session alive");
}

#[test]
fn handshake_sends_configured_headers() {
    let server = SioTestServer::spawn();
    let _handle = connect(SioConnectionParams {
        headers: vec![("X-Token".to_string(), "abc123".to_string())],
        ..params(&server)
    });

    assert_eq!(server.recording().header("X-Token"), Some("abc123"));
}

/// REGRESSION: the room was spliced between quotes unescaped, so a quote
/// or backslash in its name reached the server as a different room.
#[test]
fn room_names_reach_the_server_unchanged() {
    let server = SioTestServer::spawn();
    let handle = connect(params(&server));
    let room = r#"we"ird\b room"#;

    handle
        .cmd_tx
        .send(SioCommand::room("/", "join", room))
        .expect("session alive");
    next_received(&handle);

    let (ns, event) = server.recording().events.remove(0);
    assert_eq!(ns, "/");
    let args: serde_json::Value = serde_json::from_str(&event).expect("event array");
    assert_eq!(args, serde_json::json!(["join", room]));
}

#[test]
fn connect_carries_the_auth_object() {
    let server = SioTestServer::spawn();
    let _handle = connect(SioConnectionParams {
        namespace: "/admin".to_string(),
        auth: Some(r#" { "token": "t1" } "#.to_string()),
        ..params(&server)
    });

    assert_eq!(
        server.recording().connects,
        vec![("/admin".to_string(), r#"{"token":"t1"}"#.to_string())]
    );
}

/// REGRESSION: the main namespace was used as typed, so `admin` went out
/// as the malformed CONNECT `40admin,`; emits had the same flaw.
#[test]
fn a_namespace_without_its_slash_is_normalized() {
    let server = SioTestServer::spawn();
    let handle = connect(SioConnectionParams {
        namespace: " admin".to_string(),
        ..params(&server)
    });
    emit(&handle, "admin", "hello", "1");
    assert_eq!(next_received(&handle).namespace, "/admin");

    let rec = server.recording();
    assert_eq!(rec.connects[0].0, "/admin");
    assert_eq!(rec.events[0].0, "/admin");
}

#[test]
fn a_refused_connect_reports_the_reason() {
    let server = SioTestServer::spawn_refusing("denied");
    let handle = TungsteniteSocketIoExecutor::connect(params(&server));
    match next_event(&handle) {
        SioUiEvent::Error(msg) => assert!(msg.contains("denied"), "{msg}"),
        other => panic!("expected Error, got {other:?}"),
    }
}

/// REGRESSION: every EIO PING before the CONNECT ack resent the CONNECT,
/// so the server opened a second socket for the namespace.
#[test]
fn a_ping_before_the_ack_does_not_resend_connect() {
    let server = SioTestServer::spawn_pinging();
    let handle = connect(params(&server));
    emit(&handle, "/", "after", "1");
    next_received(&handle);
    assert_eq!(server.recording().connects.len(), 1);
}

/// REGRESSION: BINARY_EVENT packets and their attachments were ignored.
#[test]
fn a_binary_event_arrives_with_its_attachment() {
    use tokio_tungstenite::tungstenite::Message;
    let server = SioTestServer::spawn_sending(vec![
        Message::Text(r#"451-["file",{"_placeholder":true,"num":0}]"#.into()),
        Message::Binary(vec![1, 2].into()),
    ]);
    let handle = connect(params(&server));
    let event = next_received(&handle);
    assert_eq!(event.event_name, "file");
    assert!(event.payload.contains("AQI="), "{}", event.payload);
}

/// REGRESSION: Disconnect dropped the socket without a SIO DISCONNECT.
#[test]
fn disconnect_tells_the_server() {
    let server = SioTestServer::spawn();
    let handle = connect(params(&server));
    handle
        .cmd_tx
        .send(SioCommand::Disconnect)
        .expect("session alive");
    assert!(matches!(next_event(&handle), SioUiEvent::Disconnected));

    let deadline = std::time::Instant::now() + EVENT_TIMEOUT;
    while server.recording().disconnects.is_empty() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(server.recording().disconnects, vec!["/".to_string()]);
}

/// Extra namespaces share the socket: each is acked, takes emits, and can
/// leave while the first namespace keeps working.
#[test]
fn extra_namespace_connects_emits_and_disconnects() {
    let server = SioTestServer::spawn();
    let handle = connect(SioConnectionParams {
        auth: Some(r#"{"k":1}"#.to_string()),
        ..params(&server)
    });

    handle
        .cmd_tx
        .send(SioCommand::ConnectNamespace("chat".to_string()))
        .expect("session alive");
    assert_eq!(expect_connected(&handle), "/chat");

    emit(&handle, "/chat", "hello", "1");
    assert_eq!(next_received(&handle).namespace, "/chat");

    handle
        .cmd_tx
        .send(SioCommand::DisconnectNamespace("/chat".to_string()))
        .expect("session alive");
    match next_event(&handle) {
        SioUiEvent::NamespaceDisconnected { namespace } => assert_eq!(namespace, "/chat"),
        other => panic!("expected NamespaceDisconnected, got {other:?}"),
    }

    // Packets are handled in order, so this echo proves the DISCONNECT landed.
    emit(&handle, "/", "still", "2");
    assert_eq!(next_received(&handle).namespace, "/");

    let rec = server.recording();
    assert_eq!(rec.disconnects, vec!["/chat".to_string()]);
    assert_eq!(
        rec.connects[1],
        ("/chat".to_string(), r#"{"k":1}"#.to_string())
    );
}
