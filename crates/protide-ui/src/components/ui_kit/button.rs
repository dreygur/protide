//! Labelled buttons and the checkbox.

use crate::components::icons::{ICON_CHECK, ICON_SM, icon};
use crate::theme::{self, sizes, text};
use gpui::prelude::*;
use gpui::{AppContext, Div, ElementId, FontWeight, Hsla, Stateful, div, px};

/// How a labelled button is filled.
#[derive(Clone, Copy, PartialEq)]
pub enum ButtonKind {
    /// Accent fill with dark text: the one main action (Send, Create, OK).
    Primary,
    /// Raised fill with a border: every other action in a dialog or toolbar.
    Secondary,
    /// No fill until hovered: low weight actions (Clear, Browse...).
    Ghost,
    /// Error fill: destructive confirmations (Discard, Reset).
    Danger,
    /// A border and text only. `None` is the neutral Save button; a colour
    /// tints text and border (Saved!, Start, Stop, Add Route).
    Outline(Option<Hsla>),
    /// An action that cannot run yet (Send before connecting): raised fill,
    /// muted text, a quiet border, no hover.
    Disabled,
}

/// A 28px labelled button (use `.h()` for 30 in dialogs or 32 on the URL row).
/// Caller adds children (icon, label, kbd) and `.on_click()`.
pub fn button(id: impl Into<ElementId>, kind: ButtonKind, cx: &impl AppContext) -> Stateful<Div> {
    let c = theme::current(cx).colors;
    let base = div()
        .id(id.into())
        .flex_none()
        .h(px(sizes::INPUT_SM))
        .px(px(12.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .text_size(px(text::BODY))
        .whitespace_nowrap()
        .cursor_pointer();
    match kind {
        ButtonKind::Primary => base
            .bg(c.accent)
            .text_color(c.text_on_accent)
            .font_weight(FontWeight::SEMIBOLD)
            .hover(|s| s.bg(c.accent_hover)),
        ButtonKind::Danger => base
            .bg(c.error)
            .text_color(c.text_on_accent)
            .font_weight(FontWeight::SEMIBOLD)
            .hover(|s| s.bg(c.error.opacity(0.85))),
        ButtonKind::Secondary => base
            .bg(c.bg_elevated)
            .border_1()
            .border_color(c.border_control)
            .text_color(c.text_primary)
            .hover(|s| s.bg(c.menu_hover)),
        ButtonKind::Ghost => base
            .text_color(c.text_secondary)
            .hover(|s| s.bg(c.hover).text_color(c.text_primary)),
        ButtonKind::Outline(tone) => {
            let (fg, border) = match tone {
                Some(color) => (color, color.opacity(0.4)),
                None => (c.text_soft, c.border_control),
            };
            base.border_1()
                .border_color(border)
                .text_color(fg)
                .font_weight(FontWeight::MEDIUM)
                .hover(move |s| s.bg(c.hover).text_color(tone.unwrap_or(c.text_primary)))
        }
        ButtonKind::Disabled => base
            .bg(c.bg_elevated)
            .border_1()
            .border_color(c.border)
            .text_color(c.text_muted)
            .cursor_default(),
    }
}

/// A 16px checkbox: accent fill with a dark check when on, a strong border
/// when off. Caller adds `.on_click()`.
pub fn checkbox(id: impl Into<ElementId>, checked: bool, cx: &impl AppContext) -> Stateful<Div> {
    let c = theme::current(cx).colors;
    let id = id.into();
    let selector = id.to_string();
    div()
        .id(id)
        .debug_selector(move || selector.clone())
        .flex_none()
        .size(px(16.0))
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .cursor_pointer()
        .when(checked, |el| {
            el.bg(c.accent).border_color(c.accent).child(icon(
                ICON_CHECK,
                ICON_SM,
                c.text_on_accent,
            ))
        })
        .when(!checked, |el| {
            el.border_color(c.border_strong)
                .hover(|s| s.border_color(c.text_muted))
        })
}
