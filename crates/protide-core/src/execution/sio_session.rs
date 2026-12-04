//! The connection task behind `TungsteniteSocketIoExecutor`: handshake,
//! then one loop that drains UI commands and polls the socket.

use std::sync::mpsc;
use std::time::Duration;

use futures_util::stream::SplitSink;
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::{Message, Utf8Bytes};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

use super::sio::{SioCommand, SioConnectionParams, SioDirection, SioEvent, SioUiEvent};
use super::sio_codec::*;
use super::sio_handshake::await_sio_connect_ack;
use super::ws::{CONNECT_TIMEOUT, POLL_INTERVAL, emit, upgrade_request};

/// Cap on each wait of the handshake: the EIO OPEN, then the CONNECT ack.
pub(super) const OPEN_TIMEOUT: Duration = Duration::from_secs(10);
const SIO_CONNECT: u8 = 0;
const SIO_DISCONNECT: u8 = 1;
const SIO_EVENT: u8 = 2;
const SIO_ACK: u8 = 3;
const SIO_CONNECT_ERROR: u8 = 4;
const SIO_BINARY_ACK: u8 = 6;

type WsWrite = SplitSink<WebSocketStream<MaybeTlsStream<TcpStream>>, Message>;

/// Whether the main loop keeps running after a command or packet.
enum Flow {
    Continue,
    /// The server ended the session.
    Stop,
    /// The user ended the session: tell the server before closing.
    Leave,
    /// The connection failed; the text says why.
    Fail(String),
}

/// A BINARY_EVENT or BINARY_ACK waiting for its attachment frames.
struct PendingBinary {
    /// The packet without its attachment count, placeholders still in.
    packet: String,
    needed: usize,
    attachments: Vec<Vec<u8>>,
}

/// A received, non ack event for the log.
fn received(
    namespace: String,
    event_name: String,
    payload: String,
    ack_id: Option<u32>,
) -> SioEvent {
    SioEvent {
        direction: SioDirection::Received,
        namespace,
        event_name,
        payload,
        ack_id,
        is_ack: false,
        timestamp: chrono::Local::now(),
    }
}

/// Send one text frame; a failed write fails the session.
async fn send_text(write: &mut WsWrite, text: String) -> Flow {
    match write.send(Message::Text(Utf8Bytes::from(text))).await {
        Ok(()) => Flow::Continue,
        Err(e) => Flow::Fail(e.to_string()),
    }
}

/// Carry out one UI command. A sent event is logged only once the frame
/// went out.
async fn run_command(
    cmd: SioCommand,
    write: &mut WsWrite,
    main_ns: &str,
    auth: Option<&serde_json::Value>,
    event_tx: &mpsc::Sender<SioUiEvent>,
) -> Flow {
    match cmd {
        SioCommand::Emit {
            namespace,
            event_name,
            payload,
            ack_id,
        } => {
            let namespace = normalize_namespace(&namespace);
            let sio = encode_sio_event(&namespace, &event_name, &payload, ack_id);
            if let flow @ Flow::Fail(_) = send_text(write, format!("4{sio}")).await {
                return flow;
            }
            let sent = SioEvent {
                direction: SioDirection::Sent,
                ..received(namespace, event_name, payload, ack_id)
            };
            emit(event_tx, SioUiEvent::Event(sent));
            Flow::Continue
        }
        SioCommand::ConnectNamespace(ns) => {
            let ns = normalize_namespace(&ns);
            send_text(write, format!("4{}", encode_sio_connect(&ns, auth))).await
        }
        SioCommand::DisconnectNamespace(ns) => {
            let ns = normalize_namespace(&ns);
            if ns == main_ns {
                return Flow::Leave;
            }
            let flow = send_text(write, format!("4{}", encode_sio_disconnect(&ns))).await;
            emit(
                event_tx,
                SioUiEvent::NamespaceDisconnected { namespace: ns },
            );
            flow
        }
        SioCommand::Disconnect => Flow::Leave,
    }
}

/// Turn one inbound SIO packet into UI events.
fn handle_packet(sio: &str, main_ns: &str, event_tx: &mpsc::Sender<SioUiEvent>) -> Flow {
    let Some((ptype, ns, ack_id, data)) = parse_sio_header(sio) else {
        return Flow::Continue;
    };
    let ui_event = match ptype {
        SIO_CONNECT => SioUiEvent::Connected { namespace: ns },
        SIO_DISCONNECT if ns == main_ns => return Flow::Stop,
        SIO_DISCONNECT => SioUiEvent::NamespaceDisconnected { namespace: ns },
        SIO_CONNECT_ERROR => {
            SioUiEvent::Event(received(ns, "connect_error".into(), data.to_string(), None))
        }
        SIO_EVENT => match parse_event_array(data) {
            Some((name, payload)) => SioUiEvent::Event(received(ns, name, payload, ack_id)),
            None => return Flow::Continue,
        },
        SIO_ACK => {
            let name = ack_id.map_or_else(|| "ack".to_string(), |id| format!("ack#{id}"));
            SioUiEvent::Event(SioEvent {
                is_ack: true,
                ..received(ns, name, data.to_string(), ack_id)
            })
        }
        _ => return Flow::Continue,
    };
    emit(event_tx, ui_event);
    Flow::Continue
}

/// Start a binary packet, or show it at once when it has no attachments.
fn start_binary(
    count: usize,
    packet: String,
    main_ns: &str,
    event_tx: &mpsc::Sender<SioUiEvent>,
) -> Option<PendingBinary> {
    let pending = PendingBinary {
        packet,
        needed: count,
        attachments: Vec::new(),
    };
    finish_binary(pending, main_ns, event_tx)
}

/// Show `pending` once every attachment is in, as the plain EVENT or ACK
/// it stands for. Returns it while attachments are still missing.
fn finish_binary(
    pending: PendingBinary,
    main_ns: &str,
    event_tx: &mpsc::Sender<SioUiEvent>,
) -> Option<PendingBinary> {
    if pending.attachments.len() < pending.needed {
        return Some(pending);
    }
    let (ptype, ns, ack_id, data) = parse_sio_header(&pending.packet)?;
    let plain = if ptype == SIO_BINARY_ACK {
        SIO_ACK
    } else {
        SIO_EVENT
    };
    let ns_part = if ns == "/" {
        String::new()
    } else {
        format!("{ns},")
    };
    let ack_part = ack_id.map(|id| id.to_string()).unwrap_or_default();
    let data = fill_placeholders(data, &pending.attachments);
    handle_packet(
        &format!("{plain}{ns_part}{ack_part}{data}"),
        main_ns,
        event_tx,
    );
    None
}

/// Tell the server the user left, then close the socket. Both are a
/// courtesy: the session ends whether or not they reach it.
async fn leave(write: &mut WsWrite, main_ns: &str) {
    let goodbye = format!("4{}", encode_sio_disconnect(main_ns));
    if let Flow::Fail(e) = send_text(write, goodbye).await {
        tracing::debug!("Socket.IO DISCONNECT not sent: {e}");
    }
    if let Err(e) = write.send(Message::Close(None)).await {
        tracing::debug!("Socket.IO close frame not sent: {e}");
    }
}

/// Connect, handshake, then run the session until either side ends it.
/// Every outcome reaches the UI as events, ending with `Disconnected` or
/// `Error`.
pub(super) async fn run_connection(
    params: SioConnectionParams,
    cmd_rx: mpsc::Receiver<SioCommand>,
    event_tx: mpsc::Sender<SioUiEvent>,
) {
    super::tls::install_crypto_provider();
    let fail = |msg: String| emit(&event_tx, SioUiEvent::Error(msg));

    let auth = match parse_auth(params.auth.as_deref()) {
        Ok(auth) => auth,
        Err(e) => return fail(e),
    };
    let request = match upgrade_request(&build_ws_url(&params.url), &params.headers) {
        Ok(request) => request,
        Err(e) => return fail(e),
    };
    let (mut write, mut read) =
        match tokio::time::timeout(CONNECT_TIMEOUT, connect_async(request)).await {
            Err(_elapsed) => {
                return fail(format!(
                    "Connection timed out after {}s",
                    CONNECT_TIMEOUT.as_secs()
                ));
            }
            Ok(Err(e)) => return fail(format!("Connection failed: {}", e)),
            Ok(Ok((stream, _))) => stream.split(),
        };

    // Server sends "0{...json...}" immediately after the WebSocket upgrade.
    match tokio::time::timeout(OPEN_TIMEOUT, read.next()).await {
        Ok(Some(Ok(Message::Text(text)))) => {
            if !matches!(parse_eio_type(&text), Some(('0', _))) {
                return fail("Unexpected EIO handshake packet".into());
            }
        }
        _ => return fail("EIO OPEN timeout or error".into()),
    }

    let main_ns = normalize_namespace(&params.namespace);
    let connect_pkt = format!("4{}", encode_sio_connect(&main_ns, auth.as_ref()));
    if let Flow::Fail(e) = send_text(&mut write, connect_pkt).await {
        return fail(format!("Failed to send SIO CONNECT: {e}"));
    }
    if !await_sio_connect_ack(&mut write, &mut read, &event_tx).await {
        return;
    }
    emit(
        &event_tx,
        SioUiEvent::Connected {
            namespace: main_ns.clone(),
        },
    );

    let mut pending: Option<PendingBinary> = None;
    let flow = loop {
        let flow = match cmd_rx.try_recv() {
            Ok(cmd) => run_command(cmd, &mut write, &main_ns, auth.as_ref(), &event_tx).await,
            Err(mpsc::TryRecvError::Disconnected) => Flow::Leave,
            Err(mpsc::TryRecvError::Empty) => Flow::Continue,
        };
        if !matches!(flow, Flow::Continue) {
            break flow;
        }

        let flow = match tokio::time::timeout(POLL_INTERVAL, read.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => match parse_eio_type(&text) {
                // Answering each EIO PING with a PONG keeps the connection alive.
                Some(('2', probe)) => send_text(&mut write, format!("3{probe}")).await,
                Some(('4', sio)) => match split_attachments(sio) {
                    Some((count, packet)) => {
                        pending = start_binary(count, packet, &main_ns, &event_tx);
                        Flow::Continue
                    }
                    None => handle_packet(sio, &main_ns, &event_tx),
                },
                Some(('1', _)) | None => Flow::Stop,
                _ => Flow::Continue,
            },
            Ok(Some(Ok(Message::Binary(data)))) => {
                pending = pending.take().and_then(|mut p| {
                    p.attachments.push(data.to_vec());
                    finish_binary(p, &main_ns, &event_tx)
                });
                Flow::Continue
            }
            Ok(Some(Ok(Message::Close(_)))) | Ok(None) => Flow::Stop,
            Ok(Some(Err(e))) => Flow::Fail(e.to_string()),
            // ping, pong, or the poll interval elapsed
            Ok(Some(Ok(_))) | Err(_) => Flow::Continue,
        };
        if !matches!(flow, Flow::Continue) {
            break flow;
        }
    };

    let end = match flow {
        Flow::Fail(e) => SioUiEvent::Error(e),
        Flow::Leave => {
            leave(&mut write, &main_ns).await;
            SioUiEvent::Disconnected
        }
        Flow::Continue | Flow::Stop => SioUiEvent::Disconnected,
    };
    emit(&event_tx, end);
}
