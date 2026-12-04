use super::json_select::HEADERS_SURFACE;
use super::*;
use crate::components::icons::ICON_INBOX;
use crate::components::selection::on_press;
use crate::components::ui_kit::{
    ButtonKind, button, count_chip, data_head, data_table, empty_state,
};

/// Between a header's name and value in its selectable line.
pub(super) const HDR_SEP: &str = ": ";

/// The headers the table shows. set-cookie headers are shown in the Cookies
/// tab; excluding them here avoids duplication.
pub(super) fn shown_headers(response: &ResponseData) -> Vec<&(String, String)> {
    response
        .headers
        .iter()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("set-cookie"))
        .collect()
}

impl ResponsePanel {
    /// One selectable line per header: its name, then its value.
    fn render_header_rows(
        &self,
        headers: &[&(String, String)],
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = theme::current(cx);
        let last = headers.len().saturating_sub(1);
        div()
            .w_full()
            .on_mouse_down(MouseButton::Left, on_press(HEADERS_SURFACE, cx))
            .children(headers.iter().enumerate().map(|(i, (key, value))| {
                let paint = self.text_selection.paint(HEADERS_SURFACE, i, &theme.colors);
                paint
                    .track(div())
                    .debug_selector(move || format!("hdr-row-{i}"))
                    .w_full()
                    .flex()
                    .cursor_text()
                    .when(i % 2 == 0, |el| el.bg(theme.colors.bg_chip.opacity(0.45)))
                    .when(i != last, |el| {
                        el.border_b_1()
                            .border_color(theme.colors.border.opacity(0.6))
                    })
                    .child(
                        div()
                            .w(px(self.resp_header_col1_w))
                            .min_w(px(60.0))
                            .px(px(12.0))
                            .py(px(8.0))
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.colors.accent)
                            .child(paint.text(key.clone(), 0)),
                    )
                    .child(div().w(px(4.0)))
                    .child(
                        div()
                            .flex_1()
                            .px(px(12.0))
                            .py(px(8.0))
                            .debug_selector(move || format!("hdr-value-{i}"))
                            .text_size(px(12.0))
                            .font_family(theme::MONO_FONT)
                            .text_color(theme.colors.text_primary)
                            .child(paint.text(value.clone(), key.len() + HDR_SEP.len())),
                    )
            }))
    }

    pub(super) fn render_headers_tab(
        &self,
        response: &ResponseData,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let theme = theme::current(cx);
        let headers = shown_headers(response);
        if headers.is_empty() {
            return empty_state(ICON_INBOX, "No headers in response", "", None, cx)
                .into_any_element();
        }
        let copied = matches!(
            self.copy_feedback,
            Some(CopyFeedback::Headers) | Some(CopyFeedback::HdrVal)
        );
        let headers_text: String = response
            .headers
            .iter()
            .map(|(k, v)| format!("{k}{HDR_SEP}{v}"))
            .collect::<Vec<_>>()
            .join("\n");
        let copy = copy_button("copy-headers-btn", copied, cx).on_click(cx.listener(
            move |this, _, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(headers_text.clone()));
                this.show_copy_feedback(CopyFeedback::Headers, cx);
            },
        ));
        let cell = || div().px(px(12.0)).py(px(6.0));

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(count_chip(
                                headers.len().to_string(),
                                Some(theme.colors.accent),
                                cx,
                            ))
                            .child(
                                div()
                                    .text_size(px(theme::text::META))
                                    .text_color(theme.colors.text_secondary)
                                    .child("response headers"),
                            ),
                    )
                    .child(copy),
            )
            .child(
                data_table(cx)
                    .id("hdr-table")
                    .w_full()
                    .overflow_hidden()
                    .child(
                        data_head(cx)
                            .w_full()
                            .child(
                                cell()
                                    .w(px(self.resp_header_col1_w))
                                    .min_w(px(60.0))
                                    .child("NAME"),
                            )
                            .child(self.render_col_drag_handle(0, cx))
                            .child(cell().flex_1().child("VALUE")),
                    )
                    .child(self.render_header_rows(&headers, cx)),
            )
            .into_any_element()
    }
}

/// The 24px outline Copy button of a response tab, "Copied!" in green for
/// a moment after a copy.
pub(super) fn copy_button(
    id: &'static str,
    copied: bool,
    cx: &Context<ResponsePanel>,
) -> gpui::Stateful<gpui::Div> {
    let c = theme::current(cx).colors.clone();
    let (tone, icon_path, label) = if copied {
        (Some(c.success), ICON_CHECK, "Copied!")
    } else {
        (None, ICON_COPY, "Copy")
    };
    button(id, label, ButtonKind::Outline(tone), cx)
        .h(px(24.0))
        .px(px(10.0))
        .gap(px(4.0))
        .text_size(px(theme::text::META))
        .child(icon(icon_path, ICON_MD, tone.unwrap_or(c.text_soft)))
        .child(label)
}
