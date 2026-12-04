//! Why an HTTP or GraphQL request produced no response.

use std::path::PathBuf;

use super::cancel::Interrupted;
use crate::scripting::ScriptError;

/// A request that failed before a response was in hand. Each message is the
/// text the user sees, so the variants keep the detail that explains it.
#[derive(Debug, thiserror::Error)]
pub enum ExecutionError {
    /// Cancelled, or the request runtime could not start.
    #[error(transparent)]
    Interrupted(#[from] Interrupted),
    /// The pre request script failed, so nothing was sent.
    #[error("Pre script error: {0}")]
    PreScript(#[source] ScriptError),
    /// GraphQL variables that do not parse as JSON.
    #[error("Invalid GraphQL variables JSON: {0}")]
    GraphQlVariables(#[source] serde_json::Error),
    /// A method name HTTP does not allow.
    #[error("Invalid HTTP method '{method}': {reason}")]
    Method { method: String, reason: String },
    /// The HTTP client could not be built; the text is its full cause chain.
    #[error("{0}")]
    Client(String),
    /// A multipart file that could not be opened.
    #[error("Failed to attach file '{}': {source}", path.display())]
    Attach {
        path: PathBuf,
        source: std::io::Error,
    },
    /// The URL could not be used at all.
    #[error("Invalid URL '{url}': {detail}")]
    InvalidUrl { url: String, detail: String },
    /// Sending failed; the text is the full cause chain, such as a refused
    /// connection or a timeout.
    #[error("{0}")]
    Send(String),
    /// The response body broke off or could not be decoded.
    #[error("Failed to read response body: {0}")]
    Body(String),
    /// The thread running the request panicked.
    #[error("Request thread panicked")]
    Panicked,
}
