use super::json_select::HEADERS_SURFACE;
use super::*;
use crate::components::selection::on_press;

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
                    .when(i % 2 == 0, |el| {
                        el.bg(theme.colors.bg_tertiary.opacity(0.3))
                    })
                    .when(i != last, |el| {
                        el.border_b_1()
                            .border_color(theme.colors.border.opacity(0.5))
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
                            .font_family(SharedString::from("JetBrains Mono"))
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
        let header_count = headers.len();

        if header_count == 0 {
            return div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(8.0))
                        .child(div().flex().items_center().child(icon(
                            ICON_COPY,
                            ICON_MD,
                            theme.colors.text_muted.opacity(0.5),
                        )))
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.colors.text_muted)
                                .child("No headers in response"),
                        ),
                )
                .into_any_element();
        }

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            // Header toolbar
            .child({
                let header_is_copied = matches!(
                    self.copy_feedback,
                    Some(CopyFeedback::Headers) | Some(CopyFeedback::HdrVal)
                );
                let headers_text: String = response
                    .headers
                    .iter()
                    .map(|(k, v)| format!("{}: {}", k, v))
                    .collect::<Vec<_>>()
                    .join("\n");
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .relative()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .bg(theme.colors.accent.opacity(0.12))
                                    .text_size(px(10.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.colors.accent)
                                    .child(format!("{}", header_count)),
                            )
                            .child(
                                div()
                                    .text_size(px(11.0))
                                    .text_color(theme.colors.text_muted)
                                    .child("response headers"),
                            ),
                    )
                    // Copy headers button - deferred so it paints above the headers table below
                    .child(
                        deferred(
                            div()
                                .id("copy-headers-btn")
                                .absolute()
                                .right_0()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .px(px(10.0))
                                .py(px(5.0))
                                .text_size(px(11.0))
                                .when(header_is_copied, |el| {
                                    el.text_color(theme.colors.status_success)
                                        .border_color(theme.colors.status_success)
                                })
                                .when(!header_is_copied, |el| {
                                    el.text_color(theme.colors.text_secondary)
                                        .border_color(theme.colors.border)
                                })
                                .cursor_pointer()
                                .border_1()
                                .bg(theme.colors.bg_primary)
                                .hover(|s| {
                                    s.bg(theme.colors.bg_tertiary)
                                        .border_color(theme.colors.text_muted)
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(
                                        headers_text.clone(),
                                    ));
                                    this.show_copy_feedback(CopyFeedback::Headers, cx);
                                }))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .when(header_is_copied, |el| {
                                            el.child(icon(
                                                ICON_CHECK,
                                                ICON_SM,
                                                theme.colors.status_success,
                                            ))
                                        })
                                        .when(!header_is_copied, |el| {
                                            el.child(icon(
                                                ICON_COPY,
                                                ICON_MD,
                                                theme.colors.text_secondary,
                                            ))
                                        }),
                                )
                                .child(if header_is_copied { "Copied!" } else { "Copy" }),
                        )
                        .with_priority(1),
                    )
            })
            // Headers table
            .child(
                div()
                    .id("hdr-table")
                    .w_full()
                    .border_1()
                    .border_color(theme.colors.border)
                    .overflow_hidden()
                    // Table header
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .bg(theme.colors.bg_secondary)
                            .border_b_1()
                            .border_color(theme.colors.border)
                            .child(
                                div()
                                    .w(px(self.resp_header_col1_w))
                                    .min_w(px(60.0))
                                    .px(px(12.0))
                                    .py(px(6.0))
                                    .text_size(px(10.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.colors.text_muted)
                                    .child("NAME"),
                            )
                            .child(self.render_col_drag_handle(0, cx))
                            .child(
                                div()
                                    .flex_1()
                                    .px(px(12.0))
                                    .py(px(6.0))
                                    .text_size(px(10.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.colors.text_muted)
                                    .child("VALUE"),
                            ),
                    )
                    .child(self.render_header_rows(&headers, cx)),
            )
            .into_any_element()
    }
}
