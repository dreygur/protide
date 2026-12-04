use super::*;
use crate::components::icons::{ICON_PANEL_CLOSE, ICON_PANEL_OPEN};
use crate::components::ui_kit::{count_chip, icon_btn, tab_item, tab_strip, tooltip_text};
use gpui::{App, ClickEvent};

impl ResponsePanel {
    /// The 36px tab strip, its Collapse response button at the right.
    pub(super) fn render_tabs(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::current(cx);
        let active_tab = self.active_tab;
        let test_count = self.test_results.len();
        let passed_count = self.test_results.iter().filter(|t| t.passed).count();
        // Neutral with green text while every test passes, red once one fails.
        let tests_chip = |cx: &Context<Self>| {
            let ratio = format!("{passed_count}/{test_count}");
            if passed_count == test_count {
                count_chip(ratio, None, cx).text_color(theme.colors.success)
            } else {
                count_chip(ratio, Some(theme.colors.error), cx)
            }
        };

        tab_strip(cx)
            .pl(px(4.0))
            .pr(px(8.0))
            .child(
                div()
                    .id("response-tabs")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .overflow_scroll()
                    .children(Tab::ALL.iter().copied().enumerate().map(|(i, tab)| {
                        tab_item(
                            SharedString::from(format!("response-tab-{i}")),
                            tab.label(),
                            tab == active_tab,
                            cx,
                        )
                        .when(tab == Tab::Tests && test_count > 0, |el| {
                            el.child(tests_chip(cx))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| this.set_tab(tab, cx)))
                    })),
            )
            .child(
                icon_btn("response-collapse", ICON_PANEL_CLOSE, cx)
                    .debug_selector(|| "response-collapse".to_string())
                    .tooltip(tooltip_text("Collapse response"))
                    .on_click(cx.listener(|_, _, _, cx| cx.emit(ResponseEvent::ToggleCollapse))),
            )
    }
}

/// The 36px strip a collapsed response panel folds to: Expand response over
/// the word "Response", its letters stacked. The window places it and gives
/// `on_expand`.
pub fn collapsed_response_strip(
    on_expand: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let c = theme::current(cx).colors;
    div()
        .id("response-collapsed")
        .flex_none()
        .w(px(theme::sizes::TAB_STRIP))
        .h_full()
        .pt(px(4.0))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(12.0))
        .bg(c.bg_secondary)
        .border_l_1()
        .border_color(c.border)
        .child(
            icon_btn("response-expand", ICON_PANEL_OPEN, cx)
                .tooltip(tooltip_text("Expand response"))
                .on_click(on_expand),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .text_size(px(theme::text::BODY))
                .text_color(c.text_secondary)
                .children("Response".chars().map(|ch| div().child(ch.to_string()))),
        )
}
