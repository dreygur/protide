use super::super::request_utils::split_grpc_url;
use super::console_log::error_entry;
use super::execution_auth::AuthPart;
use super::init::{DEFAULT_WS_MESSAGE, EMPTY_JSON};
use super::*;
use gpui::Context;
use http_parser::Protocol;

fn mode_protocol(mode: RequestMode) -> Protocol {
    match mode {
        RequestMode::Http => Protocol::Http,
        RequestMode::GraphQL => Protocol::GraphQL,
        RequestMode::WebSocket => Protocol::WebSocket,
        RequestMode::Grpc => Protocol::Grpc,
        RequestMode::Trpc => Protocol::Trpc,
        RequestMode::SocketIo => Protocol::SocketIO,
    }
}

/// Protocol and verb a failed save is logged under.
const SAVE_PROTOCOL: &str = "File";
const SAVE_METHOD: &str = "SAVE";
/// How long the Save button reads "Saved!".
const SAVED_FEEDBACK: std::time::Duration = std::time::Duration::from_millis(1500);

fn non_empty(text: String) -> Option<String> {
    (!text.trim().is_empty()).then_some(text)
}

/// The text a load puts in `mode`'s editor when the file has no body, which
/// a save leaves out again.
fn default_body(mode: RequestMode) -> Option<&'static str> {
    match mode {
        RequestMode::Grpc | RequestMode::Trpc | RequestMode::SocketIo => Some(EMPTY_JSON),
        RequestMode::WebSocket => Some(DEFAULT_WS_MESSAGE),
        RequestMode::Http | RequestMode::GraphQL => None,
    }
}

/// The request block of `path` rewritten to `request`.
fn rewritten(
    path: &std::path::Path,
    index: usize,
    request: &http_parser::Request,
) -> Result<String, String> {
    let old = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    http_parser::replace_request(&old, index, request)
        .ok_or_else(|| format!("request {} is no longer in the file", index + 1))
}

impl RequestPanel {
    /// Save the current request to a .http file. Returns whether it was
    /// written in place; a request without a file opens a save dialog.
    pub fn save_request(&mut self, cx: &mut Context<Self>) -> bool {
        // A reopened file must not ask about scripts the user wrote here.
        self.trust_edited_scripts(cx);
        let request = self.build_request(cx);
        if self.request_mode == RequestMode::Http && self.has_form_files() {
            let warning = "File attachments are not saved; attach them again after reopening";
            self.log_console(ConsoleEntry::warning(warning), cx);
        }

        // Save in place if a file is already loaded: only the loaded request's
        // block is rewritten, every other request in the file is kept as is.
        if let Some(ref path) = self.current_file.clone() {
            let index = self.current_request_index;
            let written = rewritten(path, index, &request).and_then(|content| {
                std::fs::write(path, &content)
                    .map(|_| content)
                    .map_err(|e| e.to_string())
            });
            let content = match written {
                Ok(content) => content,
                Err(e) => {
                    tracing::error!("Not saved: {}: {e}", path.display());
                    let target = path.display().to_string();
                    self.log_console(error_entry(SAVE_PROTOCOL, SAVE_METHOD, &target, e), cx);
                    return false;
                }
            };
            if self.external_change_pending {
                tracing::warn!("Overwrote external changes to {}", path.display());
            }
            tracing::info!("Saved: {}", path.display());
            self.set_loaded_file(path.clone(), index, request, content, cx);
            self.save_feedback = true;
            cx.notify();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SAVED_FEEDBACK).await;
                this.update(cx, |this, cx| {
                    this.save_feedback = false;
                    cx.notify();
                })
                .ok();
            })
            .detach();
            return true;
        }

        // Otherwise open save dialog
        let default_name = if self.url.is_empty() {
            "new-request.http".to_string()
        } else {
            let name = self
                .url
                .split('/')
                .rfind(|s| !s.is_empty() && !s.contains("://") && !s.contains('.'))
                .unwrap_or("request");
            format!("{}.http", name)
        };
        let title = if self.url.is_empty() {
            "New Request"
        } else {
            &self.url
        };
        let content = format!(
            "### {}\n\n{}",
            http_parser::single_line(title),
            request.to_http()
        );

        let start_dir = last_paths::last_dir("save_request").or_else(dirs::home_dir);
        file_dialog::prompt(
            cx,
            Pick::Save,
            move |d| {
                let d = d
                    .set_title("Save Request")
                    .set_file_name(&default_name)
                    .add_filter("HTTP Request", &["http"]);
                match start_dir {
                    Some(dir) => d.set_directory(dir),
                    None => d,
                }
            },
            move |this, path, cx| {
                last_paths::save_last_dir("save_request", &path);
                let path = if path.extension().is_none_or(|ext| ext != "http") {
                    path.with_extension("http")
                } else {
                    path
                };
                if let Err(e) = std::fs::write(&path, &content) {
                    tracing::error!("Failed to save request {}: {}", path.display(), e);
                } else {
                    tracing::info!("Saved: {}", path.display());
                    this.set_loaded_file(path, 0, request, content, cx);
                }
            },
        );
        false
    }

    /// The editor state as a parsed request. Starts from the request loaded
    /// from the file, so annotations the editor does not show (`@name`,
    /// `@description`, `@depends`, `@set`) are kept as they were.
    pub(super) fn build_request(&self, cx: &Context<Self>) -> http_parser::Request {
        let mut req = self.loaded_request.clone().unwrap_or_else(|| {
            http_parser::Request::new(http_parser::HttpMethod::Get, String::new())
        });
        // Only HTTP and tRPC show a method; GraphQL always posts, and the
        // other protocols keep the method word the file used (e.g. GRPC).
        let method = match self.request_mode {
            RequestMode::GraphQL => Some("POST"),
            RequestMode::Http | RequestMode::Trpc => Some(self.method.as_str()),
            _ => None,
        };
        if let Some(m) = method.and_then(http_parser::HttpMethod::from_str) {
            req.method = m;
        }
        req.url = match self.request_mode {
            RequestMode::Trpc => format!("{}{}", self.url, self.trpc_procedure),
            // The picked method, else the one the file named.
            RequestMode::Grpc => {
                let path = self.grpc_method.as_ref().map(|m| m.full_name.as_str());
                match path.or_else(|| split_grpc_url(&req.url).1) {
                    Some(path) => format!("{}/{}", self.url.trim_end_matches('/'), path),
                    None => self.url.clone(),
                }
            }
            _ => self.with_saved_auth_query(self.url.clone()),
        };

        // Only write @protocol when the method alone would not imply it, or
        // when the file already spelled it out.
        let protocol = mode_protocol(self.request_mode);
        let had_protocol = req.meta.protocol.is_some();
        req.meta.protocol = None;
        if had_protocol || req.protocol() != protocol {
            req.meta.protocol = Some(protocol);
        }
        if self.request_mode == RequestMode::Grpc
            && let Some(ref proto_path) = self.grpc_proto_path
        {
            req.meta.proto_path = Some(proto_path.display().to_string());
        }
        if self.request_mode == RequestMode::SocketIo {
            req.meta.sio = self.sio_meta();
        }

        req.headers = self
            .headers
            .iter()
            .filter(|h| !h.key.is_empty())
            .map(|h| http_parser::KeyValue {
                key: h.key.clone(),
                value: h.value.clone(),
                enabled: h.enabled,
            })
            .collect();
        if let Some((key, value)) = self.auth_header() {
            req.headers.push(http_parser::KeyValue::new(key, value));
        }

        // A load fills the protocol editors with their default when the file
        // has no body; that untouched default is not written back as one.
        let body = non_empty(self.generate_body_content(cx));
        let default_only = req.body.is_none()
            && body.is_some()
            && body.as_deref() == default_body(self.request_mode);
        req.body = body.filter(|_| !default_only);
        req.scripts = http_parser::Scripts {
            pre_script: non_empty(self.pre_script_editor.read(cx).value().to_string()),
            post_script: non_empty(self.post_script_editor.read(cx).value().to_string()),
            tests: non_empty(self.tests_editor.read(cx).value().to_string()),
        };
        req
    }

    /// The auth tab as the header it is saved as, if it saves to one.
    fn auth_header(&self) -> Option<(String, String)> {
        match self.auth_part(&|s: &str| s.to_string()) {
            Some(AuthPart::Header(name, value)) => Some((name, value)),
            _ => None,
        }
    }

    /// Build the saved body text for the current mode/body type. GraphQL is
    /// the `{"query", "variables", "operationName"}` object `draft_load.rs`
    /// reads back. A form body is its text fields url encoded, as sent; file
    /// fields cannot be text, so a save warns about them instead. Binary
    /// bodies are read from disk and written as text, lossy for files that
    /// are not UTF8.
    ///
    /// gRPC and tRPC bodies, the Socket.IO payload and the WebSocket message
    /// come from their own editors, which is where a load puts them.
    fn generate_body_content(&self, cx: &Context<Self>) -> String {
        let as_written = |s: &str| s.to_string();
        if self.request_mode == RequestMode::GraphQL {
            return self.graphql_body(&as_written, cx);
        }
        if self.request_mode == RequestMode::Http && self.body_type == BodyType::Form {
            return self.urlencoded_form(&as_written);
        }
        if self.request_mode == RequestMode::Http && self.body_type == BodyType::Binary {
            let Some(path) = &self.binary_file_path else {
                return String::new();
            };
            return match std::fs::read(path) {
                Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                Err(e) => {
                    tracing::warn!("Saving without the body file {}: {e}", path.display());
                    String::new()
                }
            };
        }

        let editor = match self.request_mode {
            RequestMode::Grpc => &self.grpc_message_editor,
            RequestMode::Trpc => &self.trpc_params_editor,
            RequestMode::SocketIo => &self.sio_payload_editor,
            RequestMode::WebSocket => &self.ws_message_editor,
            RequestMode::Http | RequestMode::GraphQL => &self.body_editor,
        };
        editor.read(cx).value().to_string()
    }
}
