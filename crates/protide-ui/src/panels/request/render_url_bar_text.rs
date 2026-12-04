use gpui::Context;

use super::RequestPanel;
use super::url_metrics::URL_FONT_SIZE;
use crate::components::{SELECTION_ALPHA, TextView, text_view};
use crate::theme;
use protide_core::models::Environment;

impl RequestPanel {
    pub(super) fn render_url_text(&self, is_focused: bool, cx: &Context<Self>) -> gpui::AnyElement {
        let theme = theme::current(cx);
        let scroll = self.effective_url_scroll(is_focused);
        let tints: Vec<_> = Environment::variable_spans(&self.url)
            .into_iter()
            .map(|span| (span, theme.colors.variable))
            .collect();
        text_view(TextView {
            text: &self.url,
            selection: &self.url_selection,
            is_focused,
            font_size: URL_FONT_SIZE,
            text_color: theme.colors.text_primary,
            placeholder: Some("Enter request URL..."),
            placeholder_color: theme.colors.text_muted,
            max_chars: None,
            selection_bg: theme.colors.accent.opacity(SELECTION_ALPHA),
            scroll_x: scroll,
            tints: &tints,
        })
    }
}
