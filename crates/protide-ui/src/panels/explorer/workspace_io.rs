use super::import_write::{merge_environments, write_requests};
use super::util::sanitize_filename;
use super::*;
use gpui::Context;
use std::path::Path;

impl ExplorerPanel {
    pub fn import_collection(&mut self, cx: &mut Context<Self>) {
        file_dialog::prompt(
            cx,
            Pick::File,
            |d| {
                let d = d
                    .set_title("Import Collection")
                    .add_filter(
                        "All Supported",
                        &["json", "yaml", "yml", "bru", "txt", "curl"],
                    )
                    .add_filter("Postman Collection", &["json"])
                    .add_filter("OpenAPI/Swagger", &["json", "yaml", "yml"])
                    .add_filter("Bruno Collection", &["bru"])
                    .add_filter("cURL Command", &["txt", "curl"]);
                match last_paths::last_dir("import_collection") {
                    Some(dir) => d.set_directory(dir),
                    None => d,
                }
            },
            |this, file_path, cx| {
                last_paths::save_last_dir("import_collection", &file_path);
                let (title, msg) = match this.import_file(&file_path, cx) {
                    Ok(msg) => ("Import Complete", msg),
                    Err(e) => {
                        error!("Import failed: {}", e);
                        ("Import Failed", e)
                    }
                };
                if let Some(win) = this.main_window.upgrade() {
                    win.update(cx, |win, cx| win.show_modal(title, &msg, cx));
                }
                cx.notify();
            },
        );
    }

    /// Read and import `file_path`; a file that cannot be read is an error
    /// to show like any other, never silently ignored.
    pub(super) fn import_file(
        &mut self,
        file_path: &Path,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let content = fs::read_to_string(file_path)
            .map_err(|e| format!("Failed to read {}: {e}", file_path.display()))?;
        self.apply_import(&content, file_path, cx)
    }

    /// Import `content` next to `file_path`, or into the open workspace, and
    /// return the summary to show.
    fn apply_import(
        &mut self,
        content: &str,
        file_path: &Path,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let result = protide_core::import::import(content).map_err(|e| e.to_string())?;
        let output_dir = self
            .workspace_path
            .clone()
            .or_else(|| file_path.parent().map(|p| p.to_path_buf()))
            .unwrap_or_else(|| PathBuf::from("."));
        let collection_dir = match &result.name {
            Some(name) => output_dir.join(sanitize_filename(name)),
            None => output_dir.clone(),
        };
        let created = write_requests(&result, &collection_dir)?;

        // Environments live with the workspace the import ends up in.
        let env_root = self
            .workspace_path
            .clone()
            .unwrap_or_else(|| collection_dir.clone());
        let mut envs = match self.workspace_path {
            Some(_) => self.env_state.clone(),
            None => EnvironmentState::load(&env_root),
        };
        merge_environments(&mut envs, &result.environments);
        envs.save(&env_root).map_err(|e| {
            format!(
                "Failed to save environments for {}: {}",
                env_root.display(),
                e
            )
        })?;

        if self.workspace_path.is_some() {
            self.env_state = envs;
            self.collection_items = self.scan_directory(&output_dir);
        } else {
            self.load_collection_from_path(collection_dir, cx);
        }
        info!("Imported {} request(s)", created);
        let mut msg = format!("Imported {} request(s).", created);
        if !result.environments.is_empty() {
            msg.push_str(&format!(
                " Added {} environment(s).",
                result.environments.len()
            ));
        }
        if !result.warnings.is_empty() {
            msg.push_str(&format!(
                "\n\n{} warning(s):\n{}",
                result.warnings.len(),
                result.warnings.join("\n")
            ));
        }
        Ok(msg)
    }

    pub(super) fn run_collection_folder(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let env_vars: std::collections::HashMap<String, String> = self
            .env_state
            .active()
            .map(|e| {
                e.variables
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            })
            .unwrap_or_default();
        if let Some(win) = self.main_window.upgrade() {
            self.context_menu = None;
            cx.notify();
            win.update(cx, |win, cx| win.open_runner(path, env_vars, cx));
        }
    }

    pub(super) fn export_openapi_folder(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.context_menu = None;
        cx.notify();
        file_dialog::prompt(
            cx,
            Pick::Save,
            |d| {
                d.set_title("Export OpenAPI 3.0")
                    .add_filter("JSON", &["json"])
                    .set_file_name("openapi.json")
            },
            move |this, save_path, cx| {
                let (title, msg) = match protide_core::export::export_openapi(&path) {
                    Ok(content) => match std::fs::write(&save_path, &content) {
                        Ok(_) => {
                            info!("Exported OpenAPI to: {}", save_path.display());
                            (
                                "Export Complete",
                                format!("OpenAPI spec saved to {}", save_path.display()),
                            )
                        }
                        Err(e) => ("Export Failed", format!("Failed to write file: {}", e)),
                    },
                    Err(e) => ("Export Failed", e.to_string()),
                };
                if let Some(win) = this.main_window.upgrade() {
                    win.update(cx, |win, cx| win.show_modal(title, msg, cx));
                }
            },
        );
    }

    pub fn export_docs(&mut self, cx: &mut Context<Self>) {
        let Some(workspace) = self.workspace_path.clone() else {
            return;
        };
        file_dialog::prompt(
            cx,
            Pick::Save,
            |d| {
                d.set_title("Export API Documentation")
                    .add_filter("Markdown", &["md"])
                    .add_filter("HTML", &["html"])
                    .set_file_name("api-docs.md")
            },
            move |this, save_path, cx| {
                let is_html = save_path.extension().and_then(|e| e.to_str()) == Some("html");
                let format = if is_html {
                    protide_core::export::ExportFormat::Html
                } else {
                    protide_core::export::ExportFormat::Markdown
                };
                let (title, msg) = match protide_core::export::export_collection(&workspace, format)
                {
                    Ok(content) => match std::fs::write(&save_path, &content) {
                        Ok(_) => {
                            info!("Exported docs to: {}", save_path.display());
                            (
                                "Export Complete",
                                format!("Documentation saved to {}", save_path.display()),
                            )
                        }
                        Err(e) => ("Export Failed", format!("Failed to write file: {}", e)),
                    },
                    Err(e) => ("Export Failed", e.to_string()),
                };
                if let Some(win) = this.main_window.upgrade() {
                    win.update(cx, |win, cx| win.show_modal(title, msg, cx));
                }
            },
        );
    }
}
