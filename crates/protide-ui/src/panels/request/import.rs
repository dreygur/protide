use super::super::request_types::CONTENT_TYPE;
use super::*;
use gpui::{Context, Window};

impl RequestPanel {
    /// Open the import dialog empty, whatever an earlier import left in it.
    pub(super) fn open_import_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.import_modal_open = true;
        self.import_text.clear();
        self.import_error = None;
        self.import_editor
            .update(cx, |s, cx| s.set_value("", window, cx));
        cx.notify();
    }

    /// Close the import dialog and drop its text and error.
    pub(super) fn close_import_modal(&mut self, cx: &mut Context<Self>) {
        self.import_modal_open = false;
        self.import_text.clear();
        self.import_error = None;
        cx.notify();
    }

    pub(super) fn set_import_text(
        &mut self,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.import_editor
            .update(cx, |s, cx| s.set_value(&text, window, cx));
        self.import_text = text;
        self.import_error = None;
        cx.notify();
    }

    pub(super) fn browse_import_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let start_dir = last_paths::last_dir("import_collection").or_else(dirs::home_dir);
        file_dialog::prompt_in(
            window,
            cx,
            Pick::File,
            move |d| {
                let d = d
                    .set_title("Import Collection")
                    .add_filter(
                        "All Supported",
                        &["json", "yaml", "yml", "bru", "txt", "curl"],
                    )
                    .add_filter("Postman Collection", &["json"])
                    .add_filter("OpenAPI/Swagger", &["json", "yaml", "yml"])
                    .add_filter("Bruno Collection", &["bru"])
                    .add_filter("cURL Command", &["txt", "curl"])
                    .add_filter("All Files", &["*"]);
                match start_dir {
                    Some(dir) => d.set_directory(dir),
                    None => d,
                }
            },
            |this, path, window, cx| {
                last_paths::save_last_dir("import_collection", &path);
                match std::fs::read_to_string(&path) {
                    Ok(content) => {
                        this.set_import_text(content, window, cx);
                    }
                    Err(e) => {
                        this.import_error = Some(format!("Failed to read file: {}", e));
                    }
                }
                cx.notify();
            },
        );
    }

    pub(super) fn execute_import(&mut self, cx: &mut Context<Self>) {
        let editor_content = self.import_editor.read(cx).value().to_string();
        if !editor_content.is_empty() {
            self.import_text = editor_content;
        }
        if self.import_text.trim().is_empty() {
            self.import_error = Some("Please paste a cURL command or request data".to_string());
            cx.notify();
            return;
        }

        match protide_core::import::import(&self.import_text) {
            Ok(result) => {
                if let Some(request) = result.requests.into_iter().next() {
                    // An import is a new request: it must not save over the
                    // request that was open.
                    self.load_from_parsed_request(&request, cx);
                    self.clear_loaded_file(cx);
                    if request.body.is_some() {
                        let is_json = self
                            .headers
                            .iter()
                            .any(|h| h.has_key(CONTENT_TYPE) && h.value.contains("json"));
                        self.body_type = if is_json {
                            BodyType::Json
                        } else {
                            BodyType::Raw
                        };
                    }

                    self.import_modal_open = false;
                    self.import_text.clear();
                    self.import_error = None;
                } else {
                    self.import_error = Some("No request found in import data".to_string());
                }
            }
            Err(e) => {
                self.import_error = Some(e.to_string());
            }
        }
        cx.notify();
    }
}
