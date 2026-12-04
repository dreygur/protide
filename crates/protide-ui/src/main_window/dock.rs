//! The bottom dock: Console, Mock server and Runner tabs under the request
//! and response.

use super::*;
use crate::components::icons::ICON_CLOSE;
use crate::components::ui_kit::{
    count_chip, icon_btn, status_dot, tab_item, tab_row, tab_strip, tooltip_text,
};
use gpui::{AnyElement, Axis, Context, IntoElement, ParentElement, Styled, div, prelude::*, px};

impl MainWindow {
    /// The dock's divider and the dock itself, at the open tab's height.
    pub(super) fn render_dock(&mut self, cx: &mut Context<Self>) -> [AnyElement; 2] {
        let c = theme::current(cx).colors;
        let tab = self.dock_tab;
        let height = self.dock_heights[tab as usize];
        let count = self.console_panel.read(cx).entry_count();
        let mock_running = self.mock_server_panel.read(cx).is_running();

        let tabs = DockTab::ALL.map(|t| {
            tab_item(("dock-tab", t as usize), t.label(), t == tab, cx)
                .debug_selector(move || format!("dock-tab-{}", t.label()))
                .when(t == DockTab::Console && count > 0, |el| {
                    el.child(count_chip(count.to_string(), None, cx))
                })
                .when(t == DockTab::MockServer && mock_running, |el| {
                    el.child(status_dot(6.0, c.accent, true))
                })
                .on_click(cx.listener(move |this, _, _, cx| this.show_dock(t, cx)))
        });
        let tools = (tab == DockTab::Console).then(|| {
            self.console_panel
                .update(cx, |p, cx| p.render_strip_tools(cx))
        });
        let body: AnyElement = match tab {
            DockTab::Console => self.console_panel.clone().into_any_element(),
            DockTab::MockServer => self.mock_server_panel.clone().into_any_element(),
            DockTab::Runner => self.runner_panel.clone().into_any_element(),
        };

        [
            self.split_handle(
                "dock-resize-handle",
                "Resize dock",
                Axis::Vertical,
                self.drag_dock.is_some(),
                move |this, event| this.drag_dock = Some((f32::from(event.position.y), height)),
                cx,
            )
            .into_any_element(),
            div()
                .id("dock")
                .w_full()
                .h(px(height))
                .flex_none()
                .flex()
                .flex_col()
                .bg(c.bg_dock)
                .child(
                    tab_strip(cx)
                        .px(px(4.0))
                        .child(tab_row("dock-tabs", "Dock").children(tabs))
                        .children(tools)
                        .child(
                            icon_btn("dock-close", "Close dock", ICON_CLOSE, cx)
                                .ml(px(6.0))
                                .tooltip(tooltip_text("Close dock"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.dock_open = false;
                                    cx.notify();
                                })),
                        ),
                )
                .child(div().flex_1().min_h_0().overflow_hidden().child(body))
                .into_any_element(),
        ]
    }
}
