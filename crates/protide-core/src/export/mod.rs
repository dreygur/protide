//! Turns a collection folder into a document someone can read or import
//! elsewhere: Markdown or HTML docs, or an OpenAPI spec.

mod html;
mod markdown;
mod openapi;
mod walk;

pub use markdown::export_collection_markdown;
pub use openapi::export_openapi;

use std::path::{Path, PathBuf};

use crate::JSON_MIME;
use html::markdown_to_html;

/// Title for a collection whose folder name is not valid UTF 8.
const DEFAULT_TITLE: &str = "API Collection";

/// The document title: the collection folder's name.
fn collection_title(root: &Path) -> &str {
    root.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(DEFAULT_TITLE)
}

/// Why an export produced no document. A single unreadable request file is
/// listed in the document instead.
#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("Cannot read directory {}: {source}", path.display())]
    ReadDir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("Failed to serialize the OpenAPI document: {0}")]
    Serialize(#[source] serde_json::Error),
}

/// Document formats for `export_collection`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    /// Plain Markdown, one section per folder.
    Markdown,
    /// The Markdown rendered as a standalone styled page.
    Html,
}

/// What a body looks like from its first character, when no header says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BodyKind {
    Json,
    Xml,
    Text,
}

impl BodyKind {
    /// Guess from the first character that is not whitespace.
    fn of(body: &str) -> Self {
        let trimmed = body.trim_start();
        if trimmed.starts_with('{') || trimmed.starts_with('[') {
            Self::Json
        } else if trimmed.starts_with('<') {
            Self::Xml
        } else {
            Self::Text
        }
    }

    /// The language tag for a fenced code block.
    fn fence_lang(self) -> &'static str {
        match self {
            Self::Json => "json",
            Self::Xml => "xml",
            Self::Text => "text",
        }
    }

    /// The media type an OpenAPI request body is listed under.
    fn content_type(self) -> &'static str {
        match self {
            Self::Json => JSON_MIME,
            Self::Xml => "application/xml",
            Self::Text => "text/plain",
        }
    }
}

/// Export a collection directory to the given format.
/// Returns the document as a String.
pub fn export_collection(root: &Path, format: ExportFormat) -> Result<String, ExportError> {
    let md = export_collection_markdown(root)?;
    Ok(match format {
        ExportFormat::Markdown => md,
        ExportFormat::Html => markdown_to_html(&md),
    })
}
