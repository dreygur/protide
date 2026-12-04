//! Why a tRPC call or schema fetch failed.

use crate::execution::Interrupted;

/// A failed tRPC call or schema load, worded for the user.
#[derive(Debug, thiserror::Error)]
pub enum TrpcError {
    /// Cancelled, or the request runtime could not start.
    #[error(transparent)]
    Interrupted(#[from] Interrupted),
    /// The params box does not hold JSON, so nothing was sent.
    #[error("Invalid params JSON: {0}")]
    Params(#[source] serde_json::Error),
    /// The HTTP client could not be built.
    #[error("Failed to build HTTP client: {0}")]
    Client(#[source] reqwest::Error),
    /// The call could not be sent.
    #[error("Request failed: {0}")]
    Send(#[source] reqwest::Error),
    /// The reply body broke off.
    #[error("Failed to read response: {0}")]
    Read(#[source] reqwest::Error),
    /// The reply is not JSON; `preview` is its start, to show what came back.
    #[error("Invalid JSON: {detail}. Body: {preview}")]
    NotJson { detail: String, preview: String },
    /// The server answered with a tRPC error.
    #[error(
        "tRPC error ({code}): {message}{}",
        data.as_ref().map(|d| format!(". Data: {d}")).unwrap_or_default()
    )]
    Server {
        code: i64,
        message: String,
        data: Option<String>,
    },
    /// Neither schema URL answered with success.
    #[error(
        "No schema endpoint responded. Add procedures manually: select Q or M, type the procedure name (for example users.getAll), and press +."
    )]
    NoSchema,
    /// A schema file or reply that is not JSON.
    #[error("Invalid JSON: {0}")]
    SchemaJson(#[source] serde_json::Error),
    /// Schema JSON in none of the shapes the parser knows.
    #[error(
        "No recognised procedure format in schema JSON. Expected 'procedures' key, nested router object, flat string map, or array."
    )]
    UnknownSchema,
}
