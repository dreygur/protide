//! Mock HTTP server for API testing

mod error;
mod routes;
mod server;

pub use error::MockServerError;
pub use routes::{HttpMethod, MockResponse, MockRoute};

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;
use tokio::sync::oneshot;

/// Port of a server made with `Default`.
const DEFAULT_PORT: u16 = 8080;

/// How long `start` waits for the server thread to bind.
const STARTUP_TIMEOUT: Duration = Duration::from_secs(5);

/// What the server thread reports once it bound, or why it could not.
type Started = Result<SocketAddr, MockServerError>;

/// A local HTTP server answering from configured routes, optionally
/// recording what a real upstream replies. Routes and record settings are
/// shared with the running server, so changes apply without a restart.
#[derive(Debug)]
pub struct MockServer {
    routes: Arc<RwLock<Vec<MockRoute>>>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    addr: Option<SocketAddr>,
    port: u16,
    record_mode: Arc<AtomicBool>,
    record_target: Arc<RwLock<Option<String>>>,
    recorded_routes: Arc<Mutex<Vec<MockRoute>>>,
}

/// Bind `port` on loopback, report the address on `addr_tx`, then serve
/// `app` until `shutdown_rx` fires or its sender is dropped.
async fn serve(
    app: axum::Router,
    port: u16,
    addr_tx: std::sync::mpsc::Sender<Started>,
    shutdown_rx: oneshot::Receiver<()>,
) {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let bound = match tokio::net::TcpListener::bind(addr).await {
        Ok(listener) => listener
            .local_addr()
            .map(|actual| (listener, actual))
            .map_err(MockServerError::LocalAddr),
        Err(source) => Err(MockServerError::Bind { addr, source }),
    };
    let listener = match bound {
        Ok((listener, actual)) => {
            report(&addr_tx, Ok(actual));
            listener
        }
        Err(e) => return report(&addr_tx, Err(e)),
    };
    // A dropped sender is a stop too, so the receive error is not a failure.
    let shutdown = async {
        shutdown_rx.await.ok();
    };
    if let Err(e) = axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
    {
        tracing::warn!("mock server on {addr} stopped with an error: {e}");
    }
}

/// Tell `start` how the thread began; it may have timed out and gone.
fn report(addr_tx: &std::sync::mpsc::Sender<Started>, started: Started) {
    if addr_tx.send(started).is_err() {
        tracing::debug!("mock server start finished after the caller stopped waiting");
    }
}

impl MockServer {
    /// A stopped server that will listen on `port`; 0 picks a free one.
    pub fn new(port: u16) -> Self {
        Self {
            routes: Arc::new(RwLock::new(Vec::new())),
            shutdown_tx: None,
            addr: None,
            port,
            record_mode: Arc::new(AtomicBool::new(false)),
            record_target: Arc::new(RwLock::new(None)),
            recorded_routes: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Whether the server is listening.
    pub fn is_running(&self) -> bool {
        self.shutdown_tx.is_some()
    }

    /// Takes effect on the next `start`.
    pub fn set_port(&mut self, port: u16) {
        self.port = port;
    }

    /// The URL the running server answers on; `None` while stopped.
    pub fn base_url(&self) -> Option<String> {
        self.addr.map(|addr| format!("http://{}", addr))
    }

    /// Serve `route` too, after the routes already added.
    pub fn add_route(&mut self, route: MockRoute) {
        match self.routes.write() {
            Ok(mut routes) => routes.push(route),
            Err(_) => tracing::error!("mock routes lock poisoned; route not added"),
        }
    }

    /// Drop the route at `index`; an index past the end changes nothing.
    pub fn remove_route(&mut self, index: usize) {
        match self.routes.write() {
            Ok(mut routes) if index < routes.len() => {
                routes.remove(index);
            }
            Ok(_) => {}
            Err(_) => tracing::error!("mock routes lock poisoned; route not removed"),
        }
    }

    /// The configured routes, in match order.
    pub fn routes(&self) -> Vec<MockRoute> {
        self.routes.read().map(|r| r.clone()).unwrap_or_default()
    }

    /// Store `target` as the upstream record mode forwards to.
    fn set_record_target(&self, target: Option<String>) {
        match self.record_target.write() {
            Ok(mut t) => *t = target,
            Err(_) => tracing::error!("mock record target lock poisoned"),
        }
    }

    /// Forward unmatched requests to `target` and keep each reply as a
    /// route, collected by `drain_recorded`.
    pub fn start_recording(&mut self, target: Option<String>) {
        self.set_record_target(target);
        self.record_mode.store(true, Ordering::Relaxed);
    }

    /// Stop forwarding and recording; recorded routes stay until drained.
    pub fn stop_recording(&mut self) {
        self.record_mode.store(false, Ordering::Relaxed);
        self.set_record_target(None);
    }

    /// Whether record mode is on.
    pub fn is_recording(&self) -> bool {
        self.record_mode.load(Ordering::Relaxed)
    }

    /// Take every route recorded so far, leaving none behind.
    pub fn drain_recorded(&mut self) -> Vec<MockRoute> {
        self.recorded_routes
            .lock()
            .map(|mut r| std::mem::take(&mut *r))
            .unwrap_or_default()
    }

    /// Listen on the configured port on a thread of its own. Returns once
    /// the port is bound, with the address, so a port of 0 reports the one
    /// picked.
    pub fn start(&mut self) -> Result<SocketAddr, MockServerError> {
        if self.is_running() {
            return Err(MockServerError::Running);
        }

        // The handler holds these same Arcs, so later changes reach it live.
        let app = server::create_router(
            self.routes.clone(),
            self.record_mode.clone(),
            self.record_target.clone(),
            self.recorded_routes.clone(),
        );
        let port = self.port;
        let (shutdown_tx, shutdown_rx) = oneshot::channel();
        let (addr_tx, addr_rx) = std::sync::mpsc::channel();

        std::thread::spawn(move || {
            match tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt.block_on(serve(app, port, addr_tx, shutdown_rx)),
                Err(e) => report(&addr_tx, Err(MockServerError::Runtime(e))),
            }
        });

        let addr = addr_rx
            .recv_timeout(STARTUP_TIMEOUT)
            .map_err(|_| MockServerError::Timeout)??;
        self.shutdown_tx = Some(shutdown_tx);
        self.addr = Some(addr);
        Ok(addr)
    }

    /// Stop listening. The server thread ends once open requests finish.
    pub fn stop(&mut self) {
        if let Some(tx) = self.shutdown_tx.take()
            && tx.send(()).is_err()
        {
            tracing::debug!("mock server had already stopped");
        }
        self.addr = None;
    }
}

impl Default for MockServer {
    fn default() -> Self {
        Self::new(DEFAULT_PORT)
    }
}

impl Drop for MockServer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every test request is capped so a hung proxy/route fails the test
    /// rather than parking the suite on an unbounded socket read.
    fn test_client() -> reqwest::blocking::Client {
        reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(5))
            .connect_timeout(std::time::Duration::from_secs(5))
            .build()
            .expect("client should build")
    }

    #[test]
    fn a_route_serves_its_configured_body() {
        let mut server = MockServer::new(0);
        server.add_route(MockRoute::new(
            HttpMethod::Get,
            "/user",
            MockResponse::new(201, r#"{"id":7}"#).with_header("Content-Type", "application/json"),
        ));
        let addr = server.start().expect("server should start");
        assert!(server.is_running());

        let resp = test_client()
            .get(format!("http://{}/user", addr))
            .send()
            .expect("request should complete");

        assert_eq!(resp.status(), 201);
        assert_eq!(resp.text().expect("body"), r#"{"id":7}"#);
        server.stop();
        assert!(!server.is_running());
    }

    #[test]
    fn starting_on_a_busy_port_reports_the_port_and_stays_stopped() {
        let busy = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a free port");
        let port = busy.local_addr().expect("local addr").port();
        let mut server = MockServer::new(8080);
        server.set_port(port);

        let err = server.start().expect_err("a taken port must not start");

        assert!(
            err.to_string().contains(&port.to_string()),
            "error must name the port: {err}"
        );
        assert!(!server.is_running());
        assert_eq!(server.base_url(), None);
    }

    /// Regression test for a fixed bug in `server.rs`'s proxy URL construction:
    /// the forwarded URL used to be built as `format!("{target}{path}{query}")`
    /// where `query` comes from `Uri::query()` (which does NOT include a leading
    /// `?`). That meant a request like `GET /echo?foo=bar` was forwarded upstream
    /// as `GET /echofoo=bar` instead of `GET /echo?foo=bar`: the query string got
    /// spliced directly onto the path, corrupting the target route entirely (not
    /// just losing the query params). `server.rs` now attaches the `?` again as a
    /// separator via `build_proxy_url`, so the upstream mock server (which only
    /// defines route `GET /echo`) correctly matches and returns 200.
    #[test]
    fn test_proxy_query_string_is_forwarded_correctly() {
        let mut target = MockServer::new(0);
        target.add_route(MockRoute::new(
            HttpMethod::Get,
            "/echo",
            MockResponse::ok("OK-ECHO"),
        ));
        let target_addr = target.start().expect("target server should start");
        let target_url = format!("http://{}", target_addr);

        let mut proxy = MockServer::new(0);
        proxy.add_route(MockRoute::proxy(HttpMethod::Get, "/echo", &target_url));
        let proxy_addr = proxy.start().expect("proxy server should start");

        let resp = test_client()
            .get(format!("http://{}/echo?foo=bar", proxy_addr))
            .send()
            .expect("request to proxy should succeed at the transport level");

        // Correct behavior forwards to target as `/echo?foo=bar` and gets 200.
        assert_eq!(
            resp.status(),
            200,
            "query string should be forwarded correctly, not merged into the path"
        );
        let body = resp.text().unwrap_or_default();
        assert_eq!(body, "OK-ECHO");

        proxy.stop();
        target.stop();
    }

    /// REGRESSION: record mode labelled every reply JSON and dropped the
    /// upstream headers, live and in the recorded route.
    #[test]
    fn record_mode_keeps_upstream_headers() {
        let mut target = MockServer::new(0);
        target.add_route(MockRoute::new(
            HttpMethod::Get,
            "/page",
            MockResponse::ok("<p>hi</p>")
                .with_header("Content-Type", "text/html")
                .with_header("X-Custom", "kept"),
        ));
        let target_addr = target.start().expect("target should start");

        let mut recorder = MockServer::new(0);
        recorder.start_recording(Some(format!("http://{}", target_addr)));
        let addr = recorder.start().expect("recorder should start");

        let resp = test_client()
            .get(format!("http://{}/page", addr))
            .send()
            .expect("request should complete");
        assert_eq!(resp.headers()["content-type"], "text/html");
        assert_eq!(resp.headers()["x-custom"], "kept");
        assert_eq!(resp.text().expect("body"), "<p>hi</p>");

        let recorded = recorder.drain_recorded();
        let headers = &recorded[0].response.headers;
        let content_type = headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| v.as_str());
        assert_eq!(content_type, Some("text/html"));

        recorder.stop();
        target.stop();
    }

    /// REGRESSION: a recorded body was stored as lossy UTF8 text, so a
    /// recorded PNG replayed with its bytes replaced.
    #[test]
    fn a_recorded_binary_body_replays_byte_for_byte() {
        let png: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0xFF];
        let mut reply = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {}\r\n\r\n",
            png.len()
        )
        .into_bytes();
        reply.extend_from_slice(png);
        let target = crate::execution::mock_http_server::MockHttpServer::spawn_raw(vec![reply]);

        let mut recorder = MockServer::new(0);
        let target_url = target.url("");
        recorder.start_recording(Some(target_url.trim_end_matches('/').to_string()));
        let addr = recorder.start().expect("recorder should start");
        let live = test_client()
            .get(format!("http://{}/logo.png", addr))
            .send()
            .expect("request should complete");
        assert_eq!(live.bytes().expect("body").as_ref(), png);
        let recorded = recorder.drain_recorded();
        recorder.stop();

        let mut replay = MockServer::new(0);
        for route in recorded {
            replay.add_route(route);
        }
        let addr = replay.start().expect("replay should start");
        let replayed = test_client()
            .get(format!("http://{}/logo.png", addr))
            .send()
            .expect("request should complete");
        assert_eq!(replayed.bytes().expect("body").as_ref(), png);
        replay.stop();
    }

    /// Regression test for the proxy hop count guard in `server.rs`: two real
    /// mock server instances are configured to proxy `/loop` at each other,
    /// forming a genuine cycle. Without a hop limit this would recurse forever
    /// (unbounded nested outbound connections). The guard rejects the request
    /// with 508 Loop Detected once `MAX_PROXY_HOPS` (5) is exceeded, so this
    /// test is bounded by the fix itself and cannot hang or spawn unbounded
    /// connections.
    #[test]
    fn test_proxy_hop_limit_prevents_infinite_loop() {
        let mut server_a = MockServer::new(0);
        let mut server_b = MockServer::new(0);

        // Each route needs the other server's port, known only once both
        // run; a running server picks up routes added later.
        let addr_a = server_a.start().expect("server A should start");
        let addr_b = server_b.start().expect("server B should start");
        server_a.add_route(MockRoute::proxy(
            HttpMethod::Get,
            "/loop",
            format!("http://{}", addr_b),
        ));
        server_b.add_route(MockRoute::proxy(
            HttpMethod::Get,
            "/loop",
            format!("http://{}", addr_a),
        ));

        let resp = test_client()
            .get(format!("http://{}/loop", addr_a))
            .send()
            .expect("request should complete promptly instead of hanging, thanks to the hop-count guard");

        assert_eq!(
            resp.status().as_u16(),
            508,
            "hop-count guard should reject the request once the proxy loop exceeds the hop limit"
        );

        server_a.stop();
        server_b.stop();
    }
}
