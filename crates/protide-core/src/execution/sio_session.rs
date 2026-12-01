//! The connection task behind `TungsteniteSocketIoExecutor`: handshake,
//! then one loop that drains UI commands and polls the socket.

use std::sync::mpsc;
use std::time::Duration;

use futures_util::stream::SplitSink;
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::handshake::client::Request;
use tokio_tungstenite::tungstenite::http::{HeaderName, HeaderValue};
use tokio_tungstenite::tungstenite::{Message, Utf8Bytes};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

use super::sio::{SioCommand, SioConnectionParams, SioDirection, SioEvent, SioUiEvent};
use super::sio_codec::*;
use super::sio_handshake::await_sio_connect_ack;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const OPEN_TIMEOUT: Duration = Duration::from_secs(10);
/// Same cadence as the WebSocket executor.
const POLL_INTERVAL: Duration = Duration::from_millis(50);
const SIO_CONNECT: u8 = 0;
const SIO_DISCONNECT: u8 = 1;
const SIO_EVENT: u8 = 2;
const SIO_ACK: u8 = 3;
const SIO_CONNECT_ERROR: u8 = 4;

type WsWrite = SplitSink<WebSocketStream<MaybeTlsStream<TcpStream>>, Message>;

/// Whether the main loop keeps running after a command or packet.
enum Flow {
    Continue,
    Stop,
}

/// The upgrade request for `url`, carrying the user's headers. A header the
/// user sets replaces the one tungstenite would have sent.
fn build_request(url: &str, headers: &[(String, String)]) -> Result<Request, String> {
    let mut request = build_ws_url(url)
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

async fn send_text(write: &mut WsWrite, text: String) -> Flow {
    match write.send(Message::Text(Utf8Bytes::from(text))).await {
        Ok(()) => Flow::Continue,
        Err(_) => Flow::Stop,
    }
}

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
            let sio = encode_sio_event(&namespace, &event_name, &payload, ack_id);
            if let Flow::Stop = send_text(write, format!("4{sio}")).await {
                return Flow::Stop;
            }
            let _ = event_tx.send(SioUiEvent::Event(SioEvent {
                direction: SioDirection::Sent,
                ..received(namespace, event_name, payload, ack_id)
            }));
            Flow::Continue
        }
        SioCommand::ConnectNamespace(ns) => {
            let ns = normalize_namespace(&ns);
            send_text(write, format!("4{}", encode_sio_connect(&ns, auth))).await
        }
        SioCommand::DisconnectNamespace(ns) => {
            let ns = normalize_namespace(&ns);
            if ns == main_ns {
                return Flow::Stop;
            }
            let flow = send_text(write, format!("4{}", encode_sio_disconnect(&ns))).await;
            let _ = event_tx.send(SioUiEvent::NamespaceDisconnected { namespace: ns });
            flow
        }
        SioCommand::Disconnect => Flow::Stop,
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
    let _ = event_tx.send(ui_event);
    Flow::Continue
}

pub(super) async fn run_connection(
    params: SioConnectionParams,
    cmd_rx: mpsc::Receiver<SioCommand>,
    event_tx: mpsc::Sender<SioUiEvent>,
) {
    super::tls::install_crypto_provider();
    let fail = |msg: String| {
        let _ = event_tx.send(SioUiEvent::Error(msg));
    };

    let auth = match parse_auth(params.auth.as_deref()) {
        Ok(auth) => auth,
        Err(e) => return fail(e),
    };
    let request = match build_request(&params.url, &params.headers) {
        Ok(request) => request,
        Err(e) => return fail(e),
    };
    let (mut write, mut read) =
        match tokio::time::timeout(CONNECT_TIMEOUT, connect_async(request)).await {
            Err(_elapsed) => return fail("Connection timed out after 15s".into()),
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

    let main_ns = params.namespace;
    let connect_pkt = format!("4{}", encode_sio_connect(&main_ns, auth.as_ref()));
    if let Flow::Stop = send_text(&mut write, connect_pkt.clone()).await {
        return fail("Failed to send SIO CONNECT".into());
    }
    if !await_sio_connect_ack(&mut write, &mut read, &connect_pkt, &event_tx).await {
        return;
    }
    let _ = event_tx.send(SioUiEvent::Connected {
        namespace: main_ns.clone(),
    });

    loop {
        let flow = match cmd_rx.try_recv() {
            Ok(cmd) => run_command(cmd, &mut write, &main_ns, auth.as_ref(), &event_tx).await,
            Err(mpsc::TryRecvError::Disconnected) => Flow::Stop,
            Err(mpsc::TryRecvError::Empty) => Flow::Continue,
        };
        if let Flow::Stop = flow {
            break;
        }

        let flow = match tokio::time::timeout(POLL_INTERVAL, read.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => match parse_eio_type(&text) {
                // EIO PING -> PONG keeps the connection alive
                Some(('2', probe)) => send_text(&mut write, format!("3{probe}")).await,
                Some(('4', sio)) => handle_packet(sio, &main_ns, &event_tx),
                Some(('1', _)) | None => Flow::Stop,
                _ => Flow::Continue,
            },
            Ok(Some(Ok(Message::Close(_)))) | Ok(None) | Ok(Some(Err(_))) => Flow::Stop,
            // binary, ping, pong, or the poll interval elapsed
            Ok(Some(Ok(_))) | Err(_) => Flow::Continue,
        };
        if let Flow::Stop = flow {
            break;
        }
    }

    let _ = event_tx.send(SioUiEvent::Disconnected);
}
