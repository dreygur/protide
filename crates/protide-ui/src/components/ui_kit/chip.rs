//! Small inline marks: kbd keys, count chips and status dots.

use crate::theme;
use gpui::prelude::*;
use gpui::{AppContext, Div, FontWeight, Hsla, SharedString, div, hsla, px};

const MAC: bool = cfg!(target_os = "macos");

/// Where a kbd chip sits, which sets its size and colours.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum KbdStyle {
    /// 18px chip in menus, tooltips and hints.
    Normal,
    /// 18px chip inside an accent filled button such as Send.
    OnAccent,
    /// 20px chip with 10px keys in the shortcuts dialog.
    Dialog,
}

/// Modifier glyph and its place in the platform's conventional order.
fn modifier(part: &str) -> Option<(u8, &'static str)> {
    Some(match part {
        "ctrl" => (0, if MAC { "⌃" } else { "Ctrl" }),
        "alt" => (1, if MAC { "⌥" } else { "Alt" }),
        "shift" => (2, if MAC { "⇧" } else { "Shift" }),
        "secondary" | "cmd" | "platform" => {
            if MAC {
                (3, "⌘")
            } else {
                (0, "Ctrl")
            }
        }
        _ => return None,
    })
}

fn key_name(part: &str) -> SharedString {
    match part {
        "enter" => (if MAC { "↵" } else { "Enter" }).into(),
        "escape" => "Esc".into(),
        _ => {
            let mut chars = part.chars();
            let first = chars.next().map(|c| c.to_uppercase().collect::<String>());
            (first.unwrap_or_default() + chars.as_str()).into()
        }
    }
}

/// One label per key of a GPUI binding such as `secondary-shift-c`:
/// `⇧ ⌘ C` on macOS, `Ctrl Shift C` elsewhere. Modifiers come first, in the
/// platform's order.
pub fn key_glyphs(keys: &str) -> Vec<SharedString> {
    let mut mods = Vec::new();
    let mut rest = Vec::new();
    for part in keys.split('-') {
        match modifier(part) {
            Some(m) => mods.push(m),
            None => rest.push(key_name(part)),
        }
    }
    mods.sort_by_key(|(rank, _)| *rank);
    mods.into_iter()
        .map(|(_, glyph)| SharedString::from(glyph))
        .chain(rest)
        .collect()
}

/// The keys of binding `keys`, one chip each.
pub fn kbd(keys: &str, style: KbdStyle, cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    let (fg, bg, border) = match style {
        KbdStyle::OnAccent => (
            c.text_on_accent,
            hsla(0.0, 0.0, 0.0, 0.12),
            hsla(0.0, 0.0, 0.0, 0.22),
        ),
        KbdStyle::Normal | KbdStyle::Dialog => (c.text_soft, c.bg_chip, c.border_control),
    };
    let (size, text) = if style == KbdStyle::Dialog {
        (20.0, theme::text::HINT)
    } else {
        (18.0, theme::text::META)
    };
    div()
        .flex()
        .flex_none()
        // Taffy can size this row a few px wider than its keys once real
        // glyphs are shaped; pinning the keys to the end keeps every row's
        // last key flush with the row's right edge, as in menus.
        .justify_end()
        .gap(px(3.0))
        .children(key_glyphs(keys).into_iter().map(|key| {
            div()
                .min_w(px(size))
                .h(px(size))
                .px(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(text))
                .font_weight(FontWeight::MEDIUM)
                .text_color(fg)
                .bg(bg)
                .border_1()
                .border_color(border)
                .child(key)
        }))
}

/// A count or short label chip. `tone` tints it (accent for counts that
/// matter, error for failures); `None` draws the neutral chip.
pub fn count_chip(text: impl Into<SharedString>, tone: Option<Hsla>, cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    let (fg, bg) = match tone {
        Some(color) => (color, color.opacity(0.12)),
        None => (c.text_secondary, c.bg_chip),
    };
    div()
        .flex_none()
        .px(px(5.0))
        .py(px(1.0))
        .text_size(px(theme::text::META))
        // The board's 11px chip is 13px of text plus padding; GPUI's default
        // line height would make it 4px taller and push its row down.
        .line_height(px(13.0))
        .text_color(fg)
        .bg(bg)
        .child(text.into())
}

/// A square status dot of `size` px. Hollow when `filled` is false, as for
/// "no environment".
pub fn status_dot(size: f32, color: Hsla, filled: bool) -> Div {
    let dot = div().flex_none().size(px(size));
    if filled {
        dot.bg(color)
    } else {
        dot.border_1().border_color(color)
    }
}

#[cfg(test)]
mod tests {
    use super::key_glyphs;

    #[test]
    fn a_binding_becomes_one_label_per_key_with_modifiers_in_platform_order() {
        let got: Vec<String> = key_glyphs("secondary-shift-c")
            .iter()
            .map(|k| k.to_string())
            .collect();
        let want = if cfg!(target_os = "macos") {
            ["⇧", "⌘", "C"]
        } else {
            ["Ctrl", "Shift", "C"]
        };
        assert_eq!(got, want);
        let enter = if cfg!(target_os = "macos") {
            "↵"
        } else {
            "Enter"
        };
        assert_eq!(key_glyphs("secondary-enter")[1], enter);
        assert_eq!(key_glyphs("f1")[0], "F1");
    }
}
