//! Shadows and accent bars shared by every raised or selected surface.

use crate::theme;
use gpui::{BoxShadow, Hsla, hsla, px};

/// A light ground shows a shadow far more, so it casts this share of the
/// dark theme's.
const LIGHT_SHADOW: f32 = 0.28;

fn drop_shadow(y: f32, blur: f32, alpha: f32, theme: &theme::Theme) -> Vec<BoxShadow> {
    let alpha = if theme.is_dark {
        alpha
    } else {
        alpha * LIGHT_SHADOW
    };
    vec![BoxShadow::new(px(0.0), px(y), hsla(0.0, 0.0, 0.0, alpha)).blur_radius(px(blur))]
}

/// Menus, listboxes and popovers.
pub fn popover_shadow(theme: &theme::Theme) -> Vec<BoxShadow> {
    drop_shadow(10.0, 28.0, 0.5, theme)
}

/// Dialogs.
pub fn dialog_shadow(theme: &theme::Theme) -> Vec<BoxShadow> {
    drop_shadow(18.0, 48.0, 0.55, theme)
}

/// Tooltips.
pub fn tooltip_shadow(theme: &theme::Theme) -> Vec<BoxShadow> {
    drop_shadow(6.0, 16.0, 0.45, theme)
}

/// The 3px ring around a focused field, in `color` (the accent or the error colour).
pub fn focus_ring(color: Hsla) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.0), px(0.0), color.opacity(0.14)).spread_radius(px(3.0))]
}

/// A 2px `color` bar inside the left edge: the selected row and rail button marker.
pub fn left_bar(color: Hsla) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(2.0), px(0.0), color).inset()]
}

/// A 2px `color` bar inside the bottom edge: the active tab underline.
pub fn bottom_bar(color: Hsla) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.0), px(-2.0), color).inset()]
}

/// A 2px `color` bar inside the top edge: a drop target line.
pub fn top_bar(color: Hsla) -> Vec<BoxShadow> {
    vec![BoxShadow::new(px(0.0), px(2.0), color).inset()]
}
