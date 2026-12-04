//! One gRPC call of any streaming type, run to a response for the panel.

use super::*;
use protide_core::protocols::grpc::{self, StreamingResult};
use std::path::Path;
use std::time::Duration;

/// Splits the gRPC message editor content into multiple messages for
/// client streaming and bidi calls. Messages are separated by a line
/// containing only `---` (matching the delimiter already used to join
/// streaming response chunks); an editor holding one message with no
/// delimiter behaves exactly as before (one message).
fn split_grpc_messages(raw: &str) -> Vec<String> {
    let mut messages = Vec::new();
    let mut current = String::new();
    for line in raw.lines() {
        if line.trim() == "---" {
            let msg = current.trim().to_string();
            if !msg.is_empty() {
                messages.push(msg);
            }
            current.clear();
        } else {
            current.push_str(line);
            current.push('\n');
        }
    }
    let msg = current.trim().to_string();
    if !msg.is_empty() {
        messages.push(msg);
    }
    messages
}

fn grpc_headers() -> Vec<(String, String)> {
    vec![
        (
            "content-type".to_string(),
            "application/grpc+json".to_string(),
        ),
        ("grpc-status".to_string(), "0".to_string()),
    ]
}

/// The response of a call that answers once (unary, client streaming).
fn single_response((body, elapsed): (String, Duration)) -> ResponseData {
    ResponseData {
        status: 200,
        status_text: "OK".to_string(),
        headers: grpc_headers(),
        size: body.len(),
        body,
        time: elapsed,
    }
}

/// The response of a call that streams back (server streaming, bidi),
/// labelled `kind` in its status text.
fn streamed_response(streaming: StreamingResult, kind: &str) -> ResponseData {
    let body = streaming.chunks.join("\n---\n");
    let mut headers = grpc_headers();
    headers.push(("x-streaming".to_string(), "true".to_string()));
    let status_text = if streaming.dropped_frames > 0 {
        headers.push((
            "x-dropped-frames".to_string(),
            streaming.dropped_frames.to_string(),
        ));
        format!(
            "OK ({}, {} frame(s) dropped)",
            kind, streaming.dropped_frames
        )
    } else {
        format!("OK ({})", kind)
    };
    ResponseData {
        status: 200,
        status_text,
        headers,
        size: body.len(),
        body,
        time: streaming.elapsed,
    }
}

/// The response shown for a call that failed; `body` names what failed.
pub(super) fn grpc_error_response(body: String) -> ResponseData {
    tracing::error!("{}", body);
    ResponseData {
        status: 0,
        status_text: "Error".to_string(),
        headers: vec![],
        body,
        time: Duration::ZERO,
        size: 0,
    }
}

/// Run `method` to a response, or to the error text to show in its place.
/// Blocking: runs on the request thread until done or `cancel`.
pub(super) fn call_grpc(
    cancel: &CancelToken,
    url: &str,
    method: &GrpcMethodInfo,
    message: &str,
    metadata: Vec<(String, String)>,
    proto_path: &Path,
) -> Result<ResponseData, String> {
    let name = method.full_name.as_str();
    match method.streaming_type {
        GrpcStreamingType::Unary => run_cancellable(
            cancel,
            grpc::execute_unary(url, name, message, metadata, proto_path),
        )
        .map(single_response)
        .map_err(|e| format!("gRPC Error: {}", e)),
        GrpcStreamingType::ServerStreaming => run_cancellable(
            cancel,
            grpc::execute_server_streaming(url, name, message, metadata, proto_path),
        )
        .map(|s| streamed_response(s, "streaming"))
        .map_err(|e| format!("gRPC Streaming Error: {}", e)),
        GrpcStreamingType::ClientStreaming => run_cancellable(
            cancel,
            grpc::execute_client_streaming(
                url,
                name,
                split_grpc_messages(message),
                metadata,
                proto_path,
            ),
        )
        .map(single_response)
        .map_err(|e| format!("gRPC Streaming Error: {}", e)),
        GrpcStreamingType::BidiStreaming => run_cancellable(
            cancel,
            grpc::execute_bidi_streaming(
                url,
                name,
                split_grpc_messages(message),
                metadata,
                proto_path,
            ),
        )
        .map(|s| streamed_response(s, "bidi"))
        .map_err(|e| format!("gRPC Bidi Error: {}", e)),
    }
}
