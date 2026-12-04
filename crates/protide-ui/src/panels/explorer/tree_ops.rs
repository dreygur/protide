use super::*;
use gpui::Context;
use std::path::Path;

/// Why a rename was refused.
#[derive(Debug, PartialEq, Eq)]
enum RenameRefusal {
    /// The name holds a separator or is `.`/`..`, so it would leave the folder.
    NotAName,
    /// Another file or folder already has the name.
    Taken,
}

impl RenameRefusal {
    fn message(&self, old_name: &str, new_name: &str) -> String {
        match self {
            Self::NotAName => format!(
                "Cannot rename '{old_name}' to '{new_name}': a name cannot hold '/' or '\\', or be '.' or '..'."
            ),
            Self::Taken => format!(
                "Cannot rename '{old_name}' to '{new_name}': a file or folder with that name already exists."
            ),
        }
    }
}

/// Whether `dir` holds an entry named exactly `name`, byte for byte.
fn has_exact_entry(dir: &Path, name: &str) -> bool {
    fs::read_dir(dir).is_ok_and(|entries| {
        entries
            .flatten()
            .any(|e| e.file_name().to_string_lossy() == name)
    })
}

/// Where `old_path` goes when renamed to `new_name`, staying in its folder.
/// On a case insensitive disk `Foo` exists once `foo` does, so a rename
/// that only changes case is a conflict only when an entry spelled exactly
/// `new_name` is there too.
fn rename_target(old_path: &Path, new_name: &str) -> Result<PathBuf, RenameRefusal> {
    if new_name.contains(['/', '\\']) || matches!(new_name, "." | "..") {
        return Err(RenameRefusal::NotAName);
    }
    let parent = old_path.parent().ok_or(RenameRefusal::NotAName)?;
    let new_path = parent.join(new_name);
    let old_name = old_path.file_name().unwrap_or_default().to_string_lossy();
    let case_only = old_name.to_lowercase() == new_name.to_lowercase();
    if new_path.exists() && !(case_only && !has_exact_entry(parent, new_name)) {
        return Err(RenameRefusal::Taken);
    }
    Ok(new_path)
}

impl ExplorerPanel {
    /// Delete a collection item - shows confirm modal in MainWindow.
    pub(super) fn delete_collection_item(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let filename = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let message = if path.is_dir() {
            format!("Delete folder '{}' and all its contents?", filename)
        } else {
            format!("Delete '{}'?", filename)
        };
        if let Some(win) = self.main_window.upgrade() {
            win.update(cx, |win, cx| {
                win.show_confirm_delete("Confirm Delete", message, path, cx);
            });
        }
        self.context_menu = None;
        cx.notify();
    }

    /// Called by MainWindow when user confirms deletion.
    pub fn execute_delete(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let result = if path.is_dir() {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        match result {
            Ok(_) => {
                info!("Deleted: {}", path.display());
                self.refresh_collections(cx);
            }
            Err(e) => warn!("Delete failed {}: {}", path.display(), e),
        }
    }

    /// Start renaming a collection item
    pub(super) fn start_rename_item(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.rename_text = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let n = self.rename_text.chars().count();
        self.rename_selection = 0..n;
        self.rename_is_selecting = false;
        self.renaming_item = Some(path);
        self.context_menu = None;
        cx.notify();
    }

    /// Complete the rename operation
    pub(super) fn complete_rename(&mut self, cx: &mut Context<Self>) {
        if let Some(old_path) = self.renaming_item.take() {
            let new_name = self.rename_text.trim();
            let old_name = old_path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if !new_name.is_empty() && new_name != old_name {
                match rename_target(&old_path, new_name) {
                    Ok(new_path) => match fs::rename(&old_path, &new_path) {
                        Ok(_) => {
                            info!("Renamed: {} to {}", old_name, new_name);
                            self.refresh_collections(cx);
                        }
                        Err(e) => error!("Rename failed {} to {}: {}", old_name, new_name, e),
                    },
                    Err(refusal) => {
                        let message = refusal.message(&old_name, new_name);
                        error!("{message}");
                        if let Some(win) = self.main_window.upgrade() {
                            win.update(cx, |win, cx| {
                                win.show_modal("Rename Failed", message, cx);
                            });
                        }
                    }
                }
            }
        }
        self.rename_text.clear();
        self.rename_selection = 0..0;
        self.rename_is_selecting = false;
        cx.notify();
    }

    /// Cancel the rename operation
    pub(super) fn cancel_rename(&mut self, cx: &mut Context<Self>) {
        self.renaming_item = None;
        self.rename_text.clear();
        self.rename_selection = 0..0;
        self.rename_is_selecting = false;
        cx.notify();
    }

    /// Close context menu
    pub(super) fn close_context_menu(&mut self, cx: &mut Context<Self>) {
        self.context_menu = None;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    // FIXED: a case only rename hit `exists()` on a case insensitive disk and
    // was refused, while `../x` or `a/b` moved the file out of its folder.
    #[test]
    fn a_rename_allows_case_changes_and_stays_in_the_folder() {
        let tmp = TempDir::new("rename-check");
        let old = tmp.write("users.http", "GET https://a.test\n");
        tmp.write("other.http", "GET https://b.test\n");

        assert_eq!(
            rename_target(&old, "Users.http"),
            Ok(tmp.path().join("Users.http"))
        );
        assert_eq!(rename_target(&old, "other.http"), Err(RenameRefusal::Taken));
        for name in ["../x.http", "a/b.http", "a\\b.http", ".."] {
            assert_eq!(
                rename_target(&old, name),
                Err(RenameRefusal::NotAName),
                "{name}"
            );
        }
    }
}
