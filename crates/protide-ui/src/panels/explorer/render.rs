use super::env_input::EditEnd;
use super::*;
use crate::theme::{sizes, text};
use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, MouseButton, MouseMoveEvent, MouseUpEvent,
    ParentElement, Render, Styled, Window, canvas, deferred, div, px,
};
use gpui_component::input;

/// The 36px title row of a sidebar view. Caller adds the title and tools.
pub(super) fn aside_header(cx: &Context<ExplorerPanel>) -> Div {
    let c = theme::current(cx).colors;
    div()
        .flex_none()
        .w_full()
        .h(px(sizes::TAB_STRIP))
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .text_size(px(text::BODY))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(c.text_primary)
}

impl Render for ExplorerPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::current(cx);
        let view: AnyElement = match self.view {
            SidebarView::History => self.render_history_view(cx).into_any_element(),
            SidebarView::Environments => {
                self.render_environments_view(window, cx).into_any_element()
            }
            // API Explorer is DocsPanel's view; the window shows that panel instead.
            SidebarView::Collections | SidebarView::ApiExplorer => {
                self.render_collections_view(window, cx).into_any_element()
            }
        };

        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(theme.colors.bg_secondary)
            // An input lets Escape through when it has nothing of its own to drop.
            .on_action(cx.listener(|this, _: &input::Escape, window, cx| {
                if !this.end_edit(EditEnd::Cancel, window, cx) {
                    cx.propagate();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.renaming_item.is_some() {
                        this.cancel_rename(cx);
                    }
                }),
            )
            .child({
                let entity = cx.entity();
                canvas(
                    move |bounds, _, cx| {
                        entity.update(cx, |this, _| {
                            this.panel_bounds = bounds;
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full()
            })
            .child(view)
            .when(self.env_col_drag.is_some(), |el| {
                el.child(
                    deferred(
                        div()
                            .id("env-col-resize-overlay")
                            .absolute()
                            .top_0()
                            .left_0()
                            .w_full()
                            .h_full()
                            .cursor_col_resize()
                            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                                if let Some((start_x, start_w)) = this.env_col_drag {
                                    let delta = f32::from(event.position.x) - start_x;
                                    this.env_col_key_w = (start_w + delta).clamp(40.0, 300.0);
                                    cx.notify();
                                }
                            }))
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.env_col_drag = None;
                                    cx.notify();
                                }),
                            ),
                    )
                    .with_priority(1),
                )
            })
            .when(self.env_row_drag.is_some(), |el| {
                el.child(
                    deferred(
                        div()
                            .id("env-row-drag-overlay")
                            .absolute()
                            .inset_0()
                            .cursor_grab()
                            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                                if let Some((src, start_y)) = this.env_row_drag {
                                    let len = this
                                        .env_state
                                        .active()
                                        .map(|e| e.variables.len())
                                        .unwrap_or(0);
                                    if len > 1 {
                                        let delta = f32::from(event.position.y) - start_y;
                                        let rows = (delta / sizes::INPUT_MD).round() as i32;
                                        let idx =
                                            (src as i32 + rows).clamp(0, len as i32 - 1) as usize;
                                        if this.env_row_drag_over != Some(idx) {
                                            this.env_row_drag_over = Some(idx);
                                            cx.notify();
                                        }
                                    }
                                }
                            }))
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _: &MouseUpEvent, _, cx| {
                                    let drag = this.env_row_drag.take();
                                    let over = this.env_row_drag_over.take();
                                    if let (Some((src, _)), Some(dst)) = (drag, over)
                                        && src != dst
                                    {
                                        this.reorder_env_var(src, dst, cx);
                                    }
                                    cx.notify();
                                }),
                            ),
                    )
                    .with_priority(2),
                )
            })
            .when_some(self.context_menu.clone(), |el, (path, position)| {
                el.child(
                    div()
                        .id("context-menu-backdrop")
                        .absolute()
                        .inset_0()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.close_context_menu(cx);
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|this, _, _, cx| {
                                this.close_context_menu(cx);
                            }),
                        ),
                )
                .child(self.render_context_menu(path, position, cx))
            })
    }
}
