//! The wait for the server to ack the Socket.IO CONNECT.

use std::sync::mpsc;

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::{Error as WsError, Message};

use super::sio::SioUiEvent;
use super::sio_codec::{parse_eio_type, parse_sio_header};
use super::sio_session::OPEN_TIMEOUT;
use super::ws::emit;

/// EIO PINGs answered while waiting for the ack before giving up.
const MAX_HANDSHAKE_PINGS: u8 = 5;

/// What one text frame means while waiting for the ack.
enum Step {
    /// The namespace is connected.
    Acked,
    /// An EIO PING carrying this probe, to answer with a PONG.
    Ping(String),
    /// The connect failed; the text says why.
    Failed(String),
}

/// The text of a CONNECT_ERROR: its `message`, else the raw data.
fn connect_error(data: &str) -> String {
    let msg = serde_json::from_str::<serde_json::Value>(data)
        .ok()
        .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(String::from))
        .unwrap_or_else(|| data.to_string());
    format!("Connect error: {}", msg)
}

/// Read one text frame received during the handshake.
fn step(text: &str) -> Step {
    match parse_eio_type(text) {
        Some(('4', sio)) => match parse_sio_header(sio) {
            Some((0, _, _, _)) => Step::Acked,
            Some((4, _, _, data)) => Step::Failed(connect_error(data)),
            _ => Step::Failed("Unexpected SIO packet during connect".into()),
        },
        Some(('2', probe)) => Step::Ping(probe.to_string()),
        _ => Step::Failed("Unexpected EIO packet during connect".into()),
    }
}

/// Wait for the ack, answering pings, or say why it never came.
async fn wait_for_ack<W, R>(write: &mut W, read: &mut R) -> Result<(), String>
where
    W: futures_util::Sink<Message, Error = WsError> + Unpin,
    R: futures_util::Stream<Item = Result<Message, WsError>> + Unpin,
{
    let mut pings_handled = 0u8;
    loop {
        let Ok(Some(Ok(Message::Text(text)))) =
            tokio::time::timeout(OPEN_TIMEOUT, read.next()).await
        else {
            return Err("SIO CONNECT ack timeout".into());
        };
        match step(&text) {
            Step::Acked => return Ok(()),
            Step::Failed(e) => return Err(e),
            // The CONNECT already went out; resending it after a ping
            // would open a second socket for the namespace.
            Step::Ping(probe) => {
                pings_handled += 1;
                if pings_handled > MAX_HANDSHAKE_PINGS {
                    return Err("Too many EIO pings during connect".into());
                }
                let pong = format!("3{}", probe);
                if write.send(Message::Text(pong.into())).await.is_err() {
                    return Err("Write error during connect".into());
                }
            }
        }
    }
}

/// Wait for the SIO CONNECT ack. Returns true on success; on failure the
/// reason goes to the UI as an error and the result is false.
/// Some servers send EIO PINGs before the SIO CONNECT ack; up to
/// [`MAX_HANDSHAKE_PINGS`] are answered while waiting.
pub(super) async fn await_sio_connect_ack<W, R>(
    write: &mut W,
    read: &mut R,
    event_tx: &mpsc::Sender<SioUiEvent>,
) -> bool
where
    W: futures_util::Sink<Message, Error = WsError> + Unpin,
    R: futures_util::Stream<Item = Result<Message, WsError>> + Unpin,
{
    match wait_for_ack(write, read).await {
        Ok(()) => true,
        Err(e) => {
            emit(event_tx, SioUiEvent::Error(e));
            false
        }
    }
}
