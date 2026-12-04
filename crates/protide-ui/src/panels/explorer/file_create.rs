use super::*;
use gpui::Context;
use std::io::{ErrorKind, Write};
use std::path::Path;

const HTTP_EXT: &str = "http";
const NEW_REQUEST_BODY: &str =
    "### New Request\n# @name new-request\n\nGET https://api.example.com\n";

/// Write a new request where the save dialog pointed. The dialog confirmed
/// overwriting only the name it showed: once `.http` is appended, the file
/// is a different one, so an existing file there is refused, not replaced.
fn write_new_request(picked: &Path) -> Result<PathBuf, String> {
    let fail = |path: &Path, e: std::io::Error| format!("Failed to create {}: {e}", path.display());
    if picked.extension().is_some_and(|e| e == HTTP_EXT) {
        fs::write(picked, NEW_REQUEST_BODY).map_err(|e| fail(picked, e))?;
        return Ok(picked.to_path_buf());
    }
    let path = picked.with_extension(HTTP_EXT);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|e| match e.kind() {
            ErrorKind::AlreadyExists => format!("{} already exists.", path.display()),
            _ => fail(&path, e),
        })?;
    file.write_all(NEW_REQUEST_BODY.as_bytes())
        .map_err(|e| fail(&path, e))?;
    Ok(path)
}

/// `stem-copy.http` beside `source`, or `stem-copy-2.http` and so on,
/// whichever is free, so a clone never overwrites a file.
fn copy_path(source: &Path) -> Option<PathBuf> {
    let parent = source.parent()?;
    let stem = source
        .file_stem()
        .map_or_else(|| "request".into(), |s| s.to_string_lossy());
    (1..)
        .map(|n| match n {
            1 => parent.join(format!("{stem}-copy.{HTTP_EXT}")),
            _ => parent.join(format!("{stem}-copy-{n}.{HTTP_EXT}")),
        })
        .find(|path| !path.exists())
}

impl ExplorerPanel {
    /// Shared tail of both New Request dialogs.
    fn finish_new_request(&mut self, picked: PathBuf, cx: &mut Context<Self>) {
        last_paths::save_last_dir("new_request", &picked);
        last_paths::save_last_dir("save_request", &picked);
        match write_new_request(&picked) {
            Ok(path) => {
                info!("Created: {}", path.display());
                if let Some(workspace) = &self.workspace_path
                    && path.starts_with(workspace)
                {
                    self.collection_items = self.scan_directory(workspace);
                }
                self.open_request(path, None, cx);
            }
            Err(message) => {
                error!("{message}");
                if let Some(win) = self.main_window.upgrade() {
                    win.update(cx, |win, cx| win.show_modal("Create Failed", message, cx));
                }
            }
        }
    }

    pub fn create_new_request(&mut self, cx: &mut Context<Self>) {
        let default_dir = self.workspace_path.clone().or_else(dirs::home_dir);
        let start_dir = last_paths::last_dir("new_request")
            .or_else(|| last_paths::last_dir("save_request"))
            .or(default_dir);
        file_dialog::prompt(
            cx,
            Pick::Save,
            move |d| {
                let d = d
                    .set_title("Create New Request")
                    .set_file_name("new-request.http")
                    .add_filter("HTTP Request", &[HTTP_EXT]);
                match start_dir {
                    Some(dir) => d.set_directory(dir),
                    None => d,
                }
            },
            |this, path, cx| this.finish_new_request(path, cx),
        );
    }

    pub(super) fn clone_file(&mut self, source_path: PathBuf, cx: &mut Context<Self>) {
        let content = match fs::read_to_string(&source_path) {
            Ok(c) => c,
            Err(e) => {
                error!("Failed to read {}: {}", source_path.display(), e);
                return;
            }
        };
        let Some(new_path) = copy_path(&source_path) else {
            return;
        };
        match fs::write(&new_path, &content) {
            Ok(_) => {
                info!("Cloned: {}", new_path.display());
                if let Some(workspace) = &self.workspace_path
                    && new_path.starts_with(workspace)
                {
                    self.collection_items = self.scan_directory(workspace);
                }
                self.open_request(new_path, None, cx);
            }
            Err(e) => {
                error!("Failed to clone: {}", e);
                cx.notify();
            }
        }
    }

    pub(super) fn create_new_file_in_folder(
        &mut self,
        folder_path: PathBuf,
        cx: &mut Context<Self>,
    ) {
        file_dialog::prompt(
            cx,
            Pick::Save,
            move |d| {
                d.set_title("Create New Request")
                    .set_file_name("new-request.http")
                    .set_directory(&folder_path)
                    .add_filter("HTTP Request", &[HTTP_EXT])
            },
            |this, path, cx| this.finish_new_request(path, cx),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TempDir;

    // FIXED: typing `x` in the dialog wrote `x.http` over an existing file
    // the dialog never asked about.
    #[test]
    fn an_appended_extension_never_overwrites_a_file() {
        let tmp = TempDir::new("new-request");
        let mine = tmp.write("x.http", "GET https://mine.test\n");

        assert!(write_new_request(&tmp.path().join("x")).is_err());
        assert_eq!(
            fs::read_to_string(&mine).unwrap(),
            "GET https://mine.test\n"
        );
        assert_eq!(
            write_new_request(&tmp.path().join("y")),
            Ok(tmp.path().join("y.http"))
        );
    }

    #[test]
    fn a_clone_takes_the_first_free_copy_name() {
        let tmp = TempDir::new("clone-name");
        let source = tmp.write("users.http", "GET https://a.test\n");
        assert_eq!(copy_path(&source), Some(tmp.join("users-copy.http")));
        tmp.write("users-copy.http", "");
        assert_eq!(copy_path(&source), Some(tmp.join("users-copy-2.http")));
    }
}
