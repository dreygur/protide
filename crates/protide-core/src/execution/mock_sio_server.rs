//! Test only loopback Engine.IO v4 / Socket.IO server.
//!
//! Serves one WebSocket client on 127.0.0.1 port 0. It completes the EIO
//! open, acks a CONNECT to any namespace, echoes every event back, and
//! records what it saw so tests can assert on the wire. Every wait is
//! capped by [`SOCKET_TIMEOUT`].

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{
    Callback, ErrorResponse, Request, Response,
};

use super::sio_codec::{parse_eio_type, parse_sio_header};

const SOCKET_TIMEOUT: Duration = Duration::from_secs(10);
const EIO_OPEN: &str = r#"0{"sid":"test","upgrades":[],"pingInterval":25000,"pingTimeout":20000,"maxPayload":1000000}"#;
const SIO_CONNECT: u8 = 0;
const SIO_DISCONNECT: u8 = 1;
const SIO_EVENT: u8 = 2;

/// What the server saw from its one client.
#[derive(Debug, Clone, Default)]
pub(crate) struct SioRecording {
    /// Headers of the WebSocket upgrade request.
    pub(crate) headers: Vec<(String, String)>,
    /// `(namespace, auth payload)` per CONNECT; the payload is empty without auth.
    pub(crate) connects: Vec<(String, String)>,
    /// `(namespace, event array)` per EVENT, the array exactly as sent.
    pub(crate) events: Vec<(String, String)>,
    pub(crate) disconnects: Vec<String>,
}

impl SioRecording {
    /// First upgrade header value for `name` (case insensitive).
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        super::mock_http_server::find_header(&self.headers, name)
    }
}

pub(crate) struct MockSioServer {
    base: String,
    recording: Arc<Mutex<SioRecording>>,
}

fn ns_prefix(ns: &str) -> String {
    if ns == "/" {
        String::new()
    } else {
        format!("{ns},")
    }
}

/// The reply to one SIO packet, or `None` when the packet needs no answer.
fn reply_to(sio: &str, rec: &Mutex<SioRecording>) -> Option<String> {
    let (ptype, ns, _, data) = parse_sio_header(sio)?;
    let mut rec = rec.lock().expect("recording lock");
    match ptype {
        SIO_CONNECT => {
            rec.connects.push((ns.clone(), data.to_string()));
            Some(format!(r#"40{}{{"sid":"s"}}"#, ns_prefix(&ns)))
        }
        SIO_DISCONNECT => {
            rec.disconnects.push(ns);
            None
        }
        SIO_EVENT => {
            rec.events.push((ns.clone(), data.to_string()));
            Some(format!("42{}{}", ns_prefix(&ns), data))
        }
        _ => None,
    }
}

/// Records the upgrade request headers. A type rather than a closure, as the
/// callback's error type is tungstenite's and the trait fixes its size.
struct MockHeaderRecorder(Arc<Mutex<SioRecording>>);

impl Callback for MockHeaderRecorder {
    fn on_request(self, req: &Request, resp: Response) -> Result<Response, ErrorResponse> {
        self.0.lock().expect("recording lock").headers = req
            .headers()
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or_default().to_string()))
            .collect();
        Ok(resp)
    }
}

/// Frames the server sends besides its replies.
#[derive(Default)]
struct Script {
    /// Sent right after the EIO open, before any CONNECT ack.
    before_ack: Vec<Message>,
    /// Sent right after the first CONNECT ack.
    after_ack: Vec<Message>,
}

async fn serve(
    listener: tokio::net::TcpListener,
    mut script: Script,
    rec: Arc<Mutex<SioRecording>>,
) {
    let Ok(Ok((stream, _))) = tokio::time::timeout(SOCKET_TIMEOUT, listener.accept()).await else {
        return;
    };
    let recorder = MockHeaderRecorder(Arc::clone(&rec));
    let Ok(Ok(mut ws)) = tokio::time::timeout(
        SOCKET_TIMEOUT,
        tokio_tungstenite::accept_hdr_async(stream, recorder),
    )
    .await
    else {
        return;
    };
    let opening = std::iter::once(Message::Text(EIO_OPEN.into())).chain(script.before_ack);
    for frame in opening {
        if ws.send(frame).await.is_err() {
            return;
        }
    }

    while let Ok(Some(Ok(msg))) = tokio::time::timeout(SOCKET_TIMEOUT, ws.next()).await {
        let Message::Text(text) = msg else {
            continue;
        };
        let Some(('4', sio)) = parse_eio_type(&text) else {
            continue;
        };
        let Some(reply) = reply_to(sio, &rec) else {
            continue;
        };
        let extra = std::mem::take(&mut script.after_ack);
        for frame in std::iter::once(Message::Text(reply.into())).chain(extra) {
            if ws.send(frame).await.is_err() {
                return;
            }
        }
    }
}

impl MockSioServer {
    pub(crate) fn spawn() -> Self {
        Self::start(Script::default())
    }

    /// A server that sends an EIO PING before acking the CONNECT.
    pub(crate) fn spawn_pinging() -> Self {
        Self::start(Script {
            before_ack: vec![Message::Text("2".into())],
            ..Script::default()
        })
    }

    /// A server that refuses the CONNECT with a CONNECT_ERROR naming `reason`.
    pub(crate) fn spawn_refusing(reason: &str) -> Self {
        let refusal = serde_json::json!({ "message": reason });
        Self::start(Script {
            before_ack: vec![Message::Text(format!("44{refusal}").into())],
            ..Script::default()
        })
    }

    /// A server that sends `frames` right after the first CONNECT ack.
    pub(crate) fn spawn_sending(frames: Vec<Message>) -> Self {
        Self::start(Script {
            after_ack: frames,
            ..Script::default()
        })
    }

    fn start(script: Script) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.set_nonblocking(true).expect("set_nonblocking");
        let base = format!("http://{}", listener.local_addr().expect("addr"));
        let recording = Arc::new(Mutex::new(SioRecording::default()));
        let rec = Arc::clone(&recording);

        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime");
            rt.block_on(async move {
                let listener = tokio::net::TcpListener::from_std(listener).expect("listener");
                serve(listener, script, rec).await;
            });
        });

        Self { base, recording }
    }

    /// Base URL in the `http://host:port` form the client takes.
    pub(crate) fn url(&self) -> String {
        self.base.clone()
    }

    /// Everything recorded so far. A packet is recorded before it is
    /// answered, so whatever the client saw answered is in here.
    pub(crate) fn recording(&self) -> SioRecording {
        self.recording.lock().expect("recording lock").clone()
    }
}
