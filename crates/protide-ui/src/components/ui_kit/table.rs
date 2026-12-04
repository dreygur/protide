//! Pieces of the key/value editors and the bordered response tables.

use crate::components::icons::{ICON_CLOSE, ICON_GRIP, ICON_PLUS, ICON_SM, icon};
use crate::theme::{self, sizes, text};
use gpui::prelude::*;
use gpui::{
    AppContext, Axis, Div, ElementId, FontWeight, Hsla, Role, SharedString, Stateful, div, px,
};

/// An 11px semibold column label ("KEY", "VALUE", "N active").
pub fn column_label(label: impl Into<SharedString>, cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .flex_none()
        .text_size(px(text::META))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c.text_secondary)
        .child(label.into())
}

/// The header row over a key/value editor, with its bottom divider.
pub fn kv_header(cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .flex_none()
        .py(px(6.0))
        .px(px(2.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        // The board's 11px labels and chip sit on 13px lines; GPUI's default
        // line height would make the row 5px taller.
        .line_height(px(13.0))
        .border_b_1()
        .border_color(c.border)
}

/// A 36px key/value row: grip, checkbox, key, value, remove. Rows carry no
/// divider; the header's rule alone separates the table from its rows.
pub fn kv_row() -> Div {
    div()
        .flex_none()
        .h(px(sizes::KV_ROW))
        .px(px(2.0))
        .flex()
        .items_center()
        .gap(px(8.0))
}

/// The 12px drag grip leading a row, brighter while `dragging`.
pub fn grip_handle(
    id: impl Into<ElementId>,
    dragging: bool,
    cx: &impl AppContext,
) -> Stateful<Div> {
    let c = theme::current(cx).colors;
    let color = if dragging {
        c.text_primary
    } else {
        c.text_muted
    };
    div()
        .id(id.into())
        .flex_none()
        .w(px(12.0))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_grab()
        .child(icon(ICON_GRIP, ICON_SM, color))
}

/// A 28px X that removes its row, red under the pointer, announced as a
/// button named `label`. Caller adds `.on_click()` and a tooltip.
pub fn remove_btn(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &impl AppContext,
) -> Stateful<Div> {
    remove_btn_in(id, label, theme::current(cx).colors.text_muted, cx)
}

/// A `remove_btn` that is red at rest too, for lists whose X deletes a
/// whole entry at once (mock routes).
pub fn danger_remove_btn(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &impl AppContext,
) -> Stateful<Div> {
    remove_btn_in(id, label, theme::current(cx).colors.error, cx)
}

fn remove_btn_in(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    rest: Hsla,
    cx: &impl AppContext,
) -> Stateful<Div> {
    let c = theme::current(cx).colors;
    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(label)
        .group("remove-btn")
        .flex_none()
        .size(px(sizes::ICON_BUTTON))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(c.error.opacity(0.1)))
        .child(icon(ICON_CLOSE, ICON_SM, rest).group_hover("remove-btn", |s| s.text_color(c.error)))
}

/// A 32px accent "+ label" row under a list ("Add variable", "Add Field"),
/// announced as a button named `label`.
pub fn add_row(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &impl AppContext,
) -> Stateful<Div> {
    let c = theme::current(cx).colors;
    let label: SharedString = label.into();
    div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(label.clone())
        .flex_none()
        .h(px(sizes::INPUT_MD))
        .px(px(12.0))
        .flex()
        .items_center()
        .gap(px(6.0))
        .text_size(px(text::BODY))
        .text_color(c.accent)
        .cursor_pointer()
        .hover(|s| s.bg(c.hover))
        .child(icon(ICON_PLUS, ICON_SM, c.accent))
        .child(label)
}

/// A 4px drag handle. `Axis::Horizontal` resizes widths (a column edge),
/// `Axis::Vertical` resizes heights (an editor's bottom edge). Accent while
/// `active` or hovered. Screen readers see a splitter named `label`. Caller
/// adds the drag handlers.
pub fn resize_handle(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    axis: Axis,
    active: bool,
    cx: &impl AppContext,
) -> Stateful<Div> {
    let c = theme::current(cx).colors;
    let handle = div()
        .id(id.into())
        .role(Role::Splitter)
        .aria_label(label)
        .flex_none();
    let handle = match axis {
        Axis::Horizontal => handle
            .w(px(sizes::RESIZE_HANDLE))
            .h_full()
            .cursor_col_resize(),
        Axis::Vertical => handle
            .h(px(sizes::RESIZE_HANDLE))
            .w_full()
            .cursor_row_resize(),
    };
    handle
        .when(active, |el| el.bg(c.accent.opacity(0.6)))
        .hover(|s| s.bg(c.accent.opacity(0.6)))
}

/// A bordered response table (headers, cookies, extract results).
pub fn data_table(cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .flex()
        .flex_col()
        .border_1()
        .border_color(c.border_control)
        .text_size(px(text::BODY))
        // 12px cells on 16px lines, as on the boards, not GPUI's taller default.
        .line_height(px(16.0))
}

/// The header row of a `data_table`.
pub fn data_head(cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .flex_none()
        .flex()
        .items_center()
        .bg(c.bg_tertiary)
        .border_b_1()
        .border_color(c.border_control)
        .text_size(px(text::HINT))
        .line_height(px(12.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c.text_muted)
}
