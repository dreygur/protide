use std::borrow::Cow;
use std::collections::HashSet;

use gpui::{SharedString, div, prelude::*, px};

use super::{COLLAPSE_CHARS, JsonRow, JsonRowActions, PrimVal, ROW_FONT, RowKind};
use crate::components::clip::clip_body;
use crate::components::selectable_text::{SelectionRange, render_selectable_json_value};

/// `txt` cut by `clip_body`, shared as is when nothing is cut. Layout takes
/// the whole text even on a fixed height line.
fn clipped(txt: &SharedString) -> SharedString {
    match clip_body(txt) {
        Cow::Borrowed(_) => txt.clone(),
        Cow::Owned(cut) => cut.into(),
    }
}

/// Text of a long JSON string row: cut short until the user expands it.
fn string_display(txt: &SharedString, expanded: bool) -> SharedString {
    if expanded {
        return clipped(txt);
    }
    // Safe byte boundary: stay within ASCII quotes wrapping
    let cut = txt
        .char_indices()
        .nth(COLLAPSE_CHARS + 1)
        .map(|(i, _)| i)
        .unwrap_or(txt.len());
    SharedString::new(format!("{}…\"", &txt[..cut]))
}

pub(super) fn render_json_row_content(
    line_num: usize,
    row: &JsonRow,
    colors: &crate::theme::Colors,
    actions: &JsonRowActions,
    wrap_mode: bool,
    expanded: &HashSet<String>,
    sel_range: Option<&SelectionRange>,
) -> gpui::AnyElement {
    let key_color = colors.info;
    let colon_color = colors.text_secondary.opacity(0.45);
    let key_span = move |k: &str| -> gpui::AnyElement {
        div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .whitespace_nowrap()
            .child(
                div()
                    .text_color(key_color)
                    .child(SharedString::from(format!("\"{}\"", k))),
            )
            .child(div().flex_shrink_0().text_color(colon_color).child(": "))
            .into_any_element()
    };

    let c_secondary = colors.text_secondary;
    let c_patch = colors.method_patch;
    let c_put = colors.method_put;
    let c_success = colors.status_success;
    let c_accent = colors.accent;

    match &row.kind {
        RowKind::Leaf { key, val, path } => {
            // Display text is pre-computed at flatten time - no allocs on the render path.
            let (txt, col, is_str): (SharedString, _, bool) = match val {
                PrimVal::Null => (SharedString::new_static("null"), c_secondary, false),
                PrimVal::Bool(b) => (
                    SharedString::new_static(if *b { "true" } else { "false" }),
                    c_patch,
                    false,
                ),
                PrimVal::Num(n) => (n.clone(), c_put, false),
                PrimVal::Str { display, .. } => (display.clone(), c_success, true),
                PrimVal::EmptyArr => (SharedString::new_static("[]"), c_secondary, false),
                PrimVal::EmptyObj => (SharedString::new_static("{}"), c_secondary, false),
            };

            // Long strings in wrap mode: show truncated text + expand/collapse toggle
            if wrap_mode && is_str && txt.len() > COLLAPSE_CHARS + 3 {
                let expanded = expanded.contains(path);
                let path = path.clone();
                let expand = actions.expand.clone();
                let display = string_display(&txt, expanded);
                let btn_label: &'static str = if expanded {
                    "▲ collapse"
                } else {
                    "▼ show more"
                };

                let value_block = div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(div().whitespace_normal().text_color(col).child(display))
                    .child(
                        div()
                            .id(SharedString::from(format!("str-toggle-{line_num}")))
                            .cursor_pointer()
                            .text_size(px(9.0))
                            .text_color(c_secondary.opacity(0.6))
                            .hover(|s| s.text_color(c_accent))
                            .on_click(move |_, _, cx| expand(path.clone(), cx))
                            .child(btn_label),
                    );

                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .items_start()
                    .when_some(key.as_deref(), |el, k| el.child(key_span(k)))
                    .child(value_block)
                    .into_any_element()
            } else if wrap_mode {
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .flex()
                    .items_start()
                    .whitespace_normal()
                    .when_some(key.as_deref(), |el, k| el.child(key_span(k)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(render_selectable_json_value(
                                gpui::ElementId::Integer(line_num as u64),
                                &txt,
                                sel_range,
                                line_num - 1,
                                col,
                                c_accent.opacity(0.3),
                                ROW_FONT,
                            )),
                    )
                    .into_any_element()
            } else {
                // Perf / uniform_list mode: single line, truncate with ellipsis
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .whitespace_nowrap()
                    .when_some(key.as_deref(), |el, k| el.child(key_span(k)))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .overflow_hidden()
                            .text_ellipsis()
                            .whitespace_nowrap()
                            .text_color(col)
                            .child(clipped(&txt)),
                    )
                    .into_any_element()
            }
        }

        RowKind::Open { key, arr, .. } => {
            let bracket = if *arr { "[" } else { "{" };
            div()
                .flex_1()
                .min_w(px(0.))
                .overflow_hidden()
                .flex()
                .items_center()
                .whitespace_nowrap()
                .when_some(key.as_deref(), |el, k| el.child(key_span(k)))
                .child(div().flex_shrink_0().text_color(c_secondary).child(bracket))
                .into_any_element()
        }
        RowKind::Close { arr, .. } => {
            let bracket = if *arr { "]" } else { "}" };
            div()
                .flex_1()
                .overflow_hidden()
                .flex()
                .items_center()
                .whitespace_nowrap()
                .child(div().flex_shrink_0().text_color(c_secondary).child(bracket))
                .into_any_element()
        }
        RowKind::Folded {
            key, arr, count, ..
        } => {
            let (open, close) = if *arr { ("[", "]") } else { ("{", "}") };
            let summary = SharedString::from(format!(
                " {} {} ",
                count,
                if *arr { "items" } else { "keys" }
            ));
            let dim = c_secondary.opacity(0.5);
            div()
                .flex_1()
                .overflow_hidden()
                .flex()
                .items_center()
                .whitespace_nowrap()
                .when_some(key.as_deref(), |el, k| el.child(key_span(k)))
                .child(div().flex_shrink_0().text_color(c_secondary).child(open))
                .child(div().flex_shrink_0().text_color(dim).child(summary))
                .child(div().flex_shrink_0().text_color(c_secondary).child(close))
                .into_any_element()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{clipped, string_display};

    #[test]
    fn an_expanded_huge_string_is_still_clipped() {
        let base64 = gpui::SharedString::from(format!("\"{}\"", "A".repeat(3_000_000)));
        let shown = string_display(&base64, true);
        assert!(shown.len() < 20_000);
        assert!(shown.ends_with("bytes hidden)"));
    }

    #[test]
    fn a_huge_string_on_a_fixed_height_line_is_clipped() {
        let base64 = gpui::SharedString::from(format!("\"{}\"", "A".repeat(3_000_000)));
        let shown = clipped(&base64);
        assert!(shown.len() < 20_000);
        assert!(shown.ends_with("bytes hidden)"));
    }
}
