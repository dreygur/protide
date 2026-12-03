//! The panel as a selection host: the JSON tree, the headers table and
//! every text it shows are its surfaces, and a finished drag copies what
//! it selected. Only the surfaces of the tab in view copy.

use std::borrow::Cow;

use super::render_headers::{HDR_SEP, shown_headers};
use super::*;
use crate::components::json_tree::JsonLines;
use crate::components::selection::{Scroller, SelectableLines, SelectionHost, site_of, surface_of};

const BODY_TAB: usize = 0;
const HEADERS_TAB: usize = 1;
const COOKIES_TAB: usize = 2;
const TESTS_TAB: usize = 3;
const EXTRACT_TAB: usize = 4;

/// What each surface of the panel shows.
#[derive(Clone, Copy)]
#[repr(u8)]
pub(super) enum Site {
    Json,
    Headers,
    Error,
    InvalidJson,
    Preview,
    CookieName,
    CookieValue,
    CookiePath,
    CookieFlags,
    TestName,
    TestExpected,
    TestActual,
    ExtractError,
    ExtractValue,
    /// The status row's short form of a request error.
    ErrorSummary,
}

impl Site {
    /// Every site, in key order.
    const ALL: [Site; 15] = [
        Site::Json,
        Site::Headers,
        Site::Error,
        Site::InvalidJson,
        Site::Preview,
        Site::CookieName,
        Site::CookieValue,
        Site::CookiePath,
        Site::CookieFlags,
        Site::TestName,
        Site::TestExpected,
        Site::TestActual,
        Site::ExtractError,
        Site::ExtractValue,
        Site::ErrorSummary,
    ];

    /// The surface key of row `row` of this site.
    pub(super) const fn key(self, row: usize) -> usize {
        surface_of(self as u8, row)
    }

    /// The tab this site shows on; an error shows over every tab.
    fn tab(self) -> Option<usize> {
        match self {
            Site::Error | Site::ErrorSummary => None,
            Site::Json | Site::InvalidJson | Site::Preview => Some(BODY_TAB),
            Site::Headers => Some(HEADERS_TAB),
            Site::CookieName | Site::CookieValue | Site::CookiePath | Site::CookieFlags => {
                Some(COOKIES_TAB)
            }
            Site::TestName | Site::TestExpected | Site::TestActual => Some(TESTS_TAB),
            Site::ExtractError | Site::ExtractValue => Some(EXTRACT_TAB),
        }
    }
}

/// The JSON tree of the Body tab.
pub(super) const JSON_SURFACE: usize = Site::Json.key(0);
/// The headers table, one line per header shown.
pub(super) const HEADERS_SURFACE: usize = Site::Headers.key(0);

/// The headers the table shows, each line `name: value`.
struct HeaderLines<'a>(Vec<&'a (String, String)>);

impl SelectableLines for HeaderLines<'_> {
    fn line_count(&self) -> usize {
        self.0.len()
    }

    fn line_text(&self, line: usize) -> Cow<'_, str> {
        self.0.get(line).map_or(Cow::Borrowed(""), |(name, value)| {
            Cow::Owned(format!("{name}{HDR_SEP}{value}"))
        })
    }
}

impl ResponsePanel {
    /// Whether `surface` is in view on tab `tab`.
    fn shows_on(&self, surface: usize, tab: usize) -> bool {
        let Some(&site) = Site::ALL.get(usize::from(site_of(surface))) else {
            return false;
        };
        let in_mode = match site {
            Site::Json | Site::InvalidJson => self.body_view_mode == BodyViewMode::Pretty,
            Site::Preview => self.body_view_mode == BodyViewMode::Preview,
            _ => true,
        };
        in_mode && site.tab().is_none_or(|t| t == tab)
    }

    /// Switching tabs drops a selection the new tab hides.
    pub(super) fn set_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        self.active_tab = index;
        let hidden = self
            .text_selection
            .surface()
            .is_some_and(|surface| !self.shows_on(surface, index));
        if hidden {
            self.text_selection.clear();
        }
        cx.notify();
    }
}

impl SelectionHost for ResponsePanel {
    fn text_selection(&self) -> &TextSelection {
        &self.text_selection
    }

    fn text_selection_mut(&mut self) -> &mut TextSelection {
        &mut self.text_selection
    }

    fn lines(&self, surface: usize) -> Option<Box<dyn SelectableLines + '_>> {
        if !self.shows_on(surface, self.active_tab) {
            return None;
        }
        if surface == HEADERS_SURFACE {
            let response = self.response.as_ref()?;
            return Some(Box::new(HeaderLines(shown_headers(response))));
        }
        if surface != JSON_SURFACE {
            return self.text_selection.painted_lines(surface);
        }
        let value = self.json_value.as_ref()?;
        Some(Box::new(JsonLines {
            rows: &self.json_rows,
            value,
        }))
    }

    /// The JSON tree scrolls itself: wrap mode a div, perf mode a uniform
    /// list through its base handle. Other tabs scroll the content area.
    fn scroller(&self, surface: usize) -> Scroller {
        if surface != JSON_SURFACE {
            return Scroller::Div(self.content_scroll_handle.clone());
        }
        if self.json_rows.len() > WRAP_MODE_MAX_ROWS {
            return Scroller::Div(self.json_scroll_handle.0.borrow().base_handle.clone());
        }
        Scroller::Div(self.json_scroll_handle_div.clone())
    }

    fn on_selected(&mut self, text: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        let feedback = match self.text_selection.surface() {
            Some(HEADERS_SURFACE) => CopyFeedback::HdrVal,
            _ => CopyFeedback::Body,
        };
        self.show_copy_feedback(feedback, cx);
    }
}
