//! Walks a collection directory for the exporters.

use std::fs::{self, DirEntry};
use std::path::Path;

use http_parser::Request;

use super::ExportError;
use crate::HTTP_EXT;

/// Entries of `dir` without dotfiles, folders first, then by lowercase name.
pub(super) fn visible_entries(dir: &Path) -> Result<Vec<DirEntry>, ExportError> {
    let read = fs::read_dir(dir).map_err(|source| ExportError::ReadDir {
        path: dir.to_path_buf(),
        source,
    })?;
    let mut entries: Vec<DirEntry> = read
        .filter_map(|entry| {
            entry
                .inspect_err(|e| tracing::warn!("Skipping an entry of {}: {e}", dir.display()))
                .ok()
        })
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .collect();
    entries.sort_by_key(|e| {
        (
            !e.path().is_dir(),
            e.file_name().to_string_lossy().to_lowercase(),
        )
    });
    Ok(entries)
}

/// The requests in an .http file, `None` for any other file. An .http file
/// that cannot be read or parsed is recorded in `skipped`, relative to
/// `root`, so the export says what it left out.
pub(super) fn read_requests(
    root: &Path,
    path: &Path,
    skipped: &mut Vec<String>,
) -> Option<Vec<Request>> {
    if path.extension().and_then(|e| e.to_str()) != Some(HTTP_EXT) {
        return None;
    }
    let shown = path.strip_prefix(root).unwrap_or(path).display();
    let parsed = fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|content| http_parser::parse(&content).map_err(|e| e.to_string()));
    match parsed {
        Ok(requests) => Some(requests),
        Err(e) => {
            skipped.push(format!("{shown} ({e})"));
            None
        }
    }
}

/// One line naming every skipped file, if any.
pub(super) fn skipped_note(skipped: &[String]) -> Option<String> {
    (!skipped.is_empty()).then(|| format!("Skipped files: {}", skipped.join("; ")))
}
