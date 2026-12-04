use super::*;
use crate::components::icons::ICON_FILE;
use crate::components::read_only_code;
use crate::components::ui_kit::empty_state;

impl ResponsePanel {
    /// The Body tab in its view mode; the status row holds its tools.
    pub(super) fn render_body_tab(
        &self,
        response: &ResponseData,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        if response.body.trim().is_empty() {
            return empty_state(ICON_FILE, "Response body is empty", "", None, cx)
                .into_any_element();
        }
        let viewer = || {
            div()
                .flex_1()
                .w_full()
                .overflow_hidden()
                .child(read_only_code(&self.body_viewer, "Response body"))
                .into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(match self.body_view_mode {
                BodyViewMode::Pretty if self.json_value.is_some() => self.render_json_tree(cx),
                BodyViewMode::Pretty | BodyViewMode::Raw => viewer(),
                BodyViewMode::Preview => self.render_html_preview(&response.body, cx),
            })
            .into_any_element()
    }
}
