//! Why a gRPC call, or loading its proto, failed.

use crate::execution::Interrupted;

/// A failed gRPC call or proto load, worded for the user.
#[derive(Debug, thiserror::Error)]
pub enum GrpcError {
    /// Cancelled, or the request runtime could not start.
    #[error(transparent)]
    Interrupted(#[from] Interrupted),
    /// The proto file does not compile.
    #[error("Proto compile error: {0}")]
    Compile(#[source] protox::Error),
    /// The compiled descriptors do not form a valid pool.
    #[error("Descriptor pool error: {0}")]
    Descriptors(#[source] prost_reflect::DescriptorError),
    /// A method name without the `/` between service and method.
    #[error("Invalid method name '{0}': missing '/'")]
    MethodName(String),
    /// The proto has no such service.
    #[error("Service not found: '{0}'")]
    NoService(String),
    /// The service has no such method.
    #[error("Method not found: '{0}'")]
    NoMethod(String),
    /// The method's streaming kind does not match the call.
    #[error("Method is not {0}")]
    WrongKind(&'static str),
    /// A streaming call needs at least one message.
    #[error("No messages to send")]
    NoMessages,
    /// A message that does not fit the method's input type.
    #[error("JSON parse error: {0}")]
    Input(#[source] serde_json::Error),
    /// The HTTP/2 client could not be built.
    #[error("Client build error: {0}")]
    Client(#[source] reqwest::Error),
    /// The call could not be sent.
    #[error("gRPC request failed: {0}")]
    Send(#[source] reqwest::Error),
    /// The reply stream broke off.
    #[error("Read error: {0}")]
    Read(String),
    /// The server answered with a non zero `grpc-status`.
    #[error("gRPC error status {code}: {message}")]
    Status { code: u32, message: String },
    /// A reply shorter than its 5 byte frame header.
    #[error("gRPC response too short ({0} bytes, need at least 5)")]
    TooShort(usize),
    /// A reply frame cut off before its declared length.
    #[error("Incomplete gRPC response (got {got} bytes, expected {expected})")]
    Incomplete { got: usize, expected: usize },
    /// A compressed frame that does not decompress.
    #[error("gRPC gzip decompress error: {0}")]
    Gzip(#[source] std::io::Error),
    /// A reply that does not decode as the method's output type.
    #[error("Protobuf decode error: {0}")]
    Decode(#[source] prost::DecodeError),
    /// A decoded reply that does not serialize to JSON.
    #[error("JSON serialize error: {0}")]
    Serialize(#[source] serde_json::Error),
}
