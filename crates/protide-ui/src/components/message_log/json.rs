//! Message bodies shown as JSON trees, parsed once per message.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use gpui::{
    AppContext as _, Context, IntoElement, MouseButton, ParentElement, Styled, div, prelude::*, px,
};
use serde_json::Value;

use super::{LogEntry, MessageLog, Part, surface};
use crate::components::json_tree::{
    Gutter, JsonRow, JsonRowActions, ROW_FONT, RowLayout, copy_items, flatten_json, nested_paths,
    render_json_row, row_count, toggle_fold,
};
use crate::components::selection::{on_press, selected_on};
use crate::components::ui_kit::with_copy_menu;

/// Rows a body lays out before its blocks start folded, and rows per page.
const ROW_LIMIT: usize = 200;
/// The "Show more" row, indented past the fold column.
const SHOW_MORE_H: f32 = 22.0;
const SHOW_MORE_INDENT: f32 = 22.0;
/// Bodies longer than this parse off the UI thread.
const BACKGROUND_PARSE_BYTES: usize = 64 * 1024;
/// Message cards are already framed, so rows wrap without line numbers.
const LAYOUT: RowLayout = RowLayout {
    wrap: true,
    gutter: Gutter::Hidden,
};

/// What a JSON looking body became.
pub(crate) enum Body {
    /// A background parse is in flight; the card shows the text meanwhile.
    Parsing,
    Tree(JsonBody),
    /// It failed to parse, so it is shown as text and never tried again.
    Text,
}

/// Bodies by message seq (see `RingBuffer::iter_seq`).
pub(crate) type JsonCache = HashMap<usize, Body>;

pub(crate) struct JsonBody {
    /// The message as received, for the copy menu.
    body: String,
    pub(super) value: Value,
    folded: HashSet<String>,
    pub(crate) rows: Vec<JsonRow>,
    /// Leaf paths whose long string is shown in full.
    expanded: HashSet<String>,
    /// Rows laid out; the rest wait behind a "Show more" row.
    shown: usize,
}

/// Only a body opening a block is worth a parse.
fn looks_like_json(body: &str) -> bool {
    body.trim_start().starts_with(['{', '['])
}

/// Nothing folded for a small body. A big one folds every nested block, and
/// its root too when the root's own rows still pass the limit.
fn initial_folds(value: &Value) -> HashSet<String> {
    let mut folded = HashSet::new();
    if row_count(value) <= ROW_LIMIT {
        return folded;
    }

    nested_paths(value, "", &mut folded);
    let root_rows = match value {
        Value::Array(arr) => arr.len() + 2,
        Value::Object(obj) => obj.len() + 2,
        _ => 1,
    };
    if root_rows > ROW_LIMIT {
        folded.insert(String::new());
    }
    folded
}

impl JsonBody {
    fn parse(body: String) -> Body {
        let Ok(value) = serde_json::from_str(&body) else {
            return Body::Text;
        };
        let mut json = Self {
            body,
            folded: initial_folds(&value),
            value,
            rows: Vec::new(),
            expanded: HashSet::new(),
            shown: ROW_LIMIT,
        };
        json.reflatten();
        Body::Tree(json)
    }

    fn reflatten(&mut self) {
        self.rows.clear();
        flatten_json(&self.value, &self.folded, &mut self.rows);
    }

    /// Pages already opened stay open, so the toggled row never moves out
    /// of view. Says which rows changed, as `toggle_fold` does.
    fn toggle_fold(&mut self, path: String) -> Option<(usize, usize, usize)> {
        toggle_fold(&self.value, &mut self.folded, path, &mut self.rows)
    }

    fn toggle_expanded(&mut self, path: String) {
        if !self.expanded.remove(&path) {
            self.expanded.insert(path);
        }
    }

    fn show_more(&mut self) {
        self.shown += ROW_LIMIT;
    }
}

impl<T: LogEntry> MessageLog<T> {
    /// Parses message `seq`'s body the first time it is shown open. A big
    /// body parses in the background and is marked so no frame starts another.
    /// An error card stays text.
    pub(super) fn cache_body(&mut self, seq: usize, cx: &mut Context<Self>) {
        if self.json.contains_key(&seq) || self.errors.contains(&seq) {
            return;
        }
        let Some(body) = self.entries.get_seq(seq).map(LogEntry::body) else {
            return;
        };
        if !looks_like_json(body) {
            return;
        }
        let body = body.to_string();
        if body.len() <= BACKGROUND_PARSE_BYTES {
            self.json.insert(seq, JsonBody::parse(body));
            return;
        }

        self.json.insert(seq, Body::Parsing);
        let parse = cx.background_spawn(async move { JsonBody::parse(body) });
        cx.spawn(async move |this, cx| {
            let parsed = parse.await;
            this.update(cx, |log, cx| {
                // A clear or an eviction drops the slot; the result goes with it.
                if let Some(slot @ Body::Parsing) = log.json.get_mut(&seq) {
                    *slot = parsed;
                    // A selection on the text would name lines of the tree.
                    let body = surface(seq, Part::Body);
                    log.selection.retain_surfaces(|surface| surface != body);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    fn change_json(
        &mut self,
        seq: usize,
        change: impl FnOnce(&mut JsonBody),
        cx: &mut Context<Self>,
    ) {
        if let Some(Body::Tree(json)) = self.json.get_mut(&seq) {
            change(json);
            cx.notify();
        }
    }

    /// A fold moves the rows below it, so the selection follows them or,
    /// when its own rows went, goes.
    fn fold_json(&mut self, seq: usize, path: String, cx: &mut Context<Self>) {
        let Some(Body::Tree(json)) = self.json.get_mut(&seq) else {
            return;
        };
        if let Some((first, old, new)) = json.toggle_fold(path) {
            self.selection
                .lines_replaced(surface(seq, Part::Body), first, old, new);
        }
        cx.notify();
    }

    /// Row clicks that fold blocks and expand strings of message `seq` only.
    fn json_actions(seq: usize, cx: &Context<Self>) -> JsonRowActions {
        let fold_weak = cx.weak_entity();
        let expand_weak = cx.weak_entity();
        JsonRowActions {
            fold: Rc::new(move |path, cx| {
                fold_weak
                    .update(cx, |log, cx| log.fold_json(seq, path, cx))
                    .ok();
            }),
            expand: Rc::new(move |path, cx| {
                expand_weak
                    .update(cx, |log, cx| {
                        log.change_json(seq, |json| json.toggle_expanded(path), cx)
                    })
                    .ok();
            }),
        }
    }

    fn render_show_more(
        &self,
        seq: usize,
        count: usize,
        colors: &crate::theme::Colors,
        cx: &Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let prefix = self.prefix;
        let label = format!("Show {count} more");
        div()
            .id("show-more")
            .debug_selector(move || format!("{prefix}-json-{seq}-more"))
            .role(gpui::Role::Button)
            .aria_label(label.clone())
            .aria_expanded(false)
            .h(px(SHOW_MORE_H))
            .pl(px(SHOW_MORE_INDENT))
            .flex()
            .items_center()
            .cursor_pointer()
            .text_color(colors.accent)
            .hover(|s| s.bg(colors.hover_overlay))
            .on_click(
                cx.listener(move |log, _, _, cx| log.change_json(seq, JsonBody::show_more, cx)),
            )
            .child(label)
    }

    /// At most `json.shown` rows, then a row that opens the next page.
    pub(super) fn render_json(
        &self,
        seq: usize,
        json: &JsonBody,
        colors: &crate::theme::Colors,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let actions = Self::json_actions(seq, cx);
        let prefix = self.prefix;
        let body = surface(seq, Part::Body);
        let shown = json.shown.min(json.rows.len());
        let hidden = json.rows.len() - shown;
        div()
            .w_full()
            .flex()
            .flex_col()
            .font_family("JetBrains Mono")
            .text_size(px(ROW_FONT))
            .on_mouse_down(MouseButton::Left, on_press(body, cx))
            .children((0..shown).map(|i| {
                let paint = self.selection.paint(body, i, colors);
                let row_div = render_json_row(
                    &json.rows,
                    i,
                    colors,
                    &actions,
                    LAYOUT,
                    &json.expanded,
                    &paint,
                )
                .debug_selector(move || format!("{prefix}-json-{seq}-{}", i + 1));
                let weak = cx.weak_entity();
                with_copy_menu(row_div, move |cx| {
                    weak.read_with(cx, |log, _| match log.json.get(&seq)? {
                        Body::Tree(json) => {
                            let selected = selected_on(log, body);
                            (i < json.rows.len())
                                .then(|| copy_items(&json.rows, i, &json.body, selected))
                        }
                        _ => None,
                    })
                    .ok()
                    .flatten()
                    .unwrap_or_default()
                })
            }))
            .when(hidden > 0, |el| {
                el.child(self.render_show_more(seq, hidden.min(ROW_LIMIT), colors, cx))
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Body, JsonBody, initial_folds};

    fn tree(body: &str) -> JsonBody {
        match JsonBody::parse(body.to_string()) {
            Body::Tree(json) => json,
            _ => panic!("{body} should parse"),
        }
    }

    #[test]
    fn a_string_expansion_stays_on_its_leaf_after_a_fold_above_it() {
        let mut json = tree(r#"{"a": {"b": 1}, "c": "long"}"#);
        json.toggle_expanded("/c".to_string());
        json.toggle_fold("/a".to_string());
        assert!(json.expanded.contains("/c"));
    }

    #[test]
    fn a_root_too_wide_for_the_limit_folds_itself() {
        let wide = serde_json::Value::Array((0..300).map(serde_json::Value::from).collect());
        assert!(initial_folds(&wide).contains(""));
        assert!(initial_folds(&serde_json::json!({ "a": [1, 2] })).is_empty());
    }
}
