use super::*;
use crate::components::ui_kit::{empty_state, resize_handle};
use crate::theme::text;
use gpui::{
    Axis, Context, IntoElement, MouseButton, MouseDownEvent, ParentElement, Styled, div, px,
};

impl ExplorerPanel {
    /// The handle between the KEY and VALUE columns.
    pub(super) fn render_env_col_drag_handle(&self, cx: &Context<Self>) -> impl IntoElement {
        let start_w = self.env_col_key_w;
        resize_handle(
            "env-col-drag-handle",
            "Resize key column",
            Axis::Horizontal,
            self.env_col_drag.is_some(),
            cx,
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                this.env_col_drag = Some((f32::from(event.position.x), start_w));
                cx.notify();
            }),
        )
    }

    /// Shown in place of the editor while "No Environment" is active.
    pub(super) fn render_env_no_selection_hint(&self, cx: &Context<Self>) -> impl IntoElement {
        empty_state(ICON_SETTINGS, "Select an environment to edit", "", None, cx)
            .h_auto()
            .px(px(16.0))
    }

    /// The footer naming the `{{var}}` syntax.
    pub(super) fn render_env_usage_hint(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        div()
            .flex_none()
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(12.0))
            .py(px(10.0))
            .border_t_1()
            .border_color(c.border)
            .text_size(px(text::META))
            .text_color(c.text_secondary)
            .child(icon(ICON_INFO, ICON_MD, c.text_secondary))
            .child(
                div()
                    .flex()
                    .gap(px(3.0))
                    .child("Use")
                    .child(
                        div()
                            .font_family(theme::MONO_FONT)
                            .text_color(c.variable)
                            .child("{{var}}"),
                    )
                    .child("in URL, headers, body, or auth"),
            )
    }
}
