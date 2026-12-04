//! Test only loopback WebSocket server.
//!
//! Serves one client on 127.0.0.1 port 0: records the upgrade headers,
//! sends its scripted frames, then records every frame the client sends
//! until the client closes. Every wait is capped by [`SOCKET_TIMEOUT`].

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{
    Callback, ErrorResponse, Request, Response,
};

const SOCKET_TIMEOUT: Duration = Duration::from_secs(10);

/// What the server saw from its one client.
#[derive(Debug, Clone, Default)]
pub(crate) struct WsRecording {
    /// Headers of the upgrade request.
    pub(crate) headers: Vec<(String, String)>,
    /// Text frames the client sent, in order.
    pub(crate) texts: Vec<String>,
    /// Whether the client sent a Close frame.
    pub(crate) closed: bool,
}

impl WsRecording {
    /// First upgrade header value for `name` (case insensitive).
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

/// Records the upgrade request headers.
struct HeaderRecorder(Arc<Mutex<WsRecording>>);

impl Callback for HeaderRecorder {
    fn on_request(self, req: &Request, resp: Response) -> Result<Response, ErrorResponse> {
        self.0.lock().expect("recording lock").headers = req
            .headers()
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or_default().to_string()))
            .collect();
        Ok(resp)
    }
}

/// What the server does once its scripted frames are sent.
#[derive(Clone, Copy)]
enum Ending {
    /// Read client frames until the client closes.
    AwaitClose,
    /// Drop the socket without a close handshake.
    Drop,
}

async fn serve(
    listener: tokio::net::TcpListener,
    frames: Vec<Message>,
    ending: Ending,
    rec: Arc<Mutex<WsRecording>>,
) {
    let Ok(Ok((stream, _))) = tokio::time::timeout(SOCKET_TIMEOUT, listener.accept()).await else {
        return;
    };
    let recorder = HeaderRecorder(Arc::clone(&rec));
    let Ok(Ok(mut ws)) = tokio::time::timeout(
        SOCKET_TIMEOUT,
        tokio_tungstenite::accept_hdr_async(stream, recorder),
    )
    .await
    else {
        return;
    };
    for frame in frames {
        if ws.send(frame).await.is_err() {
            return;
        }
    }
    if let Ending::Drop = ending {
        return;
    }
    while let Ok(Some(Ok(msg))) = tokio::time::timeout(SOCKET_TIMEOUT, ws.next()).await {
        let mut rec = rec.lock().expect("recording lock");
        match msg {
            Message::Text(text) => rec.texts.push(text.to_string()),
            Message::Close(_) => {
                rec.closed = true;
                return;
            }
            _ => {}
        }
    }
}

pub(crate) struct WsTestServer {
    url: String,
    recording: Arc<Mutex<WsRecording>>,
}

impl WsTestServer {
    /// Serve one client, sending it `frames` right after the upgrade.
    pub(crate) fn spawn(frames: Vec<Message>) -> Self {
        Self::start(frames, Ending::AwaitClose)
    }

    /// Send `frames`, then drop the socket without closing it.
    pub(crate) fn spawn_dropping(frames: Vec<Message>) -> Self {
        Self::start(frames, Ending::Drop)
    }

    fn start(frames: Vec<Message>, ending: Ending) -> Self {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.set_nonblocking(true).expect("set_nonblocking");
        let url = format!("ws://{}", listener.local_addr().expect("addr"));
        let recording = Arc::new(Mutex::new(WsRecording::default()));
        let rec = Arc::clone(&recording);

        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("runtime");
            rt.block_on(async move {
                let listener = tokio::net::TcpListener::from_std(listener).expect("listener");
                serve(listener, frames, ending, rec).await;
            });
        });

        Self { url, recording }
    }

    /// The `ws://host:port` URL to connect to.
    pub(crate) fn url(&self) -> String {
        self.url.clone()
    }

    /// Everything recorded so far.
    pub(crate) fn recording(&self) -> WsRecording {
        self.recording.lock().expect("recording lock").clone()
    }
}
