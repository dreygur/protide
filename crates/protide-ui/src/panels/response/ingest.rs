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

        self.json_invalid = false;
        let (body_text, language) = if let Some(ct) = &content_type {
            if ct.contains("application/json") || ct.contains("+json") {
                if let Ok(json) = serde_json::from_str::<serde_json::Value>(&response.body) {
                    let formatted = serde_json::to_string_pretty(&json)
                        .unwrap_or_else(|_| response.body.clone());
                    (formatted, "json".to_string())
                } else {
                    warn!(
                        "JSON parse failed for '{}' response ({} bytes)",
                        ct,
                        response.body.len()
                    );
                    self.json_invalid = true;
                    (response.body.clone(), "json".to_string())
                }
            } else if ct.contains("text/html") {
                (response.body.clone(), "html".to_string())
            } else if ct.contains("application/xml")
                || ct.contains("text/xml")
                || ct.contains("+xml")
            {
                (types::pretty_xml(&response.body), "xml".to_string())
            } else {
                self.detect_language_from_content(&response.body)
            }
        } else {
            self.detect_language_from_content(&response.body)
        };

        // HTML reads best rendered, so it opens on Preview.
        self.body_view_mode = if language == "html" {
            BodyViewMode::Preview
        } else {
            BodyViewMode::Pretty
        };

        self.raw_body = response.body.clone();
        self.formatted_body = body_text.clone();
        self.formatted_lang = language.clone();

        self.body_pending = Some((body_text, language));

        self.json_value = serde_json::from_str::<serde_json::Value>(&response.body).ok();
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
        self.raw_body.clear();
        self.formatted_body.clear();
        self.formatted_lang.clear();
        self.body_pending = Some((String::new(), String::new()));
        self.reset_derived_state();
        cx.notify();
    }

    fn detect_language_from_content(&self, body: &str) -> (String, String) {
        let trimmed = body.trim();
        if trimmed.starts_with('{') || trimmed.starts_with('[') {
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(body) {
                let formatted =
                    serde_json::to_string_pretty(&json).unwrap_or_else(|_| body.to_string());
                (formatted, "json".to_string())
            } else {
                (body.to_string(), String::new())
            }
        } else if trimmed.starts_with('<') {
            if trimmed.contains("<!DOCTYPE html") || trimmed.contains("<html") {
                (body.to_string(), "html".to_string())
            } else {
                (types::pretty_xml(body), "xml".to_string())
            }
        } else {
            (body.to_string(), String::new())
        }
    }
}
