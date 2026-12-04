use super::routes::{HttpMethod, MockResponse, MockRoute};
use std::sync::{Arc, Mutex, RwLock};

/// Header used to count proxy hops so that a proxy/record-mode target which
/// points back at this server (directly or transitively) can't recurse forever.
const PROXY_HOP_HEADER: &str = "x-protide-proxy-hops";
/// Maximum number of proxy hops before a request is rejected as a likely loop.
const MAX_PROXY_HOPS: u32 = 5;
/// Connection scoped headers a proxy must not pass on (RFC 9110 7.6.1).
const HOP_BY_HOP: [&str; 4] = ["connection", "keep-alive", "transfer-encoding", "upgrade"];

/// Whether `name` (lowercase) belongs to one connection, not the message.
fn is_hop_by_hop(name: &str) -> bool {
    HOP_BY_HOP.contains(&name)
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
    let method_enum = match method.to_uppercase().as_str() {
        "GET" => HttpMethod::Get,
        "POST" => HttpMethod::Post,
        "PUT" => HttpMethod::Put,
        "PATCH" => HttpMethod::Patch,
        "DELETE" => HttpMethod::Delete,
        "HEAD" => HttpMethod::Head,
        "OPTIONS" => HttpMethod::Options,
        _ => HttpMethod::Any,
    };
    let mut response = MockResponse::from_bytes(head.status.as_u16(), body.to_vec());
    for (name, value) in &head.headers {
        if name == axum::http::header::CONTENT_LENGTH {
            continue;
        }
        if let Ok(value) = value.to_str() {
            response = response.with_header(name.as_str(), value);
        }
    }
    MockRoute::new(method_enum, path, response)
}

/// Build the forwarded URL, correctly re-attaching the `?` separator that
/// `Uri::query()` strips (it returns the query string without the leading `?`).
fn build_proxy_url(target: &str, path: &str, query: &str) -> String {
    let target = target.trim_end_matches('/');
    if query.is_empty() {
        format!("{}{}", target, path)
    } else {
        format!("{}{}?{}", target, path, query)
    }
}

pub(super) struct RouterState {
    pub routes: Arc<RwLock<Vec<MockRoute>>>,
    pub record_mode: Arc<std::sync::atomic::AtomicBool>,
    pub record_target: Arc<RwLock<Option<String>>>,
    pub recorded_routes: Arc<Mutex<Vec<MockRoute>>>,
}

pub(super) fn create_router(
    routes: Arc<RwLock<Vec<MockRoute>>>,
    record_mode: Arc<std::sync::atomic::AtomicBool>,
    record_target: Arc<RwLock<Option<String>>>,
    recorded_routes: Arc<Mutex<Vec<MockRoute>>>,
) -> axum::Router {
    use axum::{
        body::Body,
        extract::State,
        http::{Request, StatusCode},
        response::IntoResponse,
        routing::any,
    };
    use std::sync::atomic::Ordering;

    async fn handler(
        State(state): State<Arc<RouterState>>,
        req: Request<Body>,
    ) -> impl IntoResponse {
        let method = req.method().to_string();
        let path = req.uri().path().to_string();
        let query = req.uri().query().unwrap_or("").to_string();

        let hop_count: u32 = req
            .headers()
            .get(PROXY_HOP_HEADER)
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);

        let mut req_headers: Vec<(String, String)> = req
            .headers()
            .iter()
            .filter_map(|(k, v)| {
                let key = k.as_str().to_lowercase();
                if matches!(
                    key.as_str(),
                    "host" | "connection" | "transfer-encoding" | PROXY_HOP_HEADER
                ) {
                    return None;
                }
                Some((k.to_string(), v.to_str().unwrap_or("").to_string()))
            })
            .collect();

        let body_bytes = match axum::body::to_bytes(req.into_body(), 16 * 1024 * 1024).await {
            Ok(b) => b,
            Err(e) => {
                log::warn!(
                    "Mock server: rejecting request - failed to read request body (body may exceed 16 MB limit): {}",
                    e
                );
                return (
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "Request body exceeds the 16 MB limit or could not be read",
                )
                    .into_response();
            }
        };

        let matched = {
            let routes_guard = state.routes.read().unwrap_or_else(|e| e.into_inner());
            routes_guard
                .iter()
                .find(|r| r.matches(&method, &path))
                .cloned()
        };

        let recording = state.record_mode.load(Ordering::Relaxed);
        let live_target = state.record_target.read().ok().and_then(|t| t.clone());
        if recording && let Some(ref target) = live_target {
            if hop_count >= MAX_PROXY_HOPS {
                return (
                    StatusCode::LOOP_DETECTED,
                    "Proxy hop limit exceeded - possible proxy loop",
                )
                    .into_response();
            }
            let full_url = build_proxy_url(target, &path, &query);
            req_headers.push((PROXY_HOP_HEADER.to_string(), (hop_count + 1).to_string()));
            let resp = proxy_request(&method, &full_url, req_headers, body_bytes.to_vec()).await;
            let (head, body) = resp.into_parts();
            let body = match axum::body::to_bytes(body, 16 * 1024 * 1024).await {
                Ok(body) => body,
                Err(e) => {
                    return (
                        StatusCode::BAD_GATEWAY,
                        format!("Record proxy could not read the upstream body: {e}"),
                    )
                        .into_response();
                }
            };
            if let Ok(mut recorded) = state.recorded_routes.lock() {
                recorded.push(recorded_route(&method, &path, &head, &body));
            }
            return axum::http::Response::from_parts(head, Body::from(body));
        }

        if let Some(route) = matched {
            if let Some(ref target) = route.proxy_target {
                if hop_count >= MAX_PROXY_HOPS {
                    return (
                        StatusCode::LOOP_DETECTED,
                        "Proxy hop limit exceeded - possible proxy loop",
                    )
                        .into_response();
                }
                let full_url = build_proxy_url(target, &path, &query);
                req_headers.push((PROXY_HOP_HEADER.to_string(), (hop_count + 1).to_string()));
                return proxy_request(&method, &full_url, req_headers, body_bytes.to_vec())
                    .await
                    .into_response();
            }

            if route.response.delay_ms > 0 {
                tokio::time::sleep(std::time::Duration::from_millis(route.response.delay_ms)).await;
            }

            let response = &route.response;
            let mut builder = axum::http::Response::builder().status(response.status);
            for (key, value) in &response.headers {
                builder = builder.header(key, value);
            }
            return builder
                .body(Body::from(response.body.clone()))
                .unwrap_or_else(|_| {
                    axum::http::Response::builder()
                        .status(500)
                        .body(Body::from("invalid mock route headers"))
                        .expect("infallible response builder")
                })
                .into_response();
        }

        (StatusCode::NOT_FOUND, "No matching mock route").into_response()
    }

    let state = Arc::new(RouterState {
        routes,
        record_mode,
        record_target,
        recorded_routes,
    });
    axum::Router::new()
        .route("/{*path}", any(handler))
        .route("/", any(handler))
        .with_state(state)
}

pub(super) async fn proxy_request(
    method: &str,
    url: &str,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
) -> axum::response::Response {
    use axum::{body::Body, http::StatusCode};

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .unwrap_or_default();

    let req_method = reqwest::Method::from_bytes(method.as_bytes()).unwrap_or(reqwest::Method::GET);

    let mut req = client.request(req_method, url).body(body);
    for (k, v) in &headers {
        req = req.header(k.as_str(), v.as_str());
    }

    match req.send().await {
        Ok(resp) => {
            let status = resp.status().as_u16();
            let mut builder = axum::http::Response::builder().status(status);
            for (k, v) in resp.headers() {
                if is_hop_by_hop(k.as_str()) {
                    continue;
                }
                if let Ok(val) = v.to_str() {
                    builder = builder.header(k.as_str(), val);
                }
            }
            let body_bytes = match resp.bytes().await {
                Ok(bytes) => bytes,
                Err(e) => {
                    return axum::http::Response::builder()
                        .status(StatusCode::BAD_GATEWAY)
                        .body(Body::from(format!(
                            "Proxy error reading upstream body: {}",
                            e
                        )))
                        .expect("infallible response builder");
                }
            };
            builder.body(Body::from(body_bytes)).unwrap_or_else(|_| {
                axum::http::Response::builder()
                    .status(502)
                    .body(Body::from("Proxy response build error"))
                    .expect("infallible response builder")
            })
        }
        Err(e) => axum::http::Response::builder()
            .status(StatusCode::BAD_GATEWAY)
            .body(Body::from(format!("Proxy error: {}", e)))
            .expect("infallible response builder"),
    }
}
