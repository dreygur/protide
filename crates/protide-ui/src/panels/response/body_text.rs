//! The body's text per view, and the code viewer that draws it. A large
//! body is held once: the received text, its parsed JSON and, for XML, its
//! pretty form. The JSON pretty form and the viewer's copy exist only while
//! needed, since a megabyte response grows tens of times in either.

use std::borrow::Cow;

use super::*;
use crate::components::clip::clip_lines;
use crate::components::json_tree::row_count;

/// Highlighter ids of the languages a body is shown in.
pub(super) const JSON_LANG: &str = "json";
pub(super) const HTML_LANG: &str = "html";
const XML_LANG: &str = "xml";

/// The language a body shows in: its content type's when that names one,
/// otherwise guessed from how the body starts. `parsed` says the body is
/// valid JSON.
pub(super) fn body_language(content_type: Option<&str>, body: &str, parsed: bool) -> &'static str {
    if let Some(ct) = content_type {
        if ct.contains("application/json") || ct.contains("+json") {
            return JSON_LANG;
        }
        if ct.contains("text/html") {
            return HTML_LANG;
        }
        if ct.contains("application/xml") || ct.contains("text/xml") || ct.contains("+xml") {
            return XML_LANG;
        }
    }
    let trimmed = body.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        return if parsed { JSON_LANG } else { "" };
    }
    if !trimmed.starts_with('<') {
        return "";
    }
    if trimmed.contains("<!DOCTYPE html") || trimmed.contains("<html") {
        HTML_LANG
    } else {
        XML_LANG
    }
}

/// `body` pretty printed ahead of time: only XML, whose formatting has no
/// parsed form to start from.
pub(super) fn stored_pretty(language: &str, body: &str) -> Option<String> {
    (language == XML_LANG).then(|| types::pretty_xml(body))
}

impl ResponsePanel {
    /// The body as received, empty with no response.
    pub(super) fn raw_body(&self) -> &str {
        self.response.as_ref().map_or("", |r| r.body.as_str())
    }

    /// The body as the Pretty view formats it.
    pub(super) fn formatted_body(&self) -> Cow<'_, str> {
        if let Some(pretty) = &self.pretty_xml {
            return Cow::Borrowed(pretty);
        }
        match &self.json_value {
            Some(json) if self.formatted_lang == JSON_LANG => serde_json::to_string_pretty(json)
                .map_or(Cow::Borrowed(self.raw_body()), Cow::Owned),
            _ => Cow::Borrowed(self.raw_body()),
        }
    }

    /// The text `mode` shows: Raw the bytes received, the others the
    /// formatted body.
    pub(super) fn view_text(&self, mode: BodyViewMode) -> Cow<'_, str> {
        if mode == BodyViewMode::Raw {
            Cow::Borrowed(self.raw_body())
        } else {
            self.formatted_body()
        }
    }

    /// The view the code viewer draws, `None` while the JSON tree, the
    /// preview or nothing is shown.
    fn viewer_view(&self) -> Option<BodyViewMode> {
        self.response.as_ref()?;
        match self.body_view_mode {
            BodyViewMode::Pretty if self.json_value.is_some() => None,
            BodyViewMode::Preview => None,
            mode => Some(mode),
        }
    }

    /// After a new body or view: loads the code viewer with what it draws,
    /// or empties it while hidden, and counts the lines the view shows.
    pub(super) fn sync_viewer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.viewer_stale {
            return;
        }
        self.viewer_stale = false;

        let mode = self.viewer_view();
        let (text, lang) = match mode {
            Some(mode) => {
                let lang = if mode == BodyViewMode::Raw {
                    ""
                } else {
                    self.formatted_lang.as_str()
                };
                (
                    clip_lines(&self.view_text(mode)).into_owned(),
                    lang.to_string(),
                )
            }
            None => (String::new(), String::new()),
        };
        // Count like the editor gutter does: a trailing newline opens one more line.
        self.body_lines = match (&self.json_value, self.body_view_mode) {
            _ if mode.is_some() => text.split('\n').count(),
            (Some(json), BodyViewMode::Pretty) => row_count(json),
            _ => self.view_text(self.body_view_mode).split('\n').count(),
        };
        self.body_viewer.update(cx, |s, cx| {
            s.set_value(text, window, cx);
            s.set_highlighter(&lang, cx);
        });
    }
}
