//! Why the mock server did not start.

use std::net::SocketAddr;

/// A failed mock server start, worded for the user.
#[derive(Debug, thiserror::Error)]
pub enum MockServerError {
    /// `start` was called on a running server.
    #[error("Server already running")]
    Running,
    /// The server thread could not build its runtime.
    #[error("Failed to create tokio runtime: {0}")]
    Runtime(#[source] std::io::Error),
    /// The port is taken or not allowed; names the address so the user
    /// knows which port to change.
    #[error("Cannot bind {addr}: {source}")]
    Bind {
        addr: SocketAddr,
        source: std::io::Error,
    },
    /// The bound socket would not report its address.
    #[error("Failed to get local address: {0}")]
    LocalAddr(#[source] std::io::Error),
    /// The server thread neither bound nor failed in time.
    #[error("Server startup timeout")]
    Timeout,
}
