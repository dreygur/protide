//! The axum handler behind `MockServer`: route matching, proxying and
//! recording.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use axum::body::Body;
use axum::extract::State;
use axum::http::{Request, StatusCode};
use axum::response::{IntoResponse, Response};

use super::routes::{HttpMethod, MockResponse, MockRoute};

/// Header used to count proxy hops so that a proxy or record mode target
/// which points back at this server (directly or through others) can't
/// recurse forever.
const PROXY_HOP_HEADER: &str = "x-protide-proxy-hops";
/// Maximum number of proxy hops before a request is rejected as a likely loop.
const MAX_PROXY_HOPS: u32 = 5;
/// Largest request or upstream body the server reads.
const MAX_BODY_BYTES: usize = 16 * 1024 * 1024;
/// Connection scoped headers a proxy must not pass on (RFC 9110 7.6.1).
const HOP_BY_HOP: [&str; 4] = ["connection", "keep-alive", "transfer-encoding", "upgrade"];
/// Request headers never forwarded upstream: the client's own `host` would
/// name this server, and the hop count is set afresh.
const NOT_FORWARDED: [&str; 4] = ["host", "connection", "transfer-encoding", PROXY_HOP_HEADER];
/// Cap on one proxied exchange with the upstream.
const PROXY_TIMEOUT: Duration = Duration::from_secs(30);

/// Everything the handler shares with `MockServer`, read live per request.
struct RouterState {
    routes: Arc<RwLock<Vec<MockRoute>>>,
    record_mode: Arc<AtomicBool>,
    record_target: Arc<RwLock<Option<String>>>,
    recorded_routes: Arc<Mutex<Vec<MockRoute>>>,
}

/// One request as the handler received it, ready to forward upstream.
struct Incoming {
    method: String,
    path: String,
    query: String,
    hop_count: u32,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

/// Whether `name` (lowercase) belongs to one connection, not the message.
fn is_hop_by_hop(name: &str) -> bool {
    HOP_BY_HOP.contains(&name)
}

/// A plain text reply with `status`.
fn text_reply(status: StatusCode, text: String) -> Response {
    (status, text).into_response()
}

/// The recorded route for one proxied exchange: the upstream status,
/// headers and body, so replaying it serves what the target served.
/// Content-Length is left to the replay, which knows the body it sends.
fn recorded_route(
    method: &str,
    path: &str,
    head: &axum::http::response::Parts,
    body: &[u8],
) -> MockRoute {
    let mut response = MockResponse::from_bytes(head.status.as_u16(), body.to_vec());
    for (name, value) in &head.headers {
        if name == axum::http::header::CONTENT_LENGTH {
            continue;
        }
        match value.to_str() {
            Ok(value) => response = response.with_header(name.as_str(), value),
            // Routes hold headers as text; one that is not cannot replay.
            Err(_) => tracing::debug!("recorded route drops non text header {name}"),
        }
    }
    MockRoute::new(HttpMethod::from_name(method), path, response)
}

/// Build the forwarded URL, attaching again the `?` separator that
/// `Uri::query()` strips (it returns the query string without the leading `?`).
fn build_proxy_url(target: &str, path: &str, query: &str) -> String {
    let target = target.trim_end_matches('/');
    if query.is_empty() {
        format!("{}{}", target, path)
    } else {
        format!("{}{}?{}", target, path, query)
    }
}

/// The upstream's reply as this server's reply, without the headers that
/// belong to the upstream connection.
async fn relay(resp: reqwest::Response) -> Response {
    let mut builder = axum::http::Response::builder().status(resp.status().as_u16());
    for (k, v) in resp.headers() {
        if !is_hop_by_hop(k.as_str()) {
            builder = builder.header(k.as_str(), v.as_bytes());
        }
    }
    let body = match resp.bytes().await {
        Ok(bytes) => bytes,
        Err(e) => {
            let text = format!("Proxy error reading upstream body: {}", e);
            return text_reply(StatusCode::BAD_GATEWAY, text);
        }
    };
    builder.body(Body::from(body)).unwrap_or_else(|e| {
        text_reply(
            StatusCode::BAD_GATEWAY,
            format!("Proxy response build error: {e}"),
        )
    })
}

/// Send one request to the upstream `url` and relay its reply; any
/// failure becomes a 502 naming the cause.
async fn proxy_request(
    method: &str,
    url: &str,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
) -> Response {
    let client = match reqwest::Client::builder().timeout(PROXY_TIMEOUT).build() {
        Ok(client) => client,
        Err(e) => return text_reply(StatusCode::BAD_GATEWAY, format!("Proxy error: {}", e)),
    };
    let req_method = match reqwest::Method::from_bytes(method.as_bytes()) {
        Ok(m) => m,
        Err(e) => return text_reply(StatusCode::BAD_GATEWAY, format!("Proxy error: {}", e)),
    };
    let mut req = client.request(req_method, url).body(body);
    for (k, v) in &headers {
        req = req.header(k.as_str(), v.as_str());
    }
    match req.send().await {
        Ok(resp) => relay(resp).await,
        Err(e) => text_reply(StatusCode::BAD_GATEWAY, format!("Proxy error: {}", e)),
    }
}

/// Forward `req` to `target`, counting the hop, or refuse with 508 once
/// the hop limit says the target points back at this server.
async fn forward(req: Incoming, target: &str) -> Response {
    if req.hop_count >= MAX_PROXY_HOPS {
        let text = "Proxy hop limit exceeded, possible proxy loop".to_string();
        return text_reply(StatusCode::LOOP_DETECTED, text);
    }
    let url = build_proxy_url(target, &req.path, &req.query);
    let mut headers = req.headers;
    headers.push((
        PROXY_HOP_HEADER.to_string(),
        (req.hop_count + 1).to_string(),
    ));
    proxy_request(&req.method, &url, headers, req.body).await
}

/// Forward `incoming` to `target` and keep the reply as a recorded route.
async fn record(state: &RouterState, incoming: Incoming, target: &str) -> Response {
    let (method, path) = (incoming.method.clone(), incoming.path.clone());
    let (head, body) = forward(incoming, target).await.into_parts();
    let body = match axum::body::to_bytes(body, MAX_BODY_BYTES).await {
        Ok(body) => body,
        Err(e) => {
            let text = format!("Record proxy could not read the upstream body: {e}");
            return text_reply(StatusCode::BAD_GATEWAY, text);
        }
    };
    // A refused loop is not an upstream reply worth replaying.
    if head.status != StatusCode::LOOP_DETECTED {
        match state.recorded_routes.lock() {
            Ok(mut recorded) => recorded.push(recorded_route(&method, &path, &head, &body)),
            Err(_) => tracing::error!("recorded routes lock poisoned; {method} {path} not kept"),
        }
    }
    axum::http::Response::from_parts(head, Body::from(body))
}

/// Serve `route`'s static response after its delay, or forward to its
/// proxy target.
async fn serve_route(route: MockRoute, incoming: Incoming) -> Response {
    if let Some(ref target) = route.proxy_target {
        return forward(incoming, target).await;
    }
    let response = route.response;
    if response.delay_ms > 0 {
        tokio::time::sleep(Duration::from_millis(response.delay_ms)).await;
    }
    let mut builder = axum::http::Response::builder().status(response.status);
    for (key, value) in &response.headers {
        builder = builder.header(key, value);
    }
    builder.body(Body::from(response.body)).unwrap_or_else(|_| {
        let text = "invalid mock route headers".to_string();
        text_reply(StatusCode::INTERNAL_SERVER_ERROR, text)
    })
}

/// Read `req` into an [`Incoming`], or the reply refusing a body too big
/// to read.
async fn read_incoming(req: Request<Body>) -> Result<Incoming, Response> {
    let method = req.method().to_string();
    let path = req.uri().path().to_string();
    let query = req.uri().query().unwrap_or("").to_string();
    let hop_count: u32 = req
        .headers()
        .get(PROXY_HOP_HEADER)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let headers = req
        .headers()
        .iter()
        .filter(|(k, _)| !NOT_FORWARDED.contains(&k.as_str()))
        .map(|(k, v)| {
            (
                k.to_string(),
                String::from_utf8_lossy(v.as_bytes()).into_owned(),
            )
        })
        .collect();
    let body = match axum::body::to_bytes(req.into_body(), MAX_BODY_BYTES).await {
        Ok(b) => b.to_vec(),
        Err(e) => {
            tracing::warn!(
                "Mock server: rejecting request, failed to read its body: {}",
                e
            );
            let text = "Request body exceeds the 16 MB limit or could not be read".to_string();
            return Err(text_reply(StatusCode::PAYLOAD_TOO_LARGE, text));
        }
    };
    Ok(Incoming {
        method,
        path,
        query,
        hop_count,
        headers,
        body,
    })
}

/// Answer one request: record it when record mode has a target, else serve
/// the first matching route, else 404.
async fn handler(State(state): State<Arc<RouterState>>, req: Request<Body>) -> Response {
    let incoming = match read_incoming(req).await {
        Ok(incoming) => incoming,
        Err(refusal) => return refusal,
    };
    let matched = {
        let routes = state.routes.read().unwrap_or_else(|e| e.into_inner());
        routes
            .iter()
            .find(|r| r.matches(&incoming.method, &incoming.path))
            .cloned()
    };
    let live_target = state
        .record_target
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    if state.record_mode.load(Ordering::Relaxed)
        && let Some(target) = live_target
    {
        return record(&state, incoming, &target).await;
    }
    match matched {
        Some(route) => serve_route(route, incoming).await,
        None => text_reply(StatusCode::NOT_FOUND, "No matching mock route".to_string()),
    }
}

/// The router answering every path from the shared routes and record
/// settings, which `MockServer` may change while it runs.
pub(super) fn create_router(
    routes: Arc<RwLock<Vec<MockRoute>>>,
    record_mode: Arc<AtomicBool>,
    record_target: Arc<RwLock<Option<String>>>,
    recorded_routes: Arc<Mutex<Vec<MockRoute>>>,
) -> axum::Router {
    let state = Arc::new(RouterState {
        routes,
        record_mode,
        record_target,
        recorded_routes,
    });
    axum::Router::new()
        .route("/{*path}", axum::routing::any(handler))
        .route("/", axum::routing::any(handler))
        .with_state(state)
}
