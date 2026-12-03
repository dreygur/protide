//! Body tab rendering for RequestPanel: the body type bar over the editor,
//! the form table or the binary file picker.

use crate::components::code_editor;
use crate::components::ui_kit::counted;
use gpui::{Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::super::request_types::BodyType;
use super::RequestPanel;
use crate::components::icons::{ICON_FILE, ICON_FOLDER, ICON_LG, ICON_MD, icon};
use crate::components::ui_kit::{ButtonKind, button, count_chip};
use crate::theme::{self, MONO_FONT, sizes, text};
use protide_core::execution::ws::WebSocketExecutor;

/// A byte count as "184.2 KB".
fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_body_tab(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let right = if self.body_type == BodyType::Form {
            let fields = self
                .form_data
                .iter()
                .filter(|f| f.enabled && !f.key.is_empty())
                .count();
            count_chip(counted(fields, "field"), Some(c.accent), cx)
                .px(px(12.0))
                .py(px(2.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .into_any_element()
        } else {
            div()
                .pr(px(4.0))
                .text_size(px(text::META))
                .text_color(c.text_muted)
                .child("request body")
                .into_any_element()
        };
        let content = match self.body_type {
            BodyType::Form => self.render_form_body(cx),
            BodyType::Binary => self.render_binary_body(cx),
            _ => div()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .child(code_editor(&self.body_editor))
                .into_any_element(),
        };

        div()
            .w_full()
            .h_full()
            .flex()
            .flex_col()
            .child(self.render_body_type_bar(window, right, cx))
            .child(content)
            .into_any_element()
    }

    pub(super) fn render_binary_body(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let path = self.binary_file_path.as_ref();
        let file_name = path
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string());
        let file_size = path
            .and_then(|p| std::fs::metadata(p).ok())
            .map(|m| human_size(m.len()));

        div()
            .flex_1()
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(12.0))
                    .child(match file_name {
                        Some(name) => div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(icon(ICON_FILE, ICON_LG, c.accent))
                            .child(
                                div()
                                    .font_family(MONO_FONT)
                                    .text_size(px(text::EMPHASIS))
                                    .text_color(c.text_primary)
                                    .child(name),
                            )
                            .when_some(file_size, |el, size| {
                                el.child(
                                    div()
                                        .text_size(px(text::META))
                                        .text_color(c.text_muted)
                                        .child(size),
                                )
                            }),
                        None => div()
                            .text_size(px(text::BODY))
                            .text_color(c.text_muted)
                            .child("No file selected"),
                    })
                    .child(
                        button("browse-binary-btn", ButtonKind::Secondary, cx)
                            .h(px(sizes::INPUT_MD))
                            .px(px(16.0))
                            .on_click(cx.listener(|this, _, _, cx| this.browse_binary_file(cx)))
                            .child(icon(ICON_FOLDER, ICON_MD, c.text_secondary))
                            .child(if path.is_some() {
                                "Change File"
                            } else {
                                "Browse File"
                            }),
                    ),
            )
            .into_any_element()
    }
}
