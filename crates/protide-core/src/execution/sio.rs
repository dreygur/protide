use std::collections::VecDeque;
use std::sync::mpsc;

use super::sio_session::run_connection;

// ── Public types ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SioDirection {
    Sent,
    Received,
}

/// A single Socket.IO event stored in the ring buffer.
#[derive(Debug, Clone)]
pub struct SioEvent {
    pub direction: SioDirection,
    pub namespace: String,
    pub event_name: String,
    pub payload: String,
    pub ack_id: Option<u32>,
    /// True if this entry is an ACK response rather than a regular event.
    pub is_ack: bool,
    pub timestamp: chrono::DateTime<chrono::Local>,
}

impl SioEvent {
    /// Whether the event log filter `filter` shows this event: a case
    /// insensitive substring of the event name or namespace. Blank shows all.
    pub fn matches(&self, filter: &str) -> bool {
        let needle = filter.trim().to_lowercase();
        needle.is_empty()
            || self.event_name.to_lowercase().contains(&needle)
            || self.namespace.to_lowercase().contains(&needle)
    }
}

/// Events emitted by the executor to the UI event loop.
#[derive(Debug)]
pub enum SioUiEvent {
    /// The server acked a CONNECT, for the first namespace or a later one.
    Connected {
        namespace: String,
    },
    /// One namespace left while the socket stays open.
    NamespaceDisconnected {
        namespace: String,
    },
    Event(SioEvent),
    Disconnected,
    Error(String),
}

/// Commands sent from the UI into the running session.
pub enum SioCommand {
    Emit {
        namespace: String,
        event_name: String,
        payload: String,
        ack_id: Option<u32>,
    },
    /// CONNECT one more namespace on the open socket, with the same auth.
    ConnectNamespace(String),
    /// DISCONNECT one namespace. The connection's own namespace closes the socket.
    DisconnectNamespace(String),
    Disconnect,
}

impl SioCommand {
    /// Emit `event_name` with `room` as its one string argument, the shape
    /// of the usual join and leave handlers.
    pub fn room(namespace: &str, event_name: &str, room: &str) -> Self {
        SioCommand::Emit {
            namespace: namespace.to_string(),
            event_name: event_name.to_string(),
            payload: serde_json::Value::String(room.to_string()).to_string(),
            ack_id: None,
        }
    }
}

/// Thin session handle returned by `SocketIoExecutor::connect`.
pub struct SioHandle {
    pub cmd_tx: mpsc::Sender<SioCommand>,
    pub event_rx: mpsc::Receiver<SioUiEvent>,
}

/// Parameters for opening a Socket.IO connection.
pub struct SioConnectionParams {
    pub url: String,
    pub namespace: String,
    /// Sent on the WebSocket upgrade request.
    pub headers: Vec<(String, String)>,
    /// JSON object sent with every CONNECT; `None` sends no auth.
    pub auth: Option<String>,
}

// ── Ring buffer ───────────────────────────────────────────────────────────────

#[derive(Clone)]
pub struct SioRingBuffer {
    buf: VecDeque<SioEvent>,
    cap: usize,
}

impl SioRingBuffer {
    pub fn new(cap: usize) -> Self {
        Self {
            buf: VecDeque::with_capacity(cap),
            cap,
        }
    }

    pub fn push(&mut self, event: SioEvent) {
        if self.buf.len() >= self.cap {
            self.buf.pop_front();
        }
        self.buf.push_back(event);
    }

    pub fn clear(&mut self) {
        self.buf.clear();
    }
    pub fn is_empty(&self) -> bool {
        self.buf.is_empty()
    }
    pub fn len(&self) -> usize {
        self.buf.len()
    }
    pub fn iter(&self) -> impl Iterator<Item = &SioEvent> {
        self.buf.iter()
    }
    pub fn capacity(&self) -> usize {
        self.cap
    }
}

impl Default for SioRingBuffer {
    fn default() -> Self {
        Self::new(1_000)
    }
}

// ── Executor trait ────────────────────────────────────────────────────────────

pub trait SocketIoExecutor: 'static {
    fn connect(params: SioConnectionParams) -> SioHandle
    where
        Self: Sized;
}

// ── Production executor ───────────────────────────────────────────────────────

pub struct TungsteniteSocketIoExecutor;

impl SocketIoExecutor for TungsteniteSocketIoExecutor {
    fn connect(params: SioConnectionParams) -> SioHandle {
        let (cmd_tx, cmd_rx) = mpsc::channel::<SioCommand>();
        let (event_tx, event_rx) = mpsc::channel::<SioUiEvent>();

        std::thread::spawn(move || {
            let rt = match tokio::runtime::Runtime::new() {
                Ok(rt) => rt,
                Err(e) => {
                    let _ = event_tx.send(SioUiEvent::Error(format!(
                        "Failed to start Socket.IO runtime: {}",
                        e
                    )));
                    return;
                }
            };
            rt.block_on(run_connection(params, cmd_rx, event_tx));
        });

        SioHandle { cmd_tx, event_rx }
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::super::sio_codec::*;
    use super::*;

    fn event(namespace: &str, event_name: &str) -> SioEvent {
        SioEvent {
            direction: SioDirection::Received,
            namespace: namespace.into(),
            event_name: event_name.into(),
            payload: "null".into(),
            ack_id: None,
            is_ack: false,
            timestamp: chrono::Local::now(),
        }
    }

    #[test]
    fn filter_matches_event_name_or_namespace() {
        let e = event("/Admin", "chat:Message");
        for shown in ["", "  ", "chat", "MESSAGE", "admin", "/adm"] {
            assert!(e.matches(shown), "{shown:?} should match");
        }
        for hidden in ["kick", "/other", "payload"] {
            assert!(!e.matches(hidden), "{hidden:?} should not match");
        }
    }

    #[test]
    fn ring_buffer_evicts_oldest() {
        let mut rb = SioRingBuffer::new(3);
        for i in 0u8..5 {
            rb.push(SioEvent {
                direction: SioDirection::Received,
                namespace: "/".into(),
                event_name: "test".into(),
                payload: i.to_string(),
                ack_id: None,
                is_ack: false,
                timestamp: chrono::Local::now(),
            });
        }
        assert_eq!(rb.len(), 3);
        let payloads: Vec<&str> = rb.iter().map(|e| e.payload.as_str()).collect();
        assert_eq!(payloads, ["2", "3", "4"]);
    }

    #[test]
    fn build_ws_url_http() {
        assert_eq!(
            build_ws_url("http://localhost:3000"),
            "ws://localhost:3000/socket.io/?EIO=4&transport=websocket"
        );
    }

    #[test]
    fn build_ws_url_https() {
        assert_eq!(
            build_ws_url("https://example.com"),
            "wss://example.com/socket.io/?EIO=4&transport=websocket"
        );
    }

    #[test]
    fn build_ws_url_trailing_slash() {
        assert_eq!(
            build_ws_url("http://localhost:3000/"),
            "ws://localhost:3000/socket.io/?EIO=4&transport=websocket"
        );
    }

    #[test]
    fn encode_event_default_ns_no_ack() {
        assert_eq!(
            encode_sio_event("/", "chat", r#"{"msg":"hi"}"#, None),
            r#"2["chat",{"msg":"hi"}]"#
        );
    }

    #[test]
    fn encode_event_custom_ns_with_ack() {
        assert_eq!(
            encode_sio_event("/admin", "kick", r#""user1""#, Some(5)),
            r#"2/admin,5["kick","user1"]"#
        );
    }

    #[test]
    fn parse_event_array_with_payload() {
        let (name, payload) = parse_event_array(r#"["chat",{"msg":"hi"}]"#).unwrap();
        assert_eq!(name, "chat");
        assert_eq!(payload, r#"{"msg":"hi"}"#);
    }

    #[test]
    fn parse_event_array_no_payload() {
        let (name, payload) = parse_event_array(r#"["ping"]"#).unwrap();
        assert_eq!(name, "ping");
        assert_eq!(payload, "null");
    }

    #[test]
    fn parse_sio_header_default_ns_event() {
        let (ptype, ns, ack_id, data) = parse_sio_header(r#"2["chat","hi"]"#).unwrap();
        assert_eq!(ptype, 2);
        assert_eq!(ns, "/");
        assert_eq!(ack_id, None);
        assert_eq!(data, r#"["chat","hi"]"#);
    }

    #[test]
    fn parse_sio_header_custom_ns_with_ack() {
        let (ptype, ns, ack_id, data) = parse_sio_header(r#"2/admin,5["kick","user1"]"#).unwrap();
        assert_eq!(ptype, 2);
        assert_eq!(ns, "/admin");
        assert_eq!(ack_id, Some(5));
        assert_eq!(data, r#"["kick","user1"]"#);
    }
}
