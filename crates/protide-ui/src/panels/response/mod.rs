//! Response viewer panel

use std::time::Duration;

use gpui::{
    Bounds, ClipboardItem, Context, Entity, IntoElement, MouseButton, MouseDownEvent, Pixels,
    Point, Render, ScrollHandle, SharedString, Styled, UniformListScrollHandle, WeakEntity, Window,
    canvas, deferred, div, prelude::*, px, uniform_list,
};
use gpui_component::scroll::ScrollableElement;

// Responses with more rows than this fall back to uniform_list (no wrapping).
pub(super) const WRAP_MODE_MAX_ROWS: usize = 2000;

use crate::components::icons::{
    ICON_ARROW_DOWN, ICON_CHECK, ICON_CIRCLE_CHECK, ICON_CLOSE, ICON_COPY, ICON_GLOBE, ICON_MD,
    ICON_SM, icon,
};
use crate::components::json_tree::ROW_FONT;
use crate::components::selection::TextSelection;
use crate::theme;
use gpui_component::input::{Input, InputState};
use log::{debug, warn};
use protide_core::chaining;
use protide_core::scripting::results::TestResult;

mod ingest;
pub mod json;
mod json_select;
pub mod render;
pub mod render_body;
pub mod render_content;
pub mod render_cookies;
pub mod render_extract;
pub mod render_headers;
pub mod render_html_preview;
pub mod render_json;
pub mod render_json_row;
pub mod render_tabs;
pub mod render_tests;
pub mod render_util;
pub mod types;

pub use crate::components::json_tree::JsonRow;
pub use json::JsonCtxMenu;
pub use types::format_size;
pub use types::*;

/// Response viewer panel
pub struct ResponsePanel {
    /// Active tab index for body/headers/cookies/tests/extract
    pub(super) active_tab: usize,
    /// Response data (None if no request sent yet)
    pub(super) response: Option<ResponseData>,
    /// Loading state
    pub(super) loading: bool,
    /// Error message
    pub(super) error: Option<String>,
    /// Copy feedback state (shows "Copied!" briefly)
    pub(super) copy_feedback: Option<CopyFeedback>,
    /// Editor for viewing response body
    pub(super) body_viewer: Entity<InputState>,
    /// Pending (body_text, language) to apply to body_viewer on next render (needs &mut Window)
    pub(super) body_pending: Option<(String, String)>,
    /// Which sub-view is active in the Body tab: Pretty / Raw / Preview
    pub(super) body_view_mode: BodyViewMode,
    /// Unmodified response body, used by the Raw view and Preview renderer
    pub(super) raw_body: String,
    /// Pretty-printed body text (same language as body_viewer was last set to)
    pub(super) formatted_body: String,
    /// Language id of the formatted body ("json", "xml", "html", "")
    pub(super) formatted_lang: String,
    /// Parsed JSON value for tree rendering (Some when body is valid JSON)
    pub(super) json_value: Option<serde_json::Value>,
    /// The response claims JSON but its body does not parse
    pub(super) json_invalid: bool,
    /// Set of collapsed JSON paths (using "/" as separator, root = "")
    pub(super) json_tree_collapsed: std::collections::HashSet<String>,
    /// Flat pre-computed row list for the JSON tree (rebuilt on every collapse change)
    pub(super) json_rows: Vec<JsonRow>,
    /// Scroll position for the JSON tree uniform_list (perf mode, >2000 rows)
    pub(super) json_scroll_handle: UniformListScrollHandle,
    /// Scroll position for the JSON tree div (wrap mode, ≤2000 rows)
    pub(super) json_scroll_handle_div: ScrollHandle,
    /// Scroll handle for the response-content area (drives the custom scrollbar)
    pub(super) content_scroll_handle: ScrollHandle,
    /// Leaf paths of long strings the user has expanded via "show more"
    pub(super) expanded_strings: std::collections::HashSet<String>,
    /// Test results from script execution
    pub(super) test_results: Vec<TestResult>,
    /// JSONPath expression input for extraction
    pub(super) jsonpath_input: Entity<InputState>,
    /// Result of JSONPath extraction
    pub(super) extraction_result: Option<Result<String, String>>,
    /// Read-only editor for displaying extracted value with syntax highlighting
    pub(super) extraction_editor: Entity<InputState>,
    /// Column widths for resizable tables
    pub(super) resp_header_col1_w: f32, // response headers: NAME column
    pub(super) cookie_col1_w: f32, // cookies: NAME column
    pub(super) cookie_col3_w: f32, // cookies: PATH column
    pub(super) cookie_col4_w: f32, // cookies: FLAGS column
    /// Active column drag: (drag_id, start_x, start_width)
    /// drag_id: 0=resp_header_col1, 1=cookie_col1, 2=cookie_col3, 3=cookie_col4
    pub(super) resp_col_drag: Option<(u8, f32, f32)>,
    /// Right-click context menu position (window coords) for body-level copy menu
    pub(super) context_menu_pos: Option<gpui::Point<gpui::Pixels>>,
    /// Window-space origin of this panel, captured each frame for JSON context-menu positioning
    pub(super) bounds_origin: Point<Pixels>,
    /// Active JSON tree right-click context menu
    pub(super) json_context_menu: Option<JsonCtxMenu>,
    /// Over the JSON tree and the headers table
    pub(super) text_selection: TextSelection,
}

impl ResponsePanel {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let body_viewer = cx.new(|cx| InputState::new(window, cx).code_editor(""));
        let jsonpath_input = cx.new(|cx| InputState::new(window, cx));
        let extraction_editor = cx.new(|cx| InputState::new(window, cx).multi_line(true));
        Self {
            active_tab: 0,
            response: None,
            loading: false,
            error: None,
            copy_feedback: None,
            body_viewer,
            body_pending: None,
            body_view_mode: BodyViewMode::Pretty,
            raw_body: String::new(),
            formatted_body: String::new(),
            formatted_lang: String::new(),
            json_value: None,
            json_invalid: false,
            json_tree_collapsed: std::collections::HashSet::new(),
            json_rows: Vec::new(),
            json_scroll_handle: UniformListScrollHandle::new(),
            json_scroll_handle_div: ScrollHandle::new(),
            content_scroll_handle: ScrollHandle::new(),
            expanded_strings: std::collections::HashSet::new(),
            test_results: Vec::new(),
            jsonpath_input,
            extraction_result: None,
            extraction_editor,
            resp_header_col1_w: 180.0,
            cookie_col1_w: 150.0,
            cookie_col3_w: 100.0,
            cookie_col4_w: 80.0,
            resp_col_drag: None,
            context_menu_pos: None,
            bounds_origin: Point::default(),
            json_context_menu: None,
            text_selection: TextSelection::new(Some(json_select::JSON_SURFACE), cx),
        }
    }

    /// Set test results from script execution
    pub fn set_test_results(&mut self, results: Vec<TestResult>, cx: &mut Context<Self>) {
        self.test_results = results;
        cx.notify();
    }

    pub(super) fn show_copy_feedback(&mut self, feedback: CopyFeedback, cx: &mut Context<Self>) {
        self.copy_feedback = Some(feedback);
        cx.notify();

        // Clear feedback after 1.5 seconds
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(1500))
                .await;
            this.update(cx, |this, cx| {
                this.copy_feedback = None;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn set_loading(&mut self, cx: &mut Context<Self>) {
        self.loading = true;
        self.error = None;
        cx.notify();
    }

    /// Returns (status, status_text, time_ms, size_bytes) for the status bar, if any response received.
    pub fn last_response_summary(&self) -> Option<(u16, &str, u64, usize)> {
        self.response.as_ref().map(|r| {
            (
                r.status,
                r.status_text.as_str(),
                r.time.as_millis() as u64,
                r.size,
            )
        })
    }

    pub fn is_loading(&self) -> bool {
        self.loading
    }

    /// Returns the current error message, if the last request failed.
    pub fn last_error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub fn set_error(&mut self, error: String, cx: &mut Context<Self>) {
        self.loading = false;
        self.error = Some(error);
        cx.notify();
    }
}

#[cfg(test)]
mod tests_gpui;

#[cfg(test)]
mod tests;
