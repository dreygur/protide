use super::json_select::Site;
use super::*;
use crate::components::icons::spinner;
use crate::components::selection::selectable_text;
use crate::components::ui_kit::{empty_description, empty_head, empty_state};
use crate::main_window::shortcuts::SEND_KEYS;

const ERROR: usize = Site::Error.key(0);

impl ResponsePanel {
    /// A tab's body, scrolling with the panel's content handle.
    fn scrolled(&self, id: &'static str, content: gpui::AnyElement) -> gpui::AnyElement {
        div()
            .id(id)
            .size_full()
            .overflow_scroll()
            .track_scroll(&self.content_scroll_handle)
            .child(content)
            .vertical_scrollbar(&self.content_scroll_handle)
            .into_any_element()
    }

    /// A failure's empty state: the red tile, `title`, and `message`
    /// selectable as surface `surface`.
    pub(super) fn failure_state(
        &self,
        title: &'static str,
        surface: usize,
        message: String,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let c = theme::current(cx).colors.clone();
        empty_head(ICON_CIRCLE_X, title, Some(c.error), cx)
            .child(
                empty_description(cx)
                    .font_family(theme::MONO_FONT)
                    .text_color(c.text_primary)
                    .child(selectable_text(&self.text_selection, surface, message, cx)),
            )
            .into_any_element()
    }

    pub(super) fn render_content(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = theme::current(cx);

        if self.loading {
            return div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .child(spinner("response-loading", 32.0, theme.colors.accent))
                .child(
                    div()
                        .text_size(px(theme::text::EMPHASIS))
                        .text_color(theme.colors.text_secondary)
                        .child("Sending request..."),
                )
                .into_any_element();
        }

        if let Some(error) = &self.error {
            return self.failure_state("Request Failed", ERROR, error.clone(), cx);
        }

        // Tests tab can be shown even without a response (but will be empty)
        if self.active_tab == Tab::Tests {
            return self.scrolled("tests-scroll", self.render_tests_tab(cx));
        }

        let Some(response) = &self.response else {
            return empty_state(
                ICON_ARROW_DOWN,
                "Ready to receive",
                "Send a request to see the response here",
                Some(SEND_KEYS),
                cx,
            )
            .into_any_element();
        };
        match self.active_tab {
            // Body tab handles its own scroll internally (editor + JSON tree)
            Tab::Body => self.render_body_tab(response, cx),
            Tab::Headers => self.scrolled("headers-scroll", self.render_headers_tab(response, cx)),
            Tab::Cookies => self.scrolled("cookies-scroll", self.render_cookies_tab(response, cx)),
            Tab::Extract => self.scrolled("extract-scroll", self.render_extract_tab(response, cx)),
            // Answered above, before the response check.
            Tab::Tests => div().into_any_element(),
        }
    }
}
