use super::render_menus::body_menu;
use super::*;
use crate::components::clip::clip_lines;
use crate::components::selection::selection_root;
use crate::components::ui_kit::with_context_menu;

impl Render for ResponsePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some((text, lang)) = self.body_pending.take() {
            self.body_viewer.update(cx, |s, cx| {
                s.set_value(clip_lines(&text), window, cx);
                s.set_highlighter(&lang, cx);
            });
        }
        let theme = theme::current(cx);
        let is_col_dragging = self.resp_col_drag.is_some();
        div()
            .id("response-panel-root")
            .size_full()
            .flex()
            .flex_col()
            .relative()
            .bg(theme.colors.bg_primary)
            .child(self.render_tabs(cx))
            .child(with_context_menu(
                selection_root(&self.text_selection, cx)
                    .id("response-content")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .children(self.render_status_row(window, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .p(px(12.0))
                            .overflow_hidden()
                            .relative()
                            .child(self.render_content(cx)),
                    ),
                body_menu(cx.weak_entity()),
            ))
            // Column resize overlay
            .when(is_col_dragging, |el| {
                el.child(
                    deferred(
                        div()
                            .id("resp-col-resize-overlay")
                            .absolute()
                            .top_0()
                            .left_0()
                            .size_full()
                            .cursor_col_resize()
                            .on_mouse_move(cx.listener(
                                |this, event: &gpui::MouseMoveEvent, _, cx| {
                                    if this.drag_column(f32::from(event.position.x)) {
                                        cx.notify();
                                    }
                                },
                            ))
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.resp_col_drag = None;
                                    cx.notify();
                                }),
                            ),
                    )
                    .with_priority(2),
                )
            })
    }
}
