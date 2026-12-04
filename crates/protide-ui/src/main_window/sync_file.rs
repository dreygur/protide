//! A workspace file a peer changed: written to disk, unless the local copy
//! is newer, which is then sent back so every node converges on it.

use super::*;
use gpui::Context;
use std::path::Path;

/// Deletes `path`, or writes `content` there, as a peer's change says.
fn apply_synced_file(path: &Path, content: &str, deleted: bool) -> std::io::Result<()> {
    if deleted {
        return std::fs::remove_file(path);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, content)
}

/// Whether the file at `path` changed after `timestamp_ms` (ms since the
/// epoch), the time a peer wrote its version. A missing file is not newer.
fn local_is_newer(path: &Path, timestamp_ms: u64) -> bool {
    std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|mtime| mtime.duration_since(std::time::UNIX_EPOCH).ok())
        .is_some_and(|mtime| mtime.as_millis() > u128::from(timestamp_ms))
}

impl MainWindow {
    /// Applies a peer's change to `relative_path`, logging what happened.
    /// Returns whether the workspace on disk may have changed.
    pub(super) fn receive_file(
        &mut self,
        relative_path: &str,
        content: &str,
        deleted: bool,
        timestamp_ms: u64,
        cx: &mut Context<Self>,
    ) -> bool {
        let workspace = self.explorer.read(cx).workspace_path().cloned();
        let full_path = workspace
            .as_deref()
            .and_then(|w| protide_core::workspace::synced_file_path(w, relative_path));
        let Some(workspace) = workspace else {
            return false;
        };
        let Some(full_path) = full_path else {
            let refused = format!("[sync] refused a file outside the workspace: {relative_path}");
            self.console_panel.update(cx, |panel, cx| {
                panel.log(ConsoleEntry::warning(refused), cx)
            });
            return false;
        };
        let entry = if local_is_newer(&full_path, timestamp_ms) {
            self.keep_local_file(&workspace, &full_path, relative_path)
        } else {
            self.explorer.update(cx, |exp, _| {
                exp.sync_skip_paths.insert(full_path.clone());
            });
            let action = if deleted { "deleted" } else { "synced" };
            match apply_synced_file(&full_path, content, deleted) {
                Ok(()) => ConsoleEntry::team(format!("[sync] {action} {relative_path}")),
                Err(e) => {
                    ConsoleEntry::warning(format!("[sync] could not write {relative_path}: {e}"))
                }
            }
        };
        self.console_panel
            .update(cx, |panel, cx| panel.log(entry, cx));
        true
    }

    /// Keeps a local file newer than the peer's version and sends it to the
    /// peers instead, so every node converges on the newer edit.
    fn keep_local_file(
        &mut self,
        workspace: &Path,
        path: &Path,
        relative_path: &str,
    ) -> ConsoleEntry {
        match std::fs::read_to_string(path) {
            Ok(content) => {
                self.broadcast_workspace_file(workspace, path, content, false);
                ConsoleEntry::team(format!(
                    "[sync] kept the local edit of {relative_path}, newer than the peer's"
                ))
            }
            Err(e) => ConsoleEntry::warning(format!("[sync] could not read {relative_path}: {e}")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::apply_synced_file;
    use crate::test_support::TempDir;

    // FIXED: a failed write of a synced file was dropped and logged as synced.
    #[test]
    fn a_failed_synced_write_is_reported() {
        let tmp = TempDir::new("synced-write");
        let blocker = tmp.write("file", "");
        let inside_a_file = blocker.join("req.http");
        assert!(apply_synced_file(&inside_a_file, "GET /", false).is_err());
    }
}
