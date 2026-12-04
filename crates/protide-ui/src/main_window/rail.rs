//! The 48px left rail and the aside it switches.

use super::shortcuts::SIDEBAR_KEYS;
use super::*;
use crate::components::icons::{ICON_BOOK, ICON_BRACES, ICON_FOLDER, ICON_TIMER, ICON_XL};
use crate::components::ui_kit::{left_bar, tooltip_keys, tooltip_text};
use crate::theme::sizes;
use gpui::{
    AnyElement, Axis, Context, IntoElement, ParentElement, Role, Styled, div, prelude::*, px,
};

fn rail_icon(view: SidebarView) -> &'static str {
    match view {
        SidebarView::Collections => ICON_FOLDER,
        SidebarView::History => ICON_TIMER,
        SidebarView::Environments => ICON_BRACES,
        SidebarView::ApiExplorer => ICON_BOOK,
    }
}

impl MainWindow {
    /// One button per sidebar view. The lit one hides the aside when clicked.
    pub(super) fn render_rail(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        div()
            .id("rail")
            .role(Role::TabList)
            .aria_label("Sidebar")
            .w(px(sizes::RAIL))
            .h_full()
            .flex_none()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(4.0))
            .py(px(8.0))
            .border_r_1()
            .border_color(c.border)
            .children(SidebarView::ALL.map(|view| {
                let active = !self.sidebar_collapsed && self.sidebar_view == view;
                let button = div()
                    .id(("rail", view as usize))
                    .role(Role::Tab)
                    .aria_label(view.label())
                    .aria_selected(active)
                    .debug_selector(move || format!("rail-{}", view.label()))
                    .size(px(sizes::RAIL_BUTTON))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_sidebar_view(view, cx)))
                    .child(icon(
                        rail_icon(view),
                        ICON_XL,
                        if active {
                            c.text_primary
                        } else {
                            c.text_secondary
                        },
                    ));
                if active {
                    button
                        .bg(c.bg_elevated)
                        .shadow(left_bar(c.accent))
                        .tooltip(tooltip_keys("Hide sidebar", SIDEBAR_KEYS))
                } else {
                    button
                        .hover(|s| s.bg(c.hover))
                        .tooltip(tooltip_text(view.label()))
                }
            }))
    }

    /// The aside: the rail's view at its width, and its resize divider.
    pub(super) fn render_aside(&self, cx: &Context<Self>) -> [AnyElement; 2] {
        let c = theme::current(cx).colors;
        let width = self.aside_widths[self.sidebar_view as usize];
        let body: AnyElement = if self.sidebar_view == SidebarView::ApiExplorer {
            self.docs_panel.clone().into_any_element()
        } else {
            self.explorer.clone().into_any_element()
        };
        [
            div()
                .id("aside")
                .w(px(width))
                .h_full()
                .flex_none()
                .bg(c.bg_secondary)
                .overflow_hidden()
                .child(body)
                .into_any_element(),
            self.split_handle(
                "sidebar-resize-handle",
                "Resize sidebar",
                Axis::Horizontal,
                self.drag_sidebar.is_some(),
                move |this, event| this.drag_sidebar = Some((f32::from(event.position.x), width)),
                cx,
            )
            .into_any_element(),
        ]
    }
}
