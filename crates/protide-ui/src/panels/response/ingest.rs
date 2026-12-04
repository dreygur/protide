use super::body_text::{HTML_LANG, JSON_LANG, body_language, stored_pretty};
use super::*;

impl ResponsePanel {
    pub fn set_response(&mut self, response: ResponseData, cx: &mut Context<Self>) {
        debug!(
            "Response: {} {} ({} bytes, {:?})",
            response.status,
            response.status_text,
            response.body.len(),
            response.time
        );
        let content_type = response
            .headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
            .map(|(_, v)| v.to_lowercase());

        // Parsed once: the tree, the Pretty text and Extract all read it.
        self.json_value = serde_json::from_str::<serde_json::Value>(&response.body).ok();
        let parsed = self.json_value.is_some();
        let language = body_language(content_type.as_deref(), &response.body, parsed);
        self.json_invalid = language == JSON_LANG && !parsed;
        if self.json_invalid {
            warn!(
                "JSON parse failed for '{}' response ({} bytes)",
                content_type.as_deref().unwrap_or_default(),
                response.body.len()
            );
        }

        // HTML reads best rendered, so it opens on Preview.
        self.body_view_mode = if language == HTML_LANG {
            BodyViewMode::Preview
        } else {
            BodyViewMode::Pretty
        };
        self.pretty_xml = stored_pretty(language, &response.body);
        self.formatted_lang = language.to_string();
        self.viewer_stale = true;
        self.reset_derived_state();

        self.response = Some(response);
        self.loading = false;
        self.error = None;
        cx.notify();
    }

    /// Forget what was derived from the last response: folds, selections
    /// (offsets into its text) and the Extract tab's result.
    fn reset_derived_state(&mut self) {
        self.json_tree_collapsed.clear();
        self.expanded_strings.clear();
        self.text_selection.clear();
        self.extraction_result = None;
        self.extraction_text = SharedString::default();
        self.rebuild_json_rows();
    }

    /// Drop the response and everything derived from it, so nothing stale
    /// stays copyable once the panel shows empty.
    pub(super) fn clear_response(&mut self, cx: &mut Context<Self>) {
        self.response = None;
        self.json_value = None;
        self.pretty_xml = None;
        self.formatted_lang.clear();
        self.viewer_stale = true;
        self.reset_derived_state();
        cx.notify();
    }
}
