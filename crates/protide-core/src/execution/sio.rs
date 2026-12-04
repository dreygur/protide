//! Socket.IO sessions: the public types the UI holds, and the executor
//! that opens a session on its own thread.

use std::sync::mpsc;

use super::sio_session::run_connection;
use super::ws::emit;

/// Which way a Socket.IO event went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SioDirection {
    /// From this app to the server.
    Sent,
    /// From the server to this app.
    Received,
}

/// A single Socket.IO event stored in the ring buffer.
#[derive(Debug, Clone)]
pub struct SioEvent {
    /// Which way the event went.
    pub direction: SioDirection,
    /// The namespace it belongs to, such as `/` or `/admin`.
    pub namespace: String,
    /// The event name, the first element of the event array.
    pub event_name: String,
    /// The arguments as JSON.
    pub payload: String,
    /// The ack id the event asked for, or answers.
    pub ack_id: Option<u32>,
    /// True if this entry is an ACK response rather than a regular event.
    pub is_ack: bool,
    /// When the event was sent or read.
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
    Connected { namespace: String },
    /// One namespace left while the socket stays open.
    NamespaceDisconnected { namespace: String },
    /// An event or ack, sent or received, for the log.
    Event(SioEvent),
    /// The socket closed normally; always the last event.
    Disconnected,
    /// The session failed, or never opened; always the last event.
    Error(String),
}

/// Commands sent from the UI into the running session.
pub enum SioCommand {
    /// Emit `event_name` with `payload` (JSON arguments) on `namespace`,
    /// asking for an ack when `ack_id` is set.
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
    /// Close the socket and end the session.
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

/// Thin session handle returned by `TungsteniteSocketIoExecutor::connect`.
pub struct SioHandle {
    /// Commands into the session; dropping it ends the session.
    pub cmd_tx: mpsc::Sender<SioCommand>,
    /// Events out of the session, ending with `Disconnected` or `Error`.
    pub event_rx: mpsc::Receiver<SioUiEvent>,
}

/// Parameters for opening a Socket.IO connection.
pub struct SioConnectionParams {
    /// Server URL; `http`, `https`, `ws` and `wss` all work.
    pub url: String,
    /// The namespace connected first, which owns the socket.
    pub namespace: String,
    /// Sent on the WebSocket upgrade request.
    pub headers: Vec<(String, String)>,
    /// JSON object sent with every CONNECT; `None` sends no auth.
    pub auth: Option<String>,
}

/// Socket.IO executor backed by `tokio-tungstenite`.
pub struct TungsteniteSocketIoExecutor;

impl TungsteniteSocketIoExecutor {
    /// Open a connection. Returns at once; the session runs on its own thread.
    pub fn connect(params: SioConnectionParams) -> SioHandle {
        let (cmd_tx, cmd_rx) = mpsc::channel::<SioCommand>();
        let (event_tx, event_rx) = mpsc::channel::<SioUiEvent>();

        let fail_tx = event_tx.clone();
        super::ws::spawn_session(
            move || run_connection(params, cmd_rx, event_tx),
            move |e| {
                let msg = format!("Failed to start Socket.IO runtime: {e}");
                emit(&fail_tx, SioUiEvent::Error(msg));
            },
        );
        SioHandle { cmd_tx, event_rx }
    }
}

#[cfg(test)]
mod tests {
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
}
