//! The import dialog: paste or pick a cURL command or collection file.

use crate::components::code_input;
use gpui::{Context, IntoElement, ParentElement, Styled, div, prelude::*, px};
use gpui_component::input::Escape;

use super::RequestPanel;
use crate::components::icons::{ICON_CLOSE, ICON_FOLDER, ICON_SM, icon};
use crate::components::ui_kit::{
    ButtonKind, button, dialog_footer, dialog_header, dialog_surface, icon_btn, modal_backdrop,
    tooltip_text,
};
use crate::theme::{self, sizes, text};

impl RequestPanel {
    /// The import dialog; the main window draws it over everything while
    /// `import_modal_open` is set.
    pub fn render_import_modal(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let import_error = self.import_error.clone();

        modal_backdrop(cx)
            .id("import-modal-overlay")
            .on_click(cx.listener(|this, _, _, cx| this.close_import_modal(cx)))
            .child(
                dialog_surface(600.0, cx)
                    .id("import-modal")
                    .bg(c.bg_primary)
                    .on_click(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                    // Escape the editor leaves unused closes the dialog.
                    .on_action(cx.listener(|this, _: &Escape, _, cx| this.close_import_modal(cx)))
                    .child(
                        dialog_header(
                            "Import Request",
                            icon_btn("close-import-modal", "Close", ICON_CLOSE, cx)
                                .tooltip(tooltip_text("Close"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_import_modal(cx);
                                })),
                            cx,
                        )
                        .h(px(48.0))
                        .px(px(16.0))
                        .py_0(),
                    )
                    .child(
                        div()
                            .p(px(16.0))
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_size(px(text::BODY))
                                            .text_color(c.text_secondary)
                                            .child("Paste cURL command or Postman collection:"),
                                    )
                                    .child(
                                        button("browse-import", "Browse", ButtonKind::Ghost, cx)
                                            .h(px(26.0))
                                            .px(px(10.0))
                                            .gap(px(5.0))
                                            .text_size(px(text::META))
                                            .border_1()
                                            .border_color(c.border_control)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.browse_import_file(window, cx);
                                            }))
                                            .child(icon(ICON_FOLDER, ICON_SM, c.text_secondary))
                                            .child("Browse..."),
                                    ),
                            )
                            .child(
                                div()
                                    .id("import-editor-wrap")
                                    .role(gpui::Role::Group)
                                    .aria_label("Import source")
                                    .w_full()
                                    .h(px(220.0))
                                    .overflow_hidden()
                                    // The input draws its border, accent while focused.
                                    .child(
                                        code_input(&self.import_editor).h_full().bg(c.bg_primary),
                                    ),
                            )
                            .when_some(import_error, |el, error| {
                                el.child(
                                    div()
                                        .px(px(10.0))
                                        .py(px(8.0))
                                        .bg(c.error.opacity(0.1))
                                        .border_1()
                                        .border_color(c.error.opacity(0.3))
                                        .text_size(px(text::BODY))
                                        .text_color(c.error)
                                        .child(error),
                                )
                            }),
                    )
                    .child(
                        dialog_footer(cx)
                            .h(px(56.0))
                            .px(px(16.0))
                            .py_0()
                            .child(
                                button("clear-import", "Clear", ButtonKind::Secondary, cx)
                                    .h(px(sizes::INPUT_MD))
                                    .px(px(14.0))
                                    .bg(gpui::transparent_black())
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.set_import_text(String::new(), window, cx);
                                    }))
                                    .child("Clear"),
                            )
                            .child(
                                button("execute-import", "Import", ButtonKind::Primary, cx)
                                    .h(px(sizes::INPUT_MD))
                                    .px(px(14.0))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.execute_import(cx);
                                    }))
                                    .child("Import"),
                            ),
                    ),
            )
            .into_any_element()
    }
}
