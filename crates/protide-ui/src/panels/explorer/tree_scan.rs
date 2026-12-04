use super::*;
use std::path::Path;
use tracing::debug;

fn request_badge(req: &http_parser::Request) -> String {
    match req.protocol() {
        Protocol::GraphQL => "GQL",
        Protocol::WebSocket => "WS",
        Protocol::Grpc => "GRPC",
        Protocol::SocketIO => "SIO",
        Protocol::Trpc => "TRPC",
        Protocol::Http => req.method.as_str(),
    }
    .to_string()
}

/// Tree row for a .http file. A file holding several requests lists them as
/// children so each one is reachable; a single request file stays one row.
pub(super) fn file_item(path: PathBuf, name: String) -> CollectionItem {
    let blocks = fs::read_to_string(&path)
        .ok()
        .and_then(|c| http_parser::parse_blocks(&c).ok())
        .unwrap_or_default();
    let children: Vec<CollectionItem> = if blocks.len() > 1 {
        blocks
            .iter()
            .enumerate()
            .map(|(i, block)| CollectionItem {
                name: block.label(),
                path: path.clone(),
                is_folder: false,
                children: Vec::new(),
                method: Some(request_badge(&block.request)),
                expanded: false,
                request_index: Some(i),
            })
            .collect()
    } else {
        Vec::new()
    };
    let method = blocks
        .first()
        .filter(|_| children.is_empty())
        .map(|b| request_badge(&b.request));
    CollectionItem {
        name,
        path,
        is_folder: false,
        children,
        method,
        expanded: false,
        request_index: None,
    }
}

/// The tree under `path`. `open` holds the canonical folders being scanned
/// above this one: a symlink back to any of them is a cycle and is skipped,
/// while a symlink to a folder elsewhere still lists normally.
fn scan_tree(path: &Path, open: &mut Vec<PathBuf>) -> Vec<CollectionItem> {
    debug!("Scanning: {}", path.display());
    let Ok(canonical) = fs::canonicalize(path) else {
        return Vec::new();
    };
    if open.contains(&canonical) {
        debug!("Skipping symlink cycle at {}", path.display());
        return Vec::new();
    }
    let Ok(entries) = fs::read_dir(path) else {
        return Vec::new();
    };
    open.push(canonical);
    let mut entries: Vec<_> = entries.filter_map(|e| e.ok()).collect();
    entries.sort_by(|a, b| {
        let a_is_dir = a.path().is_dir();
        let b_is_dir = b.path().is_dir();
        match (a_is_dir, b_is_dir) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.file_name().cmp(&b.file_name()),
        }
    });

    let mut items = Vec::new();
    for entry in entries {
        let entry_path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if entry_path.is_dir() {
            // A folder holding a .http file has a child, so an empty list
            // means nothing worth showing below it.
            let children = scan_tree(&entry_path, open);
            if !children.is_empty() {
                items.push(CollectionItem {
                    name,
                    path: entry_path,
                    is_folder: true,
                    children,
                    method: None,
                    expanded: false,
                    request_index: None,
                });
            }
        } else if entry_path.extension().is_some_and(|ext| ext == "http") {
            items.push(file_item(entry_path, name));
        }
    }
    open.pop();
    items
}

impl ExplorerPanel {
    pub(super) fn scan_directory(&self, path: &Path) -> Vec<CollectionItem> {
        scan_tree(path, &mut Vec::new())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    // FIXED: a symlink to an ancestor folder recursed until the stack blew.
    #[test]
    fn a_symlink_cycle_is_scanned_once() {
        let tmp = TempDir::new("scan-cycle");
        fs::create_dir(tmp.join("api")).unwrap();
        tmp.write("api/a.http", "GET https://a.test\n");
        std::os::unix::fs::symlink(tmp.path(), tmp.path().join("api/loop")).unwrap();

        let items = scan_tree(tmp.path(), &mut Vec::new());
        assert_eq!(items.len(), 1);
        let names: Vec<_> = items[0].children.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["a.http"]);
    }
}
