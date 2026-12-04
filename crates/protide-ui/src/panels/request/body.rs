use super::super::request_types::CONTENT_TYPE;
use super::*;
use gpui::{Context, Window};

impl RequestPanel {
    /// Queue editor text for the next render, which has the `Window` that
    /// `set_value` needs. The last write per target wins: queuing the same
    /// target twice before a render discards the first value. Callers must
    /// call `cx.notify()` to schedule the render.
    pub(super) fn queue_editor(&mut self, target: PendingEditor, content: String) {
        self.editor_pending.retain(|(t, _)| *t != target);
        self.editor_pending.push((target, content));
    }

    /// Apply the text queued by `queue_editor`; render calls it with its `Window`.
    pub(super) fn apply_pending_editors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor_pending.is_empty() {
            return;
        }
        for (target, content) in std::mem::take(&mut self.editor_pending) {
            let editor = match target {
                PendingEditor::Body => &self.body_editor,
                PendingEditor::PreScript => &self.pre_script_editor,
                PendingEditor::PostScript => &self.post_script_editor,
                PendingEditor::Tests => &self.tests_editor,
                PendingEditor::GraphqlQuery => &self.graphql_query_editor,
                PendingEditor::GraphqlVariables => &self.graphql_variables_editor,
                PendingEditor::GrpcMessage => &self.grpc_message_editor,
                PendingEditor::TrpcParams => &self.trpc_params_editor,
                PendingEditor::SioPayload => &self.sio_payload_editor,
                PendingEditor::WsMessage => &self.ws_message_editor,
                PendingEditor::TrpcPgResult => &self.trpc_pg_result_viewer,
                PendingEditor::TrpcPgAddInput => &self.trpc_pg_add_input,
                PendingEditor::TrpcPgEditInput => &self.trpc_pg_edit_input,
                PendingEditor::TrpcPgGroupEditInput => &self.trpc_pg_group_edit_input,
                PendingEditor::TrpcPgImportUrlInput => &self.trpc_pg_import_url_input,
            };
            editor.update(cx, |s, cx| s.set_value(&content, window, cx));
        }
    }

    /// Replace the body. The editor catches up on the next render; the field
    /// is set now so a save before that render writes the new body.
    pub fn set_body_content(&mut self, content: &str, _cx: &mut Context<Self>) {
        self.queue_editor(PendingEditor::Body, content.to_string());
        self.body = content.to_string();
    }

    /// Take the `@set` extractions a loaded request declares; the next send
    /// applies them to its response.
    pub fn set_variable_extractions(
        &mut self,
        extractions: Vec<VariableExtraction>,
        cx: &mut Context<Self>,
    ) {
        self.variable_extractions = extractions;
        cx.notify();
    }

    pub(super) fn set_body_type(&mut self, body_type: BodyType, cx: &mut Context<Self>) {
        self.body_type = body_type;
        let lang = match body_type {
            BodyType::Json => "json",
            BodyType::Xml => "xml",
            _ => "",
        };
        self.body_editor
            .update(cx, |s, cx| s.set_highlighter(lang, cx));
        let Some(content_type) = body_type.content_type() else {
            return cx.notify();
        };
        if let Some(header) = self.headers.iter_mut().find(|h| h.has_key(CONTENT_TYPE)) {
            header.value = content_type.to_string();
        } else {
            self.headers.insert(
                0,
                KeyValuePair {
                    key: CONTENT_TYPE.to_string(),
                    value: content_type.to_string(),
                    enabled: true,
                },
            );
        }
        cx.notify();
    }

    pub(super) fn browse_binary_file(&mut self, cx: &mut Context<Self>) {
        file_dialog::prompt(
            cx,
            Pick::File,
            |d| {
                let d = d.set_title("Select Binary File");
                match last_paths::last_dir("binary_file").or_else(dirs::home_dir) {
                    Some(dir) => d.set_directory(dir),
                    None => d,
                }
            },
            |this, path, cx| {
                last_paths::save_last_dir("binary_file", &path);
                this.binary_file_path = Some(path);
                cx.notify();
            },
        );
    }
}
