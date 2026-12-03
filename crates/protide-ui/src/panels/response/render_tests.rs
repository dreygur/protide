use super::json_select::Site;
use super::*;
use crate::components::icons::ICON_INBOX;
use crate::components::selection::selectable_text;
use crate::components::ui_kit::empty_state;

impl ResponsePanel {
    pub(super) fn render_tests_tab(&self, cx: &Context<Self>) -> gpui::AnyElement {
        let theme = theme::current(cx);
        let test_count = self.test_results.len();
        let passed_count = self.test_results.iter().filter(|t| t.passed).count();
        let failed_count = test_count - passed_count;

        if test_count == 0 {
            return empty_state(
                ICON_INBOX,
                "No tests have been run yet",
                "Add tests in the Scripts tab and send a request",
                None,
                cx,
            )
            .into_any_element();
        }
        let pill = |tone: gpui::Hsla, mark: &'static str, label: String| {
            div()
                .px(px(10.0))
                .py(px(6.0))
                .flex()
                .items_center()
                .gap(px(6.0))
                .bg(tone.opacity(0.12))
                .text_size(px(theme::text::BODY))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(tone)
                .child(icon(mark, ICON_SM, tone))
                .child(label)
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .pb(px(12.0))
                    .child(pill(
                        theme.colors.success,
                        ICON_CHECK,
                        format!("{passed_count} passed"),
                    ))
                    .when(failed_count > 0, |el| {
                        el.child(pill(
                            theme.colors.error,
                            ICON_CLOSE,
                            format!("{failed_count} failed"),
                        ))
                    }),
            )
            // Test results list
            .child(
                div()
                    .id("tests-list")
                    .flex_1()
                    .w_full()
                    .overflow_scroll()
                    .border_1()
                    .border_color(theme.colors.border_control)
                    .bg(theme.colors.bg_secondary)
                    .children(self.test_results.iter().enumerate().map(|(i, result)| {
                        let is_last = i == test_count - 1;
                        let text = |site: Site, value: String| {
                            selectable_text(&self.text_selection, site.key(i), value, cx)
                        };
                        div()
                            .w_full()
                            .px(px(12.0))
                            .py(px(10.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .when(!is_last, |el| {
                                el.border_b_1()
                                    .border_color(theme.colors.border.opacity(0.6))
                            })
                            // Status icon
                            .child(
                                div()
                                    .size(px(20.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .when(result.passed, |el| {
                                        el.bg(theme.colors.success.opacity(0.15)).child(icon(
                                            ICON_CHECK,
                                            ICON_SM,
                                            theme.colors.success,
                                        ))
                                    })
                                    .when(!result.passed, |el| {
                                        el.bg(theme.colors.error.opacity(0.15)).child(icon(
                                            ICON_CLOSE,
                                            ICON_SM,
                                            theme.colors.error,
                                        ))
                                    }),
                            )
                            // Test name
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(theme.colors.text_primary)
                                            .child(text(Site::TestName, result.name.clone())),
                                    )
                                    .when(!result.passed && !result.expected.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(
                                                    div()
                                                        .text_size(px(theme::text::META))
                                                        .text_color(theme.colors.text_secondary)
                                                        .child(text(
                                                            Site::TestExpected,
                                                            format!(
                                                                "Expected: {}",
                                                                result.expected
                                                            ),
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(theme::text::META))
                                                        .text_color(theme.colors.text_secondary)
                                                        .child(text(
                                                            Site::TestActual,
                                                            format!("Actual: {}", result.actual),
                                                        )),
                                                ),
                                        )
                                    }),
                            )
                    })),
            )
            .into_any_element()
    }
}
