use super::json_select::Site;
use super::*;
use crate::components::icons::ICON_INBOX;
use crate::components::selection::selectable_text;
use crate::components::ui_kit::counted;
use crate::components::ui_kit::{count_chip, data_head, data_table, empty_state};

impl ResponsePanel {
    pub(super) fn render_cookies_tab(
        &self,
        response: &ResponseData,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let theme = theme::current(cx);

        // Parse cookies from Set-Cookie headers
        let cookies: Vec<ParsedCookie> = response
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
            .filter_map(|(_, v)| ParsedCookie::parse(v))
            .collect();

        let cookie_count = cookies.len();

        if cookie_count == 0 {
            return empty_state(ICON_INBOX, "No cookies in response", "", None, cx)
                .into_any_element();
        }
        let head = |label: &'static str| div().px(px(12.0)).py(px(10.0)).child(label);

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div().flex().pb(px(12.0)).child(
                    count_chip(
                        counted(cookie_count, "cookie"),
                        Some(theme.colors.accent),
                        cx,
                    )
                    .px(px(8.0))
                    .py(px(4.0))
                    .font_weight(gpui::FontWeight::MEDIUM),
                ),
            )
            .child(
                data_table(cx)
                    .flex_1()
                    .w_full()
                    .bg(theme.colors.bg_secondary)
                    .overflow_hidden()
                    .child(
                        data_head(cx)
                            .w_full()
                            .child(head("NAME").w(px(self.cookie_col1_w)).min_w(px(60.0)))
                            .child(self.render_col_drag_handle(1, cx))
                            .child(head("VALUE").flex_1())
                            .child(self.render_col_drag_handle(2, cx))
                            .child(head("PATH").w(px(self.cookie_col3_w)).min_w(px(60.0)))
                            .child(self.render_col_drag_handle(3, cx))
                            .child(head("FLAGS").w(px(self.cookie_col4_w)).min_w(px(60.0))),
                    )
                    // Cookie rows
                    .children(cookies.into_iter().enumerate().map(|(i, cookie)| {
                        let has_border = i > 0;
                        let mut flags = Vec::new();
                        if cookie.secure {
                            flags.push("Secure".to_string());
                        }
                        if cookie.http_only {
                            flags.push("HttpOnly".to_string());
                        }
                        if let Some(same_site) = &cookie.same_site {
                            flags.push(format!("SameSite={same_site}"));
                        }
                        if let Some(max_age) = &cookie.max_age {
                            flags.push(format!("Max-Age={max_age}"));
                        }
                        let flags_str = flags.join(", ");
                        let col1 = self.cookie_col1_w;
                        let col3 = self.cookie_col3_w;
                        let col4 = self.cookie_col4_w;
                        let text = |site: Site, value: String| {
                            selectable_text(&self.text_selection, site.key(i), value, cx)
                        };

                        div()
                            .w_full()
                            .flex()
                            .when(has_border, |el| {
                                el.border_t_1()
                                    .border_color(theme.colors.border.opacity(0.6))
                            })
                            .hover(|s| s.bg(theme.colors.row_hover))
                            .child(
                                div()
                                    .w(px(col1))
                                    .min_w(px(60.0))
                                    .px(px(12.0))
                                    .py(px(8.0))
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme.colors.accent)
                                    .overflow_hidden()
                                    .child(text(Site::CookieName, cookie.name)),
                            )
                            .child(div().w(px(4.0)))
                            .child(
                                div()
                                    .flex_1()
                                    .px(px(12.0))
                                    .py(px(8.0))
                                    .text_size(px(12.0))
                                    .font_family(theme::MONO_FONT)
                                    .text_color(theme.colors.text_primary)
                                    .overflow_hidden()
                                    .child(text(Site::CookieValue, cookie.value)),
                            )
                            .child(div().w(px(4.0)))
                            .child(
                                div()
                                    .w(px(col3))
                                    .min_w(px(60.0))
                                    .px(px(12.0))
                                    .py(px(8.0))
                                    .text_size(px(theme::text::META))
                                    .text_color(theme.colors.text_secondary)
                                    .overflow_hidden()
                                    .child(text(
                                        Site::CookiePath,
                                        cookie.path.unwrap_or_else(|| "/".to_string()),
                                    )),
                            )
                            .child(div().w(px(4.0)))
                            .child(
                                div()
                                    .w(px(col4))
                                    .min_w(px(60.0))
                                    .px(px(12.0))
                                    .py(px(8.0))
                                    .text_size(px(theme::text::META))
                                    .text_color(if flags_str.is_empty() {
                                        theme.colors.text_muted.opacity(0.5)
                                    } else {
                                        theme.colors.status_success
                                    })
                                    .child(text(
                                        Site::CookieFlags,
                                        if flags_str.is_empty() {
                                            "-".to_string()
                                        } else {
                                            flags_str
                                        },
                                    )),
                            )
                    })),
            )
            .into_any_element()
    }
}
