use super::context_menu::render_context_menu;
use super::rows;
use super::select::CONSOLE_SURFACE;
use super::*;

use gpui::{FontWeight, MouseButton, Render, SharedString, Window, div, list, prelude::*, px};

use crate::components::selection::{on_press, selection_root};

impl ConsolePanel {
    /// List row `ix`: entry `ix`, or nothing when the filters hide it.
    fn render_row(&mut self, ix: usize, cx: &mut gpui::Context<Self>) -> gpui::AnyElement {
        let Some(entry) = self.entries.get(ix).filter(|entry| self.shows(entry)) else {
            return div().into_any_element();
        };
        let theme = crate::theme::current(cx);
        let paint = self.selection.paint(CONSOLE_SURFACE, ix, &theme.colors);
        rows::render_entry_row(ix, entry, &theme, &paint, cx).into_any_element()
    }
}

impl Render for ConsolePanel {
    fn render(&mut self, _window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let theme = crate::theme::current(cx);
        let entry_count = self.entries.len();
        let context_menu = self.context_menu.clone();

        div()
            .id("console-panel")
            .w_full()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.colors.bg_primary)
            .border_t_1()
            .border_color(theme.colors.border)
            .track_focus(&self.focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.context_menu.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .child(render_header(self, entry_count, &theme, cx))
            .child(
                selection_root(&self.selection, cx)
                    .id("console-entries")
                    .w_full()
                    .flex_1()
                    .on_mouse_down(MouseButton::Left, on_press(CONSOLE_SURFACE, cx))
                    .when(entry_count > 0, |el| {
                        el.child(
                            list(
                                self.list.clone(),
                                cx.processor(|this, ix, _, cx| this.render_row(ix, cx)),
                            )
                            .size_full(),
                        )
                    })
                    .when(entry_count == 0, |el| {
                        el.child(
                            div()
                                .w_full()
                                .h_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(theme.colors.text_muted)
                                        .child("No requests yet."),
                                ),
                        )
                    }),
            )
            .when_some(context_menu, |el, (idx, pos, selected)| {
                if let Some(entry) = self.entries.get(idx) {
                    el.child(render_context_menu(
                        entry.clone(),
                        pos,
                        selected,
                        &theme,
                        cx,
                    ))
                } else {
                    el
                }
            })
    }
}

fn render_header(
    panel: &ConsolePanel,
    entry_count: usize,
    theme: &crate::theme::Theme,
    cx: &mut gpui::Context<ConsolePanel>,
) -> impl IntoElement {
    use crate::components::icons::{ICON_CLOSE, ICON_SM, icon};
    div()
        .w_full()
        .h(px(32.0))
        .flex()
        .items_center()
        .px(px(12.0))
        .gap(px(8.0))
        .bg(theme.colors.bg_secondary)
        .border_b_1()
        .border_color(theme.colors.border)
        .child(
            div()
                .text_size(px(11.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.colors.text_secondary)
                .child("CONSOLE"),
        )
        .child(
            div()
                .px(px(5.0))
                .py(px(1.0))
                .bg(theme.colors.accent.opacity(0.15))
                .text_size(px(10.0))
                .text_color(theme.colors.accent)
                .child(SharedString::from(format!("{}", entry_count))),
        )
        .child(div().flex_1())
        .child(level_chip("INFO", theme.colors.success, theme))
        .child(level_chip("DEBUG", theme.colors.info, theme))
        .child(level_chip("ERROR", theme.colors.error, theme))
        .child(
            div()
                .id("console-toggle-team")
                .px(px(5.0))
                .py(px(1.0))
                .flex_shrink_0()
                .cursor_pointer()
                .bg(if panel.show_team {
                    theme.colors.team_accent.opacity(0.15)
                } else {
                    gpui::Hsla::default()
                })
                .text_size(px(9.0))
                .font_weight(FontWeight::BOLD)
                .text_color(if panel.show_team {
                    theme.colors.team_accent
                } else {
                    theme.colors.text_muted.opacity(0.5)
                })
                .hover(|s| s.bg(theme.colors.team_accent.opacity(0.1)))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_team(cx)))
                .child("TEAM"),
        )
        .child(
            div()
                .id("console-toggle-system")
                .px(px(5.0))
                .py(px(1.0))
                .flex_shrink_0()
                .cursor_pointer()
                .bg(if panel.show_system {
                    theme.colors.info.opacity(0.15)
                } else {
                    gpui::Hsla::default()
                })
                .text_size(px(9.0))
                .font_weight(FontWeight::BOLD)
                .text_color(if panel.show_system {
                    theme.colors.info
                } else {
                    theme.colors.text_muted.opacity(0.5)
                })
                .hover(|s| s.bg(theme.colors.info.opacity(0.1)))
                .on_click(cx.listener(|this, _, _, cx| this.toggle_system(cx)))
                .child("SYS"),
        )
        .child(div().w(px(6.0)))
        .child(
            div()
                .id("console-clear")
                .px(px(8.0))
                .h(px(22.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .text_size(px(11.0))
                .text_color(theme.colors.text_muted)
                .cursor_pointer()
                .hover(|s| s.bg(theme.colors.bg_tertiary))
                .on_click(cx.listener(|this, _, _, cx| this.clear(cx)))
                .child(icon(ICON_CLOSE, ICON_SM, theme.colors.text_muted))
                .child("Clear"),
        )
}

fn level_chip(
    label: &'static str,
    color: gpui::Hsla,
    _theme: &crate::theme::Theme,
) -> gpui::AnyElement {
    div()
        .px(px(5.0))
        .py(px(1.0))
        .bg(color.opacity(0.12))
        .text_size(px(9.0))
        .font_weight(FontWeight::BOLD)
        .text_color(color.opacity(0.7))
        .child(label)
        .into_any_element()
}
