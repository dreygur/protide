//! gRPC message encoding/decoding and shared descriptor helpers

use prost_reflect::DescriptorPool;

use super::GrpcError;

/// Bytes before every gRPC message: a compression flag, then the length.
pub(super) const FRAME_HEADER_LEN: usize = 5;

/// Frame `msg_bytes` as one uncompressed gRPC message.
pub(super) fn grpc_encode_message(msg_bytes: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(FRAME_HEADER_LEN + msg_bytes.len());
    buf.push(0u8); // compression flag: not compressed
    buf.extend_from_slice(&(msg_bytes.len() as u32).to_be_bytes());
    buf.extend_from_slice(msg_bytes);
    buf
}

/// The message inside the first frame of `data`, decompressed if needed.
pub(super) fn grpc_decode_message(data: &[u8]) -> Result<Vec<u8>, GrpcError> {
    if data.len() < FRAME_HEADER_LEN {
        return Err(GrpcError::TooShort(data.len()));
    }
    let compressed = data[0] != 0;
    let msg_len = u32::from_be_bytes([data[1], data[2], data[3], data[4]]) as usize;
    let expected = FRAME_HEADER_LEN + msg_len;
    if data.len() < expected {
        return Err(GrpcError::Incomplete {
            got: data.len(),
            expected,
        });
    }
    let payload = &data[FRAME_HEADER_LEN..expected];
    if compressed {
        gzip_decompress(payload)
    } else {
        Ok(payload.to_vec())
    }
}

/// Decompress a gzip-compressed gRPC message payload (`grpc-encoding: gzip`).
fn gzip_decompress(data: &[u8]) -> Result<Vec<u8>, GrpcError> {
    use flate2::read::GzDecoder;
    use std::io::Read;

    let mut decoder = GzDecoder::new(data);
    let mut out = Vec::new();
    decoder.read_to_end(&mut out).map_err(GrpcError::Gzip)?;
    Ok(out)
}

/// Resolve a `MethodDescriptor` from `pool` given `"[pkg.]Service/Method"`.
pub(super) fn resolve_method(
    pool: &DescriptorPool,
    method_full_name: &str,
) -> Result<prost_reflect::MethodDescriptor, GrpcError> {
    let method_path = method_full_name.trim_start_matches('/');
    let (service_name, method_name) = method_path
        .rsplit_once('/')
        .ok_or_else(|| GrpcError::MethodName(method_full_name.to_string()))?;

    let service_desc = pool
        .get_service_by_name(service_name)
        .ok_or_else(|| GrpcError::NoService(service_name.to_string()))?;

    service_desc
        .methods()
        .find(|m| m.name() == method_name)
        .ok_or_else(|| GrpcError::NoMethod(method_name.to_string()))
}
