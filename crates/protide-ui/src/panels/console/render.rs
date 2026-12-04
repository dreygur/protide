use super::context_menu::render_context_menu;
use super::rows;
use super::select::CONSOLE_SURFACE;
use super::*;

use gpui::{
    AnyElement, ElementId, Hsla, MouseButton, Render, Role, Stateful, Toggled, Window, div, list,
    prelude::*, px,
};

use crate::components::selection::{on_press, selection_root};
use crate::components::ui_kit::{ButtonKind, button, status_dot};
use crate::theme::{self, MONO_FONT, text};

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

    /// The console's tools for the dock's tab strip: the level legend, the
    /// TEAM and SYS filters and Clear.
    pub fn render_strip_tools(&self, cx: &mut gpui::Context<Self>) -> AnyElement {
        let theme = theme::current(cx);
        let c = theme.colors.clone();
        let level = |label: &'static str, color: Hsla| {
            div()
                .flex()
                .items_center()
                .gap(px(5.0))
                .px(px(6.0))
                .text_size(px(text::META))
                .text_color(c.text_secondary)
                .child(status_dot(6.0, color, true))
                .child(label)
        };
        div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .children(
                rows::LEGEND
                    .iter()
                    .map(|(l, label)| level(label, rows::level_color(*l, &theme))),
            )
            .child(
                div()
                    .w(px(1.0))
                    .h(px(16.0))
                    .mx(px(4.0))
                    .bg(c.border_control),
            )
            .child(
                filter(
                    "console-toggle-team",
                    "TEAM",
                    "Show team logs",
                    self.show_team,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle_team(cx))),
            )
            .child(
                filter(
                    "console-toggle-system",
                    "SYS",
                    "Show system logs",
                    self.show_system,
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| this.toggle_system(cx))),
            )
            .child(
                button("console-clear", "Clear", ButtonKind::Ghost, cx)
                    .h(px(24.0))
                    .px(px(10.0))
                    .on_click(cx.listener(|this, _, _, cx| this.clear(cx)))
                    .child("Clear"),
            )
            .into_any_element()
    }
}

/// A bordered filter switch showing `text`, named `label`, raised while `on`.
fn filter(
    id: &'static str,
    text: &'static str,
    label: &'static str,
    on: bool,
    cx: &gpui::App,
) -> Stateful<gpui::Div> {
    let c = theme::current(cx).colors;
    div()
        .id(ElementId::from(id))
        .role(Role::Switch)
        .aria_label(label)
        .aria_toggled(Toggled::from(on))
        .px(px(6.0))
        .py(px(2.0))
        .border_1()
        .border_color(c.border_control)
        .text_size(px(text::META))
        .cursor_pointer()
        .when(on, |el| el.bg(c.bg_chip).text_color(c.text_primary))
        .when(!on, |el| {
            el.text_color(c.text_secondary)
                .hover(|s| s.text_color(c.text_primary))
        })
        .child(text)
}

impl Render for ConsolePanel {
    fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let theme = crate::theme::current(cx);
        let entry_count = self.entries.len();
        let context_menu = self.context_menu.clone();

        div()
            .id("console-panel")
            .size_full()
            .flex()
            .flex_col()
            .pt(px(4.0))
            .bg(theme.colors.bg_dock)
            .track_focus(&self.focus)
            .child(rows::render_header(cx))
            .child(
                selection_root(&self.selection, cx)
                    .id("console-entries")
                    .w_full()
                    .flex_1()
                    .font_family(MONO_FONT)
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
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(text::BODY))
                                .text_color(theme.colors.text_muted)
                                .child("No requests yet."),
                        )
                    }),
            )
            .when_some(context_menu, |el, (idx, pos, selected)| {
                let Some(entry) = self.entries.get(idx) else {
                    return el;
                };
                el.children(render_context_menu(
                    entry.clone(),
                    pos,
                    selected,
                    window,
                    cx,
                ))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::accesskit::Node;
    use gpui::{Element, TestAppContext};

    #[gpui::test]
    fn a_filter_is_a_named_switch_reporting_its_state(cx: &mut TestAppContext) {
        crate::test_support::init_theme(cx);
        cx.update(|cx| {
            for (on, toggled) in [(true, Toggled::True), (false, Toggled::False)] {
                let el = filter("f", "TEAM", "Show team logs", on, cx);
                let mut node = Node::new(Role::Unknown);
                el.write_a11y_info(&mut node);
                assert_eq!(el.a11y_role(), Some(Role::Switch));
                assert_eq!(node.label(), Some("Show team logs"));
                assert_eq!(node.toggled(), Some(toggled));
            }
        });
    }
}
