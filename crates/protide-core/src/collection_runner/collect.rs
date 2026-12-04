//! Finding the requests a collection run makes.

use std::collections::HashSet;
use std::fs::DirEntry;
use std::path::{Path, PathBuf};

use http_parser::Request;

use super::RunError;
use crate::HTTP_EXT;

/// One run entry: a parsed request, or the reason its file gave none.
pub(super) struct Found {
    pub name: String,
    pub path: PathBuf,
    pub request: Result<Request, RunError>,
}

/// The name a request shows in the run: its `@name`, else the file stem,
/// numbered after the first request of a file.
fn request_name(req: &Request, path: &Path, index: usize) -> String {
    if let Some(name) = &req.meta.name {
        return name.clone();
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("request");
    if index == 0 {
        stem.to_string()
    } else {
        format!("{} #{}", stem, index + 1)
    }
}

/// Every request in the file at `path`, or one failed entry naming the file
/// when it cannot be read or parsed.
fn read_file(path: &Path, out: &mut Vec<Found>) {
    let parsed = std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|content| http_parser::parse(&content).map_err(|e| e.to_string()));
    match parsed {
        Ok(requests) => {
            for (i, req) in requests.into_iter().enumerate() {
                out.push(Found {
                    name: request_name(&req, path, i),
                    path: path.to_path_buf(),
                    request: Ok(req),
                });
            }
        }
        Err(e) => out.push(Found {
            name: path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            path: path.to_path_buf(),
            request: Err(RunError::Unreadable {
                path: path.to_path_buf(),
                detail: e,
            }),
        }),
    }
}

/// Walk `dir` once. `seen` holds every folder already walked, by canonical
/// path, so a symlink back to an ancestor cannot recurse forever.
fn collect_dir(dir: &Path, seen: &mut HashSet<PathBuf>, out: &mut Vec<Found>) {
    let Ok(canonical) = dir.canonicalize() else {
        return;
    };
    if !seen.insert(canonical) {
        return;
    }
    let mut entries: Vec<DirEntry> = match std::fs::read_dir(dir) {
        Ok(it) => it.filter_map(|e| e.ok()).collect(),
        Err(_) => return,
    };
    entries.sort_by_key(|e| {
        (
            !e.path().is_dir(),
            e.file_name().to_string_lossy().to_lowercase(),
        )
    });

    for entry in entries {
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if path.is_dir() {
            collect_dir(&path, seen, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some(HTTP_EXT) {
            read_file(&path, out);
        }
    }
}

/// Every request under `dir`, folders first, each level sorted by name.
pub(super) fn collect_requests(dir: &Path) -> Vec<Found> {
    let mut out = Vec::new();
    collect_dir(dir, &mut HashSet::new(), &mut out);
    out
}
