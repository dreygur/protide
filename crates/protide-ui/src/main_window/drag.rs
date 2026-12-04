use super::*;
use crate::components::ui_kit::resize_handle;
use gpui::{
    Axis, Context, ElementId, IntoElement, MouseButton, MouseDownEvent, ParentElement, Styled,
    deferred, div, prelude::*, px,
};

/// Narrowest the request or the response may get when dragging the split.
const MIN_SPLIT_SIDE: f32 = 280.0;

impl MainWindow {
    /// A 1px divider that drags: `Axis::Horizontal` between columns,
    /// `Axis::Vertical` between rows. Its 4px grab area straddles the line
    /// and lies over both neighbours; `on_down` starts the drag. Screen
    /// readers see a splitter named `label`.
    pub(super) fn split_handle(
        &self,
        id: impl Into<ElementId>,
        label: &'static str,
        axis: Axis,
        active: bool,
        on_down: impl Fn(&mut Self, &MouseDownEvent) + 'static,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let line = div()
            .relative()
            .flex_none()
            .bg(theme::current(cx).colors.border);
        let grab = resize_handle(id, label, axis, active, cx)
            .absolute()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    on_down(this, event);
                    cx.notify();
                }),
            );
        let offset = px((1.0 - crate::theme::sizes::RESIZE_HANDLE) / 2.0);
        match axis {
            Axis::Horizontal => line
                .w(px(1.0))
                .h_full()
                .child(deferred(grab.top_0().left(offset))),
            Axis::Vertical => line
                .h(px(1.0))
                .w_full()
                .child(deferred(grab.left_0().top(offset))),
        }
    }

    pub(super) fn render_drag_overlay(
        &mut self,
        is_col_drag: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        div()
            .id("resize-drag-overlay")
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .h_full()
            .when(is_col_drag, |el| el.cursor_col_resize())
            .when(!is_col_drag, |el| el.cursor_row_resize())
            .on_mouse_move(
                cx.listener(|this, event: &gpui::MouseMoveEvent, _window, cx| {
                    let mouse_x = f32::from(event.position.x);
                    let mouse_y = f32::from(event.position.y);
                    if let Some((start_x, start_w)) = this.drag_sidebar {
                        this.aside_widths[this.sidebar_view as usize] =
                            (start_w + mouse_x - start_x).clamp(180.0, 720.0);
                    }
                    if let Some((start_x, start_ratio)) = this.drag_response
                        && this.split_width > 2.0 * MIN_SPLIT_SIDE
                    {
                        let min = MIN_SPLIT_SIDE / this.split_width;
                        this.request_ratio = (start_ratio + (mouse_x - start_x) / this.split_width)
                            .clamp(min, 1.0 - min);
                    }
                    if let Some((start_x, start_w)) = this.drag_codegen {
                        this.codegen_panel_width =
                            (start_w - (mouse_x - start_x)).clamp(250.0, 800.0);
                    }
                    if let Some((start_y, start_h)) = this.drag_dock {
                        this.dock_heights[this.dock_tab as usize] =
                            (start_h - (mouse_y - start_y)).clamp(120.0, 700.0);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _window, cx| {
                    if this.drag_sidebar.take().is_some() {
                        let view = this.sidebar_view;
                        crate::prefs::set_f32(&aside_pref(view), this.aside_widths[view as usize]);
                    }
                    if this.drag_response.take().is_some() {
                        crate::prefs::set_f32(REQUEST_RATIO_PREF, this.request_ratio);
                    }
                    if this.drag_codegen.take().is_some() {
                        crate::prefs::set_f32(CODEGEN_WIDTH_PREF, this.codegen_panel_width);
                    }
                    if this.drag_dock.take().is_some() {
                        let tab = this.dock_tab;
                        crate::prefs::set_f32(&dock_pref(tab), this.dock_heights[tab as usize]);
                    }
                    cx.notify();
                }),
            )
    }
}
