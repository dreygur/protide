use super::*;
use crate::components::ui_kit::{ButtonKind, button};
use crate::theme::text;
use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, div, px};

impl ExplorerPanel {
    /// "Create New Environment": the name field, Create and Cancel.
    pub(super) fn render_new_env_form(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let new_env_name = self.new_env_name.clone();
        let is_editing_new_env = self.active_edit == Some(EnvEditTarget::NewEnvName);
        let selection = if is_editing_new_env {
            self.edit_selection.clone()
        } else {
            0..0
        };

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
                        &new_env_name,
                        "Environment name",
                        is_editing_new_env,
                        selection,
                        None,
                        cx,
                    ))
                    .child(
                        button("create-env-btn", ButtonKind::Primary, cx)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.create_new_env(cx);
                            }))
                            .child("Create"),
                    )
                    .child(
                        button("cancel-env-btn", ButtonKind::Secondary, cx)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel_new_env(cx);
                            }))
                            .child("Cancel"),
                    ),
            )
    }
}
