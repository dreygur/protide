use super::*;
use crate::components::ui_kit::{ButtonKind, button};
use crate::theme::text;
use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, Window, div, px};

impl ExplorerPanel {
    /// "Create New Environment": the name field, Create and Cancel.
    pub(super) fn render_new_env_form(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .w_full()
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(text::BODY))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("Create New Environment"),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(self.render_text_input(
                        "new-env-name",
                        EnvEditTarget::NewEnvName,
                        None,
                        window,
                        cx,
                    ))
                    .child(
                        button("create-env-btn", "Create", ButtonKind::Primary, cx)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.create_new_env(cx);
                            }))
                            .child("Create"),
                    )
                    .child(
                        button("cancel-env-btn", "Cancel", ButtonKind::Secondary, cx)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel_new_env(cx);
                            }))
                            .child("Cancel"),
                    ),
            )
    }
}
