//! Dialog shells: the alert shell for gpui-component alerts and the framed
//! shell (header, body, footer) for Protide's own dialogs.

use super::surface::dialog_shadow;
use crate::theme::{self, text};
use gpui::prelude::*;
use gpui::{AppContext, Div, FontWeight, MouseButton, SharedString, div, px};
use gpui_component::dialog::AlertDialog;

/// Width of every alert.
pub const ALERT_WIDTH: f32 = 420.0;

/// One shell for every alert (D3): 420px, padding 20, gap 16, a 15px title
/// and a 13px description. Use inside `window.open_alert_dialog`; set
/// `.confirm()`, `.button_props(...)` and `.on_ok(...)` as usual.
pub fn alert_shell(
    alert: AlertDialog,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    cx: &impl AppContext,
) -> AlertDialog {
    let c = theme::current(cx).colors;
    alert
        .width(px(ALERT_WIDTH))
        .p(px(20.0))
        .gap(px(16.0))
        .title(
            div()
                .text_size(px(text::ALERT_TITLE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.text_primary)
                .child(title.into()),
        )
        .description(
            div()
                .text_size(px(text::EMPHASIS))
                .line_height(px(20.0))
                .text_color(c.text_soft)
                .child(description.into()),
        )
}

/// The dimmed layer behind a framed dialog, centring it. Caller adds
/// `.on_mouse_down(MouseButton::Left, ...)` to close on a click outside.
pub fn modal_backdrop(cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .occlude()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(c.overlay)
}

/// The surface of a framed dialog `width` px wide. A click inside stays
/// inside, so the backdrop's close handler never sees it.
pub fn dialog_surface(width: f32, cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .w(px(width))
        .flex()
        .flex_col()
        .bg(c.bg_elevated)
        .border_1()
        .border_color(c.border_control)
        .shadow(dialog_shadow())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// Header row: 14px title and a close control (an `icon_btn` with `ICON_CLOSE`).
pub fn dialog_header(
    title: impl Into<SharedString>,
    close: impl IntoElement,
    cx: &impl AppContext,
) -> Div {
    let c = theme::current(cx).colors;
    div()
        .flex_none()
        .px(px(20.0))
        .py(px(10.0))
        .flex()
        .items_center()
        .justify_between()
        .border_b_1()
        .border_color(c.border_control)
        .child(
            div()
                .text_size(px(text::DIALOG_TITLE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.text_primary)
                .child(title.into()),
        )
        .child(close)
}

/// Footer row: a top divider and right aligned buttons (or a hint) gap 8.
pub fn dialog_footer(cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .flex_none()
        .px(px(20.0))
        .py(px(10.0))
        .flex()
        .items_center()
        .justify_end()
        .gap(px(8.0))
        .border_t_1()
        .border_color(c.border_control)
}
