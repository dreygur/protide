use super::{RowStatus, RunnerPanel};
use crate::components::icons::{ICON_CHECK, ICON_CLOSE, ICON_PLAY, ICON_SM, icon};
use crate::components::selection::{selectable, selection_root, surface_of};
use crate::components::ui_kit::{ButtonKind, button, dock_toolbar};
use crate::theme::{self, MONO_FONT, text};
use gpui::{
    AnyElement, Context, IntoElement, MouseButton, ParentElement, Render, Styled, Window, div,
    prelude::*, px,
};

/// Text sites of a row, each keyed by row through `surface_of`.
const NAME: u8 = 0;
pub(super) const ERROR: u8 = 1;

impl RunnerPanel {
    /// Row `i`'s mark: a check, an X, a play mark while it runs, or a dot
    /// while it waits.
    fn mark(status: &RowStatus, cx: &Context<Self>) -> AnyElement {
        let c = theme::current(cx).colors;
        let (path, color) = match status {
            RowStatus::Passed => (ICON_CHECK, c.success),
            RowStatus::Failed(_) => (ICON_CLOSE, c.error),
            RowStatus::Running => (ICON_PLAY, c.accent),
            RowStatus::Pending => {
                return div()
                    .w(px(12.0))
                    .flex()
                    .justify_center()
                    .text_color(c.text_muted)
                    .child("·")
                    .into_any_element();
            }
        };
        icon(path, ICON_SM, color).into_any_element()
    }

    /// The tallies under the rows: passed, failed and, while running, progress.
    fn render_footer(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let failed = self.failed();
        div()
            .flex_none()
            .h(px(28.0))
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(12.0))
            .border_t_1()
            .border_color(c.border)
            .bg(c.bg_secondary)
            .text_size(px(text::META))
            .child(
                div()
                    .text_color(c.success)
                    .child(format!("{} passed", self.passed())),
            )
            .child(
                div()
                    .text_color(if failed > 0 { c.error } else { c.text_muted })
                    .child(format!("{failed} failed")),
            )
            .when(self.running, |el| {
                el.child(div().text_color(c.text_muted).child(format!(
                    "{}/{} done",
                    self.done(),
                    self.total
                )))
            })
    }
}

impl Render for RunnerPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let (running, total, done) = (self.running, self.total, self.done());
        let rows = self.rows.clone();

        div()
            .id("runner-panel")
            .size_full()
            .flex()
            .flex_col()
            .bg(c.bg_dock)
            .text_size(px(text::BODY))
            .child(
                dock_toolbar("Collection Runner", cx)
                    .child(div().flex_1())
                    .when(running, |el| {
                        el.child(
                            button(
                                "runner-stop-btn",
                                "Stop",
                                ButtonKind::Outline(Some(c.error)),
                                cx,
                            )
                            .h(px(24.0))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| this.stop(cx)),
                            )
                            .child("Stop"),
                        )
                    }),
            )
            .when(total > 0, |el| {
                let done = done as f32 / total as f32;
                el.child(
                    div()
                        .flex_none()
                        .w_full()
                        .h(px(3.0))
                        .bg(c.border)
                        .child(div().h_full().w(gpui::relative(done)).bg(c.accent)),
                )
            })
            .child(
                selection_root(&self.selection, cx)
                    .id("runner-rows")
                    .flex_1()
                    .w_full()
                    .overflow_scroll()
                    .track_scroll(&self.scroll)
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .px(px(8.0))
                    .py(px(6.0))
                    .children(rows.iter().enumerate().map(|(i, row)| {
                        let error = match &row.status {
                            RowStatus::Failed(e) => Some(e.clone()),
                            _ => None,
                        };
                        let mark = Self::mark(&row.status, cx);
                        let name =
                            selectable(&self.selection, surface_of(NAME, i), row.name.clone(), cx);
                        div()
                            .flex_none()
                            .flex()
                            .flex_col()
                            .px(px(8.0))
                            .py(px(4.0))
                            .when(row.status == RowStatus::Running, |el| el.bg(c.row_hover))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .text_color(c.text_primary)
                                    .child(mark)
                                    .child(name),
                            )
                            .when_some(error, |el, err| {
                                el.child(
                                    div()
                                        .ml(px(20.0))
                                        .font_family(MONO_FONT)
                                        .text_size(px(text::META))
                                        .text_color(c.error)
                                        .child(selectable(
                                            &self.selection,
                                            surface_of(ERROR, i),
                                            err,
                                            cx,
                                        )),
                                )
                            })
                    }))
                    .when(rows.is_empty() && !running, |el| {
                        el.child(
                            div()
                                .h(px(80.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_size(px(text::META))
                                .text_color(c.text_muted)
                                .child("No requests run yet"),
                        )
                    }),
            )
            .when(!rows.is_empty(), |el| el.child(self.render_footer(cx)))
    }
}
