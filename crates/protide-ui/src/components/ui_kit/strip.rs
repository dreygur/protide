//! Tab strips, sub strips and the empty state.

use super::chip::{KbdStyle, kbd};
use crate::components::icons::{ICON_XL, icon};
use crate::theme::{self, sizes, text};
use gpui::prelude::*;
use gpui::{AppContext, Div, FontWeight, Hsla, SharedString, div, px};

fn strip(height: f32, cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .flex_none()
        .w_full()
        .h(px(height))
        .flex()
        .items_center()
        .text_size(px(text::BODY))
        .border_b_1()
        .border_color(c.border)
}

/// The 36px strip holding `tab_item`s; tools go after a `.ml_auto()` child.
pub fn tab_strip(cx: &impl AppContext) -> Div {
    strip(sizes::TAB_STRIP, cx)
}

/// The 32px bar under a tab strip (Auth type, Body type, status row).
pub fn sub_strip(cx: &impl AppContext) -> Div {
    strip(sizes::PANEL_HEADER, cx).px(px(14.0))
}

/// The 32px toolbar of a dock tab (Mock server, Runner), led by its
/// semibold `title`; tools follow, pushed right by a `.flex_1()` child.
pub fn dock_toolbar(title: &'static str, cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    strip(sizes::PANEL_HEADER, cx)
        .pl(px(12.0))
        .pr(px(8.0))
        .gap(px(10.0))
        .bg(c.bg_secondary)
        .whitespace_nowrap()
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.text_primary)
                .child(title),
        )
}

/// The top of an empty state: a centred column with the 40px icon tile and
/// the title, if not empty. `tone` tints the tile (error for a failure). Caller adds any
/// description, for one that is not plain text (a selectable message).
pub fn empty_head(
    icon_path: &'static str,
    title: impl Into<SharedString>,
    tone: Option<Hsla>,
    cx: &impl AppContext,
) -> Div {
    let c = theme::current(cx).colors;
    let (fg, bg) = tone.map_or((c.text_secondary, c.bg_elevated), |t| (t, t.opacity(0.1)));
    let title: SharedString = title.into();
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .p(px(20.0))
        .child(
            div()
                .size(px(40.0))
                .mb(px(4.0))
                .flex()
                .items_center()
                .justify_center()
                .bg(bg)
                .child(icon(icon_path, ICON_XL, fg)),
        )
        .when(!title.is_empty(), |el| {
            el.child(
                div()
                    .text_size(px(text::EMPHASIS))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(c.text_primary)
                    .child(title),
            )
        })
}

/// The frame of an empty state's description under `empty_head`.
pub fn empty_description(cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .max_w(px(420.0))
        .text_center()
        .text_size(px(text::BODY))
        .line_height(px(18.0))
        .text_color(c.text_secondary)
}

/// A centred empty state: a 40px icon tile, a title, a description and, when
/// `keys` is given, a "Press <keys>" hint.
pub fn empty_state(
    icon_path: &'static str,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    keys: Option<&str>,
    cx: &impl AppContext,
) -> Div {
    let c = theme::current(cx).colors;
    let description: SharedString = description.into();
    empty_head(icon_path, title, None, cx)
        .when(!description.is_empty(), |el| {
            el.child(empty_description(cx).child(description))
        })
        .when_some(keys, |el, keys| {
            el.child(
                div()
                    .mt(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(text::META))
                    .text_color(c.text_muted)
                    .child("Press")
                    .child(kbd(keys, KbdStyle::Normal, cx)),
            )
        })
}
