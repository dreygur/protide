//! gRPC protocol support using prost-reflect for dynamic proto handling

mod grpc_encoding;
mod grpc_streaming;

pub use grpc_streaming::{
    StreamingResult, execute_bidi_streaming, execute_client_streaming, execute_server_streaming,
};

use prost_reflect::DescriptorPool;
use std::path::Path;
use std::time::Duration;

/// gRPC method information
#[derive(Debug, Clone)]
pub struct GrpcMethod {
    pub name: String,
    pub full_name: String,
    pub input_type: String,
    pub output_type: String,
    pub is_client_streaming: bool,
    pub is_server_streaming: bool,
}

/// gRPC service information
#[derive(Debug, Clone)]
pub struct GrpcService {
    pub name: String,
    pub full_name: String,
    pub methods: Vec<GrpcMethod>,
}

/// Parse a .proto file and return a DescriptorPool.
/// Uses protox to compile the file without requiring system protoc.
pub fn parse_proto_file(path: &Path) -> Result<DescriptorPool, String> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let fds = protox::compile([path], [dir]).map_err(|e| format!("Proto compile error: {}", e))?;
    DescriptorPool::from_file_descriptor_set(fds)
        .map_err(|e| format!("Descriptor pool error: {}", e))
}

/// Extract services and methods from a descriptor pool.
pub fn extract_services(pool: &DescriptorPool) -> Vec<GrpcService> {
    pool.services()
        .map(|svc| {
            let methods = svc
                .methods()
                .map(|m| GrpcMethod {
                    name: m.name().to_string(),
                    full_name: m.full_name().to_string(),
                    input_type: m.input().full_name().to_string(),
                    output_type: m.output().full_name().to_string(),
                    is_client_streaming: m.is_client_streaming(),
                    is_server_streaming: m.is_server_streaming(),
                })
                .collect();
            GrpcService {
                name: svc.name().to_string(),
                full_name: svc.full_name().to_string(),
                methods,
            }
        })
        .collect()
}

/// Execute a unary gRPC call.
///
/// `method_full_name` format: `ServiceName/MethodName` or `package.ServiceName/MethodName`
/// (leading slash is optional).
///
/// Returns `(response_json, elapsed)` on success.
pub async fn execute_unary(
    url: &str,
    method_full_name: &str,
    message_json: &str,
    metadata: Vec<(String, String)>,
    proto_path: &Path,
) -> Result<(String, Duration), String> {
    let pool = parse_proto_file(proto_path)?;
    let method_desc = grpc_encoding::resolve_method(&pool, method_full_name)?;
    let messages = [message_json.to_string()];
    grpc_streaming::single_reply(url, method_full_name, &method_desc, &messages, metadata).await
}

#[cfg(test)]
mod tests {
    use super::grpc_encoding::{grpc_decode_message, grpc_encode_message};

    #[test]
    fn test_grpc_encode_decode_roundtrip() {
        let msg = b"hello world";
        let encoded = grpc_encode_message(msg);
        assert_eq!(encoded[0], 0);
        assert_eq!(
            u32::from_be_bytes([encoded[1], encoded[2], encoded[3], encoded[4]]),
            msg.len() as u32
        );
        let decoded = grpc_decode_message(&encoded).unwrap();
        assert_eq!(decoded, msg);
    }

    #[test]
    fn test_grpc_decode_too_short() {
        assert!(grpc_decode_message(&[0, 0, 0]).is_err());
    }
}
