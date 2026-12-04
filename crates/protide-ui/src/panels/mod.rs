//! Panel components for the dockable layout
//!
//! This module contains the main UI panels:
//! - `ExplorerPanel` - File tree and environment management
//! - `RequestPanel` - HTTP request builder
//! - `ResponsePanel` - Response viewer with syntax highlighting
//! - `RequestHistory` - Request history tracking
//! - `MockServerPanel` - Mock server configuration

mod console;
mod docs;
mod explorer;
pub(crate) mod file_dialog;
mod history;
mod mock_server;
pub mod presence;
mod presence_render;
mod presence_render_flyout;
mod request;
mod request_mode;
mod request_types;
mod request_utils;
mod response;
pub mod runner;

pub use console::{ConsoleEntry, ConsoleEntrySource, ConsolePanel, LogLevel};
pub use docs::DocsPanel;
pub use explorer::{ExplorerAction, ExplorerEvent, ExplorerPanel};
pub use history::RequestHistory;
pub use mock_server::MockServerPanel;
pub use request::{RequestPanel, ScriptTrust, TrustChoice};
pub use request_types::RequestEvent;
pub use response::format_size;
pub use response::{ResponseEvent, ResponsePanel, collapsed_response_strip};
pub use runner::RunnerPanel;
