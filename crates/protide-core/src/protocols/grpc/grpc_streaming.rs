//! Async gRPC streaming execution (server, client, bidi)

use super::grpc_encoding::{grpc_decode_message, grpc_encode_message, resolve_method};
use super::parse_proto_file;
use hyper::body::Body as _;
use prost::Message;
use prost_reflect::DynamicMessage;
use std::path::Path;
use std::time::{Duration, Instant};

/// Cap on a whole unary or client streaming call. Streams that send many
/// replies get only the connect timeout. Short in tests so one can prove a
/// stream outlives it.
const CALL_TIMEOUT: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 30 });

/// Cap on connecting, for every call.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// Result of draining a streaming gRPC response.
///
/// `dropped_frames` counts frames whose length prefix was well formed but that
/// failed to decode (corrupt bytes, or a compressed frame that failed to
/// decompress). Those frames are excluded from `chunks` but counted, rather
/// than silently vanishing from the result entirely.
#[derive(Debug, Clone, Default)]
pub struct StreamingResult {
    pub chunks: Vec<String>,
    pub dropped_frames: usize,
    /// From sending the request to the last frame.
    pub elapsed: Duration,
}

/// How long a call may take.
#[derive(Clone, Copy)]
enum Deadline {
    /// The whole call, body included, within [`CALL_TIMEOUT`].
    Whole,
    /// Only the connect is capped: a stream may run as long as the server
    /// keeps it open.
    ConnectOnly,
}

fn build_async_client(
    url: &str,
    method_path: &str,
    deadline: Deadline,
) -> Result<(reqwest::Client, String), String> {
    let http_url = url
        .trim_end_matches('/')
        .replace("grpc://", "http://")
        .replace("grpcs://", "https://");
    let full_url = format!("{}/{}", http_url, method_path);
    let use_h2c = http_url.starts_with("http://");

    let mut builder = reqwest::Client::builder().connect_timeout(CONNECT_TIMEOUT);
    if let Deadline::Whole = deadline {
        builder = builder.timeout(CALL_TIMEOUT);
    }
    if use_h2c {
        builder = builder.http2_prior_knowledge();
    }
    let client = builder
        .build()
        .map_err(|e| format!("Client build error: {}", e))?;
    Ok((client, full_url))
}

/// Fail on a non zero `grpc-status` in `headers`, which may be the response
/// headers (a trailers only reply) or the trailers.
fn check_grpc_status(headers: &reqwest::header::HeaderMap) -> Result<(), String> {
    let grpc_status = headers
        .get("grpc-status")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(0);

    if grpc_status != 0 {
        let grpc_message = headers
            .get("grpc-message")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("Unknown gRPC error")
            .to_string();
        return Err(format!(
            "gRPC error status {}: {}",
            grpc_status, grpc_message
        ));
    }
    Ok(())
}

fn drain_frames(
    buffer: &mut Vec<u8>,
    method_desc: &prost_reflect::MethodDescriptor,
    chunks: &mut Vec<String>,
    dropped_frames: &mut usize,
) {
    while buffer.len() >= 5 {
        let msg_len = u32::from_be_bytes([buffer[1], buffer[2], buffer[3], buffer[4]]) as usize;
        if buffer.len() < 5 + msg_len {
            break;
        }
        let frame = buffer.drain(..5 + msg_len).collect::<Vec<_>>();
        let decoded = grpc_decode_message(&frame).and_then(|msg_bytes| {
            DynamicMessage::decode(method_desc.output(), msg_bytes.as_ref())
                .map_err(|e| format!("Protobuf decode error: {}", e))
        });
        match decoded {
            Ok(response_msg) => match serde_json::to_string_pretty(&response_msg) {
                Ok(json) => chunks.push(json),
                Err(e) => {
                    log::warn!("gRPC stream frame dropped (JSON serialize error): {}", e);
                    *dropped_frames += 1;
                }
            },
            Err(e) => {
                log::warn!("gRPC stream frame dropped (decode error): {}", e);
                *dropped_frames += 1;
            }
        }
    }
}

/// Send `messages` as one call. Returns the response, once its headers
/// passed the status check, and when the request went out.
async fn send_call(
    url: &str,
    method_full_name: &str,
    method_desc: &prost_reflect::MethodDescriptor,
    messages: &[String],
    metadata: Vec<(String, String)>,
    deadline: Deadline,
) -> Result<(reqwest::Response, Instant), String> {
    let method_path = method_full_name.trim_start_matches('/');
    let (client, full_url) = build_async_client(url, method_path, deadline)?;

    let mut req_builder = client
        .post(&full_url)
        .header("content-type", "application/grpc+proto")
        .header("te", "trailers");
    for (key, value) in &metadata {
        req_builder = req_builder.header(key.as_str(), value.as_str());
    }

    let mut body = Vec::new();
    for msg_json in messages {
        let request_msg = DynamicMessage::deserialize(
            method_desc.input(),
            &mut serde_json::Deserializer::from_str(msg_json),
        )
        .map_err(|e| format!("JSON parse error: {}", e))?;
        body.extend_from_slice(&grpc_encode_message(&request_msg.encode_to_vec()));
    }

    let started = Instant::now();
    let response = req_builder
        .body(body)
        .send()
        .await
        .map_err(|e| format!("gRPC request failed: {}", e))?;
    check_grpc_status(response.headers())?;
    Ok((response, started))
}

/// Read the whole body frame by frame, handing data to `on_data`. gRPC
/// sends its final status in the trailers, so they are checked too.
async fn read_body(
    response: reqwest::Response,
    mut on_data: impl FnMut(&[u8]),
) -> Result<(), String> {
    let body = axum::http::Response::from(response).into_body();
    let mut body = std::pin::pin!(body);
    while let Some(frame) = std::future::poll_fn(|cx| body.as_mut().poll_frame(cx)).await {
        let frame = frame.map_err(|e| format!("Read error: {}", e))?;
        match frame.into_data() {
            Ok(data) => on_data(&data),
            Err(frame) => {
                if let Some(trailers) = frame.trailers_ref() {
                    check_grpc_status(trailers)?;
                }
            }
        }
    }
    Ok(())
}

/// Send `messages` and decode every reply frame as it arrives.
async fn stream_replies(
    url: &str,
    method_full_name: &str,
    method_desc: &prost_reflect::MethodDescriptor,
    messages: &[String],
    metadata: Vec<(String, String)>,
) -> Result<StreamingResult, String> {
    let (response, started) = send_call(
        url,
        method_full_name,
        method_desc,
        messages,
        metadata,
        Deadline::ConnectOnly,
    )
    .await?;

    let mut chunks = Vec::new();
    let mut dropped_frames = 0usize;
    let mut buffer = Vec::new();
    read_body(response, |data| {
        buffer.extend_from_slice(data);
        drain_frames(&mut buffer, method_desc, &mut chunks, &mut dropped_frames);
    })
    .await?;

    Ok(StreamingResult {
        chunks,
        dropped_frames,
        elapsed: started.elapsed(),
    })
}

/// Execute server streaming gRPC using async HTTP/2.
/// Returns the decoded response chunks (JSON strings) plus a count of any
/// frames that could not be decoded.
pub async fn execute_server_streaming(
    url: &str,
    method_full_name: &str,
    message_json: &str,
    metadata: Vec<(String, String)>,
    proto_path: &Path,
) -> Result<StreamingResult, String> {
    let pool = parse_proto_file(proto_path)?;
    let method_desc = resolve_method(&pool, method_full_name)?;

    if !method_desc.is_server_streaming() {
        return Err("Method is not server streaming".to_string());
    }
    let messages = [message_json.to_string()];
    stream_replies(url, method_full_name, &method_desc, &messages, metadata).await
}

/// Send `messages` as one request and decode its single reply, with how long
/// the exchange took. Unary and client streaming calls both end here.
pub(super) async fn single_reply(
    url: &str,
    method_full_name: &str,
    method_desc: &prost_reflect::MethodDescriptor,
    messages: &[String],
    metadata: Vec<(String, String)>,
) -> Result<(String, Duration), String> {
    let (response, started) = send_call(
        url,
        method_full_name,
        method_desc,
        messages,
        metadata,
        Deadline::Whole,
    )
    .await?;

    let mut body_bytes = Vec::new();
    read_body(response, |data| body_bytes.extend_from_slice(data)).await?;
    let elapsed = started.elapsed();

    let msg_bytes = grpc_decode_message(&body_bytes)?;
    let response_msg = DynamicMessage::decode(method_desc.output(), msg_bytes.as_ref())
        .map_err(|e| format!("Protobuf decode error: {}", e))?;
    let json = serde_json::to_string_pretty(&response_msg)
        .map_err(|e| format!("JSON serialize error: {}", e))?;
    Ok((json, elapsed))
}

/// Execute client streaming gRPC.
/// Sends multiple messages and returns a single response and how long it took.
pub async fn execute_client_streaming(
    url: &str,
    method_full_name: &str,
    messages: Vec<String>,
    metadata: Vec<(String, String)>,
    proto_path: &Path,
) -> Result<(String, Duration), String> {
    if messages.is_empty() {
        return Err("No messages to send".to_string());
    }

    let pool = parse_proto_file(proto_path)?;
    let method_desc = resolve_method(&pool, method_full_name)?;

    if !method_desc.is_client_streaming() {
        return Err("Method is not client streaming".to_string());
    }
    single_reply(url, method_full_name, &method_desc, &messages, metadata).await
}

/// Execute bidirectional streaming gRPC.
/// Simulates bidi by sending all messages then collecting all responses.
pub async fn execute_bidi_streaming(
    url: &str,
    method_full_name: &str,
    messages: Vec<String>,
    metadata: Vec<(String, String)>,
    proto_path: &Path,
) -> Result<StreamingResult, String> {
    if messages.is_empty() {
        return Err("No messages to send".to_string());
    }

    let pool = parse_proto_file(proto_path)?;
    let method_desc = resolve_method(&pool, method_full_name)?;

    if !method_desc.is_server_streaming() || !method_desc.is_client_streaming() {
        return Err("Method is not bidirectional streaming".to_string());
    }
    stream_replies(url, method_full_name, &method_desc, &messages, metadata).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    /// Writes a minimal .proto file to a uniquely-named temp dir and returns
    /// the resolved `MethodDescriptor` for `test.TestService/Stream`, whose
    /// reply type has a single `string msg = 1` field. The backing directory is
    /// deleted when the returned guard is dropped.
    fn test_method_desc() -> (TempDir, prost_reflect::MethodDescriptor) {
        let dir = TempDir::new("protide_grpc_streaming_test");
        let proto_path = dir.write(
            "test.proto",
            br#"
            syntax = "proto3";
            package test;
            message Empty {}
            message Reply { string msg = 1; }
            service TestService {
              rpc Stream(Empty) returns (stream Reply);
              rpc Unary(Empty) returns (Reply);
            }
            "#,
        );
        let pool = parse_proto_file(&proto_path).unwrap();
        let method_desc = resolve_method(&pool, "test.TestService/Stream").unwrap();
        (dir, method_desc)
    }

    fn encode_reply(method_desc: &prost_reflect::MethodDescriptor, msg: &str) -> Vec<u8> {
        let json = format!(r#"{{"msg":"{}"}}"#, msg);
        let dynamic = DynamicMessage::deserialize(
            method_desc.output(),
            &mut serde_json::Deserializer::from_str(&json),
        )
        .unwrap();
        dynamic.encode_to_vec()
    }

    #[test]
    fn drain_frames_surfaces_decode_failures_instead_of_silently_dropping() {
        let (_dir, method_desc) = test_method_desc();

        let mut buffer = Vec::new();
        // Frame 1: valid, uncompressed.
        buffer.extend_from_slice(&grpc_encode_message(&encode_reply(&method_desc, "hello")));
        // Frame 2: corrupt — claims compression but payload isn't valid gzip,
        // so it must fail to decode rather than vanish silently.
        let garbage = b"not gzip data".to_vec();
        buffer.push(1u8); // compression flag set
        buffer.extend_from_slice(&(garbage.len() as u32).to_be_bytes());
        buffer.extend_from_slice(&garbage);
        // Frame 3: valid, uncompressed.
        buffer.extend_from_slice(&grpc_encode_message(&encode_reply(&method_desc, "world")));

        let mut chunks = Vec::new();
        let mut dropped_frames = 0usize;
        drain_frames(&mut buffer, &method_desc, &mut chunks, &mut dropped_frames);

        // Before the fix, the corrupt frame was silently dropped with no
        // signal at all. Now it must be counted...
        assert_eq!(
            dropped_frames, 1,
            "the corrupt frame must be counted as dropped"
        );
        // ...while the two good frames on either side still decode fine.
        assert_eq!(chunks.len(), 2);
        assert!(chunks[0].contains("hello"));
        assert!(chunks[1].contains("world"));
        assert!(
            buffer.is_empty(),
            "all well-framed bytes should be consumed"
        );
    }

    #[test]
    fn drain_frames_decompresses_gzip_compressed_frames() {
        use flate2::Compression;
        use flate2::write::GzEncoder;
        use std::io::Write;

        let (_dir, method_desc) = test_method_desc();
        let raw = encode_reply(&method_desc, "compressed-hello");

        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(&raw).unwrap();
        let compressed = encoder.finish().unwrap();

        let mut buffer = Vec::new();
        buffer.push(1u8); // compression flag set
        buffer.extend_from_slice(&(compressed.len() as u32).to_be_bytes());
        buffer.extend_from_slice(&compressed);

        let mut chunks = Vec::new();
        let mut dropped_frames = 0usize;
        drain_frames(&mut buffer, &method_desc, &mut chunks, &mut dropped_frames);

        assert_eq!(dropped_frames, 0);
        assert_eq!(chunks.len(), 1);
        assert!(chunks[0].contains("compressed-hello"));
    }

    /// One reply frame, then trailers carrying `grpc-status`.
    struct TrailedBody {
        frame: Option<Vec<u8>>,
        status: Option<&'static str>,
    }

    impl hyper::body::Body for TrailedBody {
        type Data = axum::body::Bytes;
        type Error = std::convert::Infallible;

        fn poll_frame(
            mut self: std::pin::Pin<&mut Self>,
            _cx: &mut std::task::Context<'_>,
        ) -> std::task::Poll<Option<Result<hyper::body::Frame<Self::Data>, Self::Error>>> {
            if let Some(frame) = self.frame.take() {
                return std::task::Poll::Ready(Some(Ok(hyper::body::Frame::data(frame.into()))));
            }
            let Some(status) = self.status.take() else {
                return std::task::Poll::Ready(None);
            };
            let mut trailers = axum::http::HeaderMap::new();
            trailers.insert("grpc-status", status.parse().expect("header value"));
            trailers.insert("grpc-message", "boom".parse().expect("header value"));
            std::task::Poll::Ready(Some(Ok(hyper::body::Frame::trailers(trailers))))
        }
    }

    /// Serve `app` on loopback and return its `http://` base URL.
    async fn serve(app: axum::Router) -> String {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await });
        url
    }

    /// REGRESSION: `grpc-status` was read from headers only, so an error
    /// sent in the trailers, where gRPC puts it, counted as success.
    #[tokio::test]
    async fn a_status_in_the_trailers_is_an_error() {
        let (dir, method_desc) = test_method_desc();
        let frame = grpc_encode_message(&encode_reply(&method_desc, "partial"));
        let app = axum::Router::new().route(
            "/test.TestService/Stream",
            axum::routing::post(move || {
                let body = TrailedBody {
                    frame: Some(frame.clone()),
                    status: Some("13"),
                };
                async move {
                    axum::http::Response::builder()
                        .header("content-type", "application/grpc")
                        .body(axum::body::Body::new(body))
                        .unwrap()
                }
            }),
        );
        let url = serve(app).await;

        let err = execute_server_streaming(
            &url,
            "test.TestService/Stream",
            "{}",
            vec![],
            &dir.path().join("test.proto"),
        )
        .await
        .expect_err("status 13 in the trailers must fail the call");
        assert!(err.contains("13") && err.contains("boom"), "{err}");
    }

    /// REGRESSION: the whole call timeout also covered the body, cutting
    /// every long server stream off. The test build shortens that timeout.
    #[tokio::test]
    async fn a_stream_outlives_the_call_timeout() {
        let (dir, method_desc) = test_method_desc();
        let frame = grpc_encode_message(&encode_reply(&method_desc, "tick"));
        let app = axum::Router::new().route(
            "/test.TestService/Stream",
            axum::routing::post(move || {
                let frame = frame.clone();
                async move {
                    let ticks = futures_util::stream::unfold(0, move |n| {
                        let frame = frame.clone();
                        async move {
                            if n == 2 {
                                return None;
                            }
                            if n == 1 {
                                tokio::time::sleep(CALL_TIMEOUT + CALL_TIMEOUT / 2).await;
                            }
                            Some((Ok::<_, std::convert::Infallible>(frame), n + 1))
                        }
                    });
                    (
                        [("content-type", "application/grpc")],
                        axum::body::Body::from_stream(ticks),
                    )
                }
            }),
        );
        let url = serve(app).await;

        let result = execute_server_streaming(
            &url,
            "test.TestService/Stream",
            "{}",
            vec![],
            &dir.path().join("test.proto"),
        )
        .await
        .expect("a slow stream must not time out");
        assert_eq!(result.chunks.len(), 2);
    }

    /// REGRESSION: every stream reported a hard coded 1000 ms.
    #[tokio::test]
    async fn a_stream_reports_how_long_it_took() {
        const DELAY: Duration = Duration::from_millis(150);
        let (dir, method_desc) = test_method_desc();
        let frame = grpc_encode_message(&encode_reply(&method_desc, "late"));

        let app = axum::Router::new().route(
            "/test.TestService/Stream",
            axum::routing::post(move || {
                let frame = frame.clone();
                async move {
                    tokio::time::sleep(DELAY).await;
                    ([("content-type", "application/grpc")], frame)
                }
            }),
        );
        let url = serve(app).await;

        let result = tokio::time::timeout(
            Duration::from_secs(5),
            execute_server_streaming(
                &url,
                "test.TestService/Stream",
                "{}",
                vec![],
                &dir.path().join("test.proto"),
            ),
        )
        .await
        .unwrap()
        .unwrap();

        assert_eq!(result.chunks.len(), 1);
        assert!(result.elapsed >= DELAY, "{:?}", result.elapsed);
    }

    #[tokio::test]
    async fn a_unary_call_decodes_its_reply() {
        let (dir, method_desc) = test_method_desc();
        let frame = grpc_encode_message(&encode_reply(&method_desc, "hello"));
        let app = axum::Router::new().route(
            "/test.TestService/Unary",
            axum::routing::post(move || {
                let body = TrailedBody {
                    frame: Some(frame.clone()),
                    status: Some("0"),
                };
                async move {
                    axum::http::Response::builder()
                        .header("content-type", "application/grpc")
                        .body(axum::body::Body::new(body))
                        .unwrap()
                }
            }),
        );
        let url = serve(app).await;

        let (json, _) = super::super::execute_unary(
            &url,
            "test.TestService/Unary",
            "{}",
            vec![],
            &dir.path().join("test.proto"),
        )
        .await
        .expect("an OK unary call succeeds");
        assert!(json.contains("hello"), "{json}");
    }
}
