//! Why a collection or data driven run could not produce a response.

use std::path::PathBuf;
use std::sync::Arc;

use crate::execution::ExecutionError;

/// One request of a run that failed, or a data file that was refused. Clone,
/// because progress events carry it to every listener; the execution error
/// is shared rather than copied for that reason.
#[derive(Debug, Clone, thiserror::Error)]
pub enum RunError {
    /// The file could not be read or parsed.
    #[error("Cannot read {}: {detail}", path.display())]
    Unreadable { path: PathBuf, detail: String },
    /// The request carries a script the user has not trusted.
    #[error(
        "Untrusted script in {}: open the request and send it once to review and trust it",
        path.display()
    )]
    Untrusted { path: PathBuf },
    /// A protocol the runner does not send, such as WebSocket.
    #[error("{protocol} requests are not supported in the collection runner")]
    Unsupported { protocol: String },
    /// A GraphQL request whose body is not JSON after substitution.
    #[error("GraphQL body is not valid JSON: {0}")]
    GraphQlBody(String),
    /// The data file is not usable CSV.
    #[error("{0}")]
    Csv(String),
    /// The request was sent and failed.
    #[error(transparent)]
    Execution(Arc<ExecutionError>),
}

impl From<ExecutionError> for RunError {
    fn from(err: ExecutionError) -> Self {
        Self::Execution(Arc::new(err))
    }
}
