use super::select::{Column, columns};
use super::*;

use gpui::{App, BoxShadow, Div, Hsla, MouseButton, SharedString, div, prelude::*, px};

use crate::components::selection::{LinePaint, selection_text};
use crate::theme::{self, text};

const ROW_H: f32 = 24.0;

/// Every column in row order: its header label and fixed width (`None` flexes).
const COLUMNS: [(Column, &str, Option<f32>); 6] = [
    (Column::Time, "Time", Some(64.0)),
    (Column::Protocol, "Protocol", Some(64.0)),
    (Column::Method, "Method", Some(40.0)),
    (Column::Url, "URL", None),
    (Column::Status, "Status", Some(48.0)),
    (Column::Duration, "Duration", Some(56.0)),
];

/// A row's frame: 24px, the columns 16px apart, `bar` drawn 3px wide
/// inside the left edge.
fn frame(bar: Hsla) -> Div {
    div()
        .w_full()
        .h(px(ROW_H))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(16.0))
        .pl(px(13.0))
        .pr(px(16.0))
        .whitespace_nowrap()
        .shadow(vec![BoxShadow::new(px(3.0), px(0.0), bar).inset()])
}

/// The cell of `column`: its width, and Duration set to the right.
fn cell(column: Column, width: Option<f32>) -> Div {
    let cell = match width {
        Some(w) => div().w(px(w)).flex_none(),
        None => div().flex_1().min_w(px(0.0)).overflow_hidden(),
    };
    cell.when(column == Column::Duration, |el| el.flex().justify_end())
}

/// The header row over the entries.
pub(super) fn render_header(cx: &App) -> Div {
    let c = theme::current(cx).colors;
    COLUMNS.iter().fold(
        frame(gpui::transparent_black())
            .text_size(px(text::META))
            .text_color(c.text_muted),
        |row, &(column, label, width)| row.child(cell(column, width).child(label)),
    )
}

/// The colour of a status code, a socket's 101 reading as success.
fn status_color(entry: &ConsoleEntry, theme: &crate::theme::Theme) -> Hsla {
    match entry.status {
        _ if entry.error.is_some() => theme.colors.error,
        0 => theme.colors.text_muted,
        s if s < 300 => theme.colors.status_success,
        s => theme.status_color(s),
    }
}

/// The 3px level bar: a team event, or the entry's level when it is not Info.
/// The levels whose rows carry a coloured bar, as the legend lists them.
/// Info is the unmarked default, so it has no bar and no legend entry.
pub(super) const LEGEND: [(LogLevel, &str); 3] = [
    (LogLevel::Debug, "DEBUG"),
    (LogLevel::Warn, "WARN"),
    (LogLevel::Error, "ERROR"),
];

/// The bar colour of a row at `level`, shared with the legend so the two
/// cannot disagree.
pub(super) fn level_color(level: LogLevel, theme: &crate::theme::Theme) -> Hsla {
    match level {
        LogLevel::Error => theme.colors.error,
        LogLevel::Warn => theme.colors.warning,
        LogLevel::Debug => theme.colors.info,
        LogLevel::Info => gpui::transparent_black(),
    }
}

fn level_bar(entry: &ConsoleEntry, theme: &crate::theme::Theme) -> Hsla {
    if entry.source == ConsoleEntrySource::Team {
        return theme.colors.team_accent;
    }
    level_color(entry.level, theme)
}

/// The URL column's text colour: a warning or error message (an entry with
/// no protocol) reads in its level's colour.
fn url_color(entry: &ConsoleEntry, theme: &crate::theme::Theme) -> Hsla {
    match entry.level {
        LogLevel::Error if entry.protocol.is_empty() => theme.colors.error,
        LogLevel::Warn if entry.protocol.is_empty() => theme.colors.warning,
        _ => theme.colors.text_primary,
    }
}

/// A small tag set after the text it marks, such as TEAM.
fn tag(label: &'static str, fg: Hsla, bg: Hsla) -> Div {
    div()
        .flex_none()
        .px(px(5.0))
        .bg(bg)
        .text_size(px(text::META))
        .text_color(fg)
        .child(label)
}

/// Row `i`, every column's text selectable through `paint`. A column the
/// entry does not have keeps its width, so every row lines up.
pub(super) fn render_entry_row(
    i: usize,
    entry: &ConsoleEntry,
    theme: &crate::theme::Theme,
    paint: &LinePaint,
    cx: &mut gpui::Context<ConsolePanel>,
) -> impl gpui::IntoElement + use<> {
    let c = &theme.colors;
    let is_team = entry.source == ConsoleEntrySource::Team;
    let texts = columns(entry);
    let row = paint
        .track(frame(level_bar(entry, theme)))
        .id(SharedString::from(format!("console-entry-{i}")))
        .debug_selector(move || format!("console-row-{i}"))
        .text_size(px(text::BODY))
        .cursor_text()
        .hover(|s| s.bg(c.row_hover))
        .on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, event: &gpui::MouseDownEvent, _, cx| {
                this.context_menu = Some((i, event.position, selection_text(this)));
                cx.stop_propagation();
                cx.notify();
            }),
        );
    COLUMNS.iter().fold(row, |row, &(column, _, width)| {
        let cell = cell(column, width);
        let Some((_, text, at)) = texts.iter().find(|(col, ..)| *col == column) else {
            return row.child(cell);
        };
        let cell = match column {
            Column::Url => cell
                .debug_selector(move || format!("console-url-{i}"))
                .flex()
                .items_center()
                .gap(px(8.0))
                .text_color(url_color(entry, theme)),
            Column::Method => cell.text_color(theme.method_color(&entry.method)),
            Column::Status => cell
                .flex()
                .items_center()
                .gap(px(4.0))
                .text_color(status_color(entry, theme))
                .when(entry.troubleshoot_hint.is_some(), |el| {
                    el.child(tag("?", c.warning, c.warning.opacity(0.2)))
                }),
            _ => cell.text_color(c.text_secondary),
        };
        let cell = cell.child(paint.text(text.clone(), *at));
        row.child(cell.when(column == Column::Url && is_team, |el| {
            el.child(tag("TEAM", c.team_tag_fg, c.team_tag_bg))
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // FIXED: the legend showed INFO in green, which no row uses, and left
    // out WARN, which rows do.
    #[test]
    fn the_legend_lists_exactly_the_levels_with_a_bar() {
        let theme = crate::theme::Theme::dark();
        let levels = [
            LogLevel::Info,
            LogLevel::Debug,
            LogLevel::Warn,
            LogLevel::Error,
        ];
        for level in levels {
            let has_bar = level_color(level, &theme) != gpui::transparent_black();
            let listed = LEGEND.iter().any(|(l, _)| *l == level);
            assert_eq!(listed, has_bar, "{level:?}");
        }
    }
}
