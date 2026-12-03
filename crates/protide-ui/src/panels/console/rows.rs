use super::select::{Column, columns};
use super::*;

use gpui::{Div, Hsla, MouseButton, SharedString, div, prelude::*, px};

use crate::components::selection::{LinePaint, selection_text};

/// A small bold label ahead of a column, such as TEAM or DBG.
fn badge(label: &'static str, color: Hsla) -> Div {
    div()
        .px(px(4.0))
        .py(px(1.0))
        .flex_shrink_0()
        .bg(color.opacity(0.12))
        .text_size(px(9.0))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(color)
        .child(label)
}

fn hint_badge(theme: &crate::theme::Theme) -> Div {
    div()
        .w(px(14.0))
        .h(px(14.0))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.colors.warning.opacity(0.2))
        .text_size(px(9.0))
        .font_weight(gpui::FontWeight::BOLD)
        .text_color(theme.colors.warning)
        .child("?")
}

/// The cell column `column` of row `i` sits in, before its text.
fn cell(
    column: Column,
    i: usize,
    entry: &ConsoleEntry,
    row_color: Hsla,
    theme: &crate::theme::Theme,
) -> Div {
    match column {
        Column::Time => div()
            .w(px(56.0))
            .flex_shrink_0()
            .text_size(px(10.0))
            .text_color(theme.colors.text_muted),
        Column::Protocol => div()
            .px(px(4.0))
            .py(px(1.0))
            .min_w(px(36.0))
            .flex_shrink_0()
            .flex()
            .justify_center()
            .bg(theme.colors.accent.opacity(0.1))
            .text_size(px(9.0))
            .font_weight(gpui::FontWeight::BOLD)
            .text_color(theme.colors.accent),
        Column::Method => div()
            .w(px(46.0))
            .flex_shrink_0()
            .text_size(px(10.0))
            .font_weight(gpui::FontWeight::BOLD)
            .text_color(theme.method_color(&entry.method)),
        Column::Url => div()
            .debug_selector(move || format!("console-url-{i}"))
            .flex_1()
            .min_w(px(0.0))
            .overflow_hidden()
            .text_size(px(11.5))
            .text_color(theme.colors.text_primary)
            .whitespace_nowrap(),
        Column::Status => div()
            .w(px(54.0))
            .flex_shrink_0()
            .text_size(px(11.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(row_color),
        Column::Duration => div()
            .w(px(54.0))
            .flex_shrink_0()
            .pr(px(8.0))
            .text_size(px(10.5))
            .text_color(theme.colors.text_muted),
    }
}

/// Row `i`, every column's text selectable through `paint`.
pub(super) fn render_entry_row(
    i: usize,
    entry: &ConsoleEntry,
    theme: &crate::theme::Theme,
    paint: &LinePaint,
    cx: &mut gpui::Context<ConsolePanel>,
) -> impl gpui::IntoElement + use<> {
    let status = entry.status;
    let is_team = entry.source == ConsoleEntrySource::Team;

    let row_color = if is_team {
        theme.colors.team_accent
    } else {
        match entry.level {
            LogLevel::Error => theme.colors.error,
            LogLevel::Warn => theme.colors.warning,
            LogLevel::Debug => theme.colors.info,
            LogLevel::Info => {
                if entry.error.is_some() || status >= 500 {
                    theme.colors.error
                } else if status >= 400 {
                    theme.colors.method_delete
                } else if status >= 300 {
                    theme.colors.method_patch
                } else if status == 0 {
                    theme.colors.text_muted
                } else {
                    theme.colors.status_success
                }
            }
        }
    };

    let level_bar = if is_team {
        theme.colors.team_accent
    } else {
        match entry.level {
            LogLevel::Error => theme.colors.error,
            LogLevel::Warn => theme.colors.warning,
            LogLevel::Debug => theme.colors.info,
            LogLevel::Info => theme.colors.success.opacity(0.0),
        }
    };

    let row = paint
        .track(div())
        .id(SharedString::from(format!("console-entry-{}", i)))
        .debug_selector(move || format!("console-row-{i}"))
        .w_full()
        .h(px(24.0))
        .flex()
        .items_center()
        .gap(px(10.0))
        .cursor_text()
        .border_b_1()
        .border_color(theme.colors.border.opacity(0.4))
        .hover(|s| s.bg(theme.colors.hover_overlay))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                this.context_menu = Some((i, event.position, selection_text(this)));
                cx.stop_propagation();
                cx.notify();
            }),
        )
        .child(div().w(px(3.0)).h(px(24.0)).flex_shrink_0().bg(level_bar));

    let row = columns(entry)
        .into_iter()
        .fold(row, |row, (column, text, at)| {
            let row = match column {
                Column::Url if is_team => row.child(badge("TEAM", theme.colors.team_accent)),
                Column::Protocol if entry.level == LogLevel::Debug => {
                    row.child(badge("DBG", theme.colors.info))
                }
                Column::Status if entry.troubleshoot_hint.is_some() => row.child(hint_badge(theme)),
                _ => row,
            };
            row.child(cell(column, i, entry, row_color, theme).child(paint.text(text, at)))
        });
    row.when(is_team, |el| el.child(div().w(px(108.0)).flex_shrink_0()))
}
