//! Protide's business logic: requests, protocols, collections and sync,
//! with no UI. The desktop app, the LSP and the MCP server all build on it.

/// Header name several modules write and match (case insensitively).
pub(crate) const CONTENT_TYPE: &str = "Content-Type";
/// The JSON media type.
pub(crate) const JSON_MIME: &str = "application/json";
/// Extension of a request file in a collection.
pub(crate) const HTTP_EXT: &str = "http";

pub mod chaining;
pub mod codegen;
pub mod collection_runner;
pub mod execution;
pub mod export;
pub mod import;
pub mod mock_server;
pub mod models;
pub mod protocols;
pub mod scripting;
pub mod storage;
pub mod sync;
#[cfg(test)]
mod test_support;
pub mod workspace;
