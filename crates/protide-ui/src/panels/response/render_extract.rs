use super::json_select::Site;
use super::render_headers::copy_button;
use super::*;
use crate::components::code_input;
use crate::components::icons::{ICON_ALERT, ICON_SEARCH};
use crate::components::selection::selectable_code;
use crate::components::ui_kit::{ButtonKind, button, empty_state, input_group};
use gpui::Role;

/// The patterns the Quick chips fill in and run.
const QUICK: [&str; 4] = ["$.data", "$[0]", "$.id", "$.token"];

impl ResponsePanel {
    pub(super) fn render_extract_tab(
        &self,
        response: &ResponseData,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let theme = theme::current(cx);
        let c = &theme.colors;
        let body = response.body.trim();
        if !body.starts_with('{') && !body.starts_with('[') {
            return empty_state(
                ICON_ALERT,
                "JSONPath extraction requires JSON response",
                "",
                None,
                cx,
            )
            .into_any_element();
        }

        let input_row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(8.0))
            .text_size(px(theme::text::BODY))
            .child(div().text_color(c.text_soft).child("JSONPath:"))
            .child(input_group(
                div()
                    .flex_1()
                    .h(px(theme::sizes::INPUT_MD))
                    .child(code_input(&self.jsonpath_input)),
                "jsonpath-input",
                "JSONPath",
            ))
            .child(
                button("extract-btn", "Extract", ButtonKind::Primary, cx)
                    .h(px(theme::sizes::INPUT_MD))
                    .on_click(cx.listener(|this, _, _, cx| this.run_extraction(cx)))
                    .child("Extract"),
            );

        let quick_row = div()
            .w_full()
            .flex()
            .items_center()
            .gap(px(6.0))
            .text_size(px(theme::text::META))
            .child(div().text_color(c.text_secondary).child("Quick:"))
            .children(QUICK.map(|pattern| {
                div()
                    .id(SharedString::from(format!("pattern-{pattern}")))
                    .role(Role::Button)
                    .aria_label(pattern)
                    .px(px(8.0))
                    .py(px(3.0))
                    .bg(c.bg_elevated)
                    .border_1()
                    .border_color(c.border_control)
                    .font_family(theme::MONO_FONT)
                    .text_color(c.text_soft)
                    .cursor_pointer()
                    .hover(|s| s.bg(c.menu_hover))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.jsonpath_input.update(cx, |input, cx| {
                            input.set_value(pattern, window, cx);
                        });
                        this.run_extraction(cx);
                    }))
                    .child(pattern)
            }));

        let result = match &self.extraction_result {
            Some(Ok(value)) => self.extracted(value.clone(), cx),
            Some(Err(error)) => self.failure_state(
                "Extraction failed",
                Site::ExtractError.key(0),
                error.clone(),
                cx,
            ),
            None => empty_state(
                ICON_SEARCH,
                "Enter a JSONPath expression and click Extract",
                "",
                None,
                cx,
            )
            .into_any_element(),
        };

        // Grows past the view with a long value, which the tab then scrolls.
        div()
            .w_full()
            .min_h_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(input_row)
            .child(quick_row)
            .child(div().w_full().flex_1().flex().flex_col().child(result))
            .into_any_element()
    }

    /// The bordered result box: a green "Extracted: <path>" head with Copy
    /// over the value, highlighted.
    fn extracted(&self, value: String, cx: &Context<Self>) -> gpui::AnyElement {
        let theme = theme::current(cx);
        let c = &theme.colors;
        let path = self.jsonpath_input.read(cx).value().to_string();
        let copied = self.copy_feedback == Some(CopyFeedback::Extract);
        let head = div()
            .w_full()
            .px(px(12.0))
            .py(px(8.0))
            .flex()
            .items_center()
            .justify_between()
            .border_b_1()
            .border_color(c.border)
            .bg(c.success.opacity(0.1))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(theme::text::META))
                    .text_color(c.success)
                    .child(icon(ICON_CHECK, ICON_SM, c.success))
                    .child("Extracted:")
                    .child(div().font_family(theme::MONO_FONT).child(path)),
            )
            .child(
                copy_button("copy-extract-btn", copied, cx).on_click(cx.listener(
                    move |this, _, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
                        this.show_copy_feedback(CopyFeedback::Extract, cx);
                    },
                )),
            );
        let shown = self.extraction_text.clone();
        div()
            .w_full()
            .flex_1()
            .flex()
            .flex_col()
            .border_1()
            .border_color(c.border_control)
            .bg(c.bg_secondary)
            .child(head)
            .child(
                div()
                    .flex_1()
                    .p(px(12.0))
                    .font_family(theme::MONO_FONT)
                    .text_size(px(theme::CODE_FONT_SIZE))
                    .line_height(px(20.0))
                    .text_color(c.text_primary)
                    .child(selectable_code(
                        &self.text_selection,
                        Site::ExtractValue.key(0),
                        shown,
                        "json",
                        cx,
                    )),
            )
            .into_any_element()
    }
}
