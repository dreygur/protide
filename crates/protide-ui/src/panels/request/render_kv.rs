//! Key and value table pieces shared by Params, Headers, gRPC metadata and the
//! form body, built on the kit's table pieces.

use gpui::{
    Axis, Context, ParentElement, Role, SharedString, Stateful, Styled, div, prelude::*, px,
};

use super::super::request_types::KvList;
use super::RequestPanel;
use crate::components::icons::{ICON_CLOSE, ICON_SM, icon};
use crate::components::ui_kit::{
    checkbox, column_label, count_chip, grip_handle, kv_header, remove_btn, resize_handle,
    tooltip_text,
};
use crate::theme::{self, sizes, text};

impl RequestPanel {
    /// Drag handle between KEY and VALUE column headers in KV tables
    pub(super) fn render_kv_col_drag_handle(&self, cx: &Context<Self>) -> Stateful<gpui::Div> {
        let c = theme::current(cx).colors;
        let start_w = self.kv_col_key_w;
        let active = self.kv_col_drag.is_some();
        resize_handle(
            "kv-col-drag-handle",
            "Resize key column",
            Axis::Horizontal,
            active,
            cx,
        )
        .self_stretch()
        .when(!active, |el| el.bg(c.border_control))
        .tooltip(tooltip_text("Drag to resize"))
        .on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                this.kv_col_drag = Some((f32::from(event.position.x), start_w));
                cx.notify();
            }),
        )
    }

    /// "N active": accent once anything counts, neutral at zero.
    pub(super) fn render_count_badge(
        &self,
        count: usize,
        suffix: &str,
        cx: &Context<Self>,
    ) -> gpui::Div {
        let c = theme::current(cx).colors;
        let tone = if count == 0 {
            c.text_secondary
        } else {
            c.accent
        };
        count_chip(format!("{count} {suffix}"), Some(tone), cx)
            .px(px(6.0))
            .font_weight(gpui::FontWeight::MEDIUM)
            .border_1()
            .border_color(tone.opacity(0.35))
    }

    pub(super) fn render_kv_row_drag_handle(
        &self,
        list: KvList,
        row: usize,
        cx: &Context<Self>,
    ) -> Stateful<gpui::Div> {
        let dragging = self
            .kv_row_drag
            .is_some_and(|(l, r, _)| l == list && r == row);
        grip_handle(format!("kv-grip-{list:?}-{row}"), dragging, cx).on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                this.kv_row_drag = Some((list, row, f32::from(event.position.y)));
                this.kv_row_drag_over = Some(row);
                cx.notify();
            }),
        )
    }

    pub(super) fn render_form_row_drag_handle(
        &self,
        row: usize,
        cx: &Context<Self>,
    ) -> Stateful<gpui::Div> {
        let dragging = self.form_row_drag.is_some_and(|(r, _)| r == row);
        grip_handle(format!("form-grip-{row}"), dragging, cx).on_mouse_down(
            gpui::MouseButton::Left,
            cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                this.form_row_drag = Some((row, f32::from(event.position.y)));
                this.form_row_drag_over = Some(row);
                cx.notify();
            }),
        )
    }

    /// The header over a key/value table: grip and checkbox space, the key
    /// label at the key column's width, its resize handle, the value label
    /// with "N active", and the remove button's space.
    pub(super) fn render_kv_table_header(
        &self,
        key_label: &'static str,
        value_label: &'static str,
        count: usize,
        cx: &Context<Self>,
    ) -> gpui::Div {
        kv_header(cx)
            .mb(px(4.0))
            .child(div().flex_none().w(px(12.0)))
            .child(div().flex_none().w(px(16.0)))
            .child(column_label(key_label, cx).w(px(self.kv_col_key_w)))
            .child(self.render_kv_col_drag_handle(cx))
            .child(self.render_value_label(value_label, count, cx))
            .child(div().flex_none().w(px(sizes::ICON_BUTTON)))
    }

    /// The value column label with the "N active" chip at its right.
    pub(super) fn render_value_label(
        &self,
        label: &'static str,
        count: usize,
        cx: &Context<Self>,
    ) -> gpui::Div {
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_between()
            .child(column_label(label, cx))
            .child(self.render_count_badge(count, "active", cx))
    }

    pub(super) fn render_kv_checkbox(
        &self,
        id: SharedString,
        is_enabled: bool,
        cx: &Context<Self>,
    ) -> Stateful<gpui::Div> {
        checkbox(id, "Enabled", is_enabled, cx)
    }

    /// The row's X. An empty last row has nothing to remove, so its X is
    /// drawn dim and inert.
    pub(super) fn render_kv_remove_btn(
        &self,
        id: SharedString,
        can_remove: bool,
        cx: &Context<Self>,
    ) -> Stateful<gpui::Div> {
        if can_remove {
            return remove_btn(id, "Remove", cx).tooltip(tooltip_text("Remove"));
        }
        let c = theme::current(cx).colors;
        div()
            .id(id)
            .flex_none()
            .size(px(sizes::ICON_BUTTON))
            .flex()
            .items_center()
            .justify_center()
            .child(icon(ICON_CLOSE, ICON_SM, c.border_strong))
    }

    /// The full width 32px "+ Add ..." button under a table, named without the "+".
    pub(super) fn render_kv_add_btn(
        &self,
        id: &'static str,
        label: &'static str,
        cx: &Context<Self>,
    ) -> Stateful<gpui::Div> {
        let c = theme::current(cx).colors;
        div()
            .id(id)
            .role(Role::Button)
            .aria_label(label.trim_start_matches("+ "))
            .w_full()
            .h(px(sizes::INPUT_MD))
            .border_1()
            .border_color(c.border_control.opacity(0.7))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .text_size(px(text::BODY))
            .text_color(c.text_muted)
            .hover(|s| {
                s.bg(c.hover)
                    .border_color(c.border_control)
                    .text_color(c.text_secondary)
            })
            .child(label)
    }
}
