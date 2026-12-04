use std::borrow::Cow;
use std::collections::HashSet;

use gpui::{SharedString, div, prelude::*, px};

use super::lines::{KEY_SEP, brackets, folded_summary, key_len, quoted_key, row_key};
use super::{COLLAPSE_CHARS, JsonRow, JsonRowActions, PrimVal, RowKind, row_path};
use crate::components::clip::clip_body;
use crate::components::selection::LinePaint;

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
    rows: &[JsonRow],
    i: usize,
    colors: &crate::theme::Colors,
    actions: &JsonRowActions,
    wrap_mode: bool,
    expanded: &HashSet<String>,
    paint: &LinePaint,
) -> gpui::AnyElement {
    let row = &rows[i];
    let key_color = colors.info;
    let colon_color = colors.text_secondary;
    let c_accent = colors.accent;
    let key_span = move |k: &str| -> gpui::AnyElement {
        let quoted = quoted_key(k);
        let sep_at = quoted.len();
        div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .whitespace_nowrap()
            .child(div().text_color(key_color).child(paint.text(quoted, 0)))
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(colon_color)
                    .child(paint.text(KEY_SEP, sep_at)),
            )
            .into_any_element()
    };
    // Where the value or opening bracket starts in the line.
    let body_at = key_len(row_key(row));
    let body = move |text: SharedString| paint.text(text, body_at);

    let c_secondary = colors.text_secondary;
    let c_patch = colors.method_patch;
    let c_put = colors.method_put;
    let c_success = colors.success;

    match &row.kind {
        RowKind::Leaf { key, val } => {
            // Display text is computed at flatten time, so the render path allocates nothing.
            let (txt, col, is_str): (SharedString, _, bool) = match val {
                PrimVal::Null => (SharedString::new_static("null"), c_secondary, false),
                PrimVal::Bool(b) => (
                    SharedString::new_static(if *b { "true" } else { "false" }),
                    c_patch,
                    false,
                ),
                PrimVal::Num(n) => (n.clone(), c_put, false),
                PrimVal::Str { display, .. } => (display.clone().into(), c_success, true),
                PrimVal::EmptyArr => (SharedString::new_static("[]"), c_secondary, false),
                PrimVal::EmptyObj => (SharedString::new_static("{}"), c_secondary, false),
            };

            // Long strings in wrap mode: show truncated text + expand/collapse toggle
            if wrap_mode && is_str && txt.len() > COLLAPSE_CHARS + 3 {
                let path = row_path(rows, i);
                let expanded = expanded.contains(&path);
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
                    .child(
                        div()
                            .whitespace_normal()
                            .text_color(col)
                            .child(body(display)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("str-toggle-{}", i + 1)))
                            .role(gpui::Role::Button)
                            .aria_label(if expanded { "Collapse" } else { "Show more" })
                            .aria_expanded(expanded)
                            .cursor_pointer()
                            .text_size(px(crate::theme::text::META))
                            .text_color(c_secondary)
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
                            .cursor_text()
                            .text_color(col)
                            .child(body(txt)),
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
                            .child(body(clipped(&txt))),
                    )
                    .into_any_element()
            }
        }

        RowKind::Open { key, arr, .. } => {
            let bracket = SharedString::new_static(brackets(*arr).0);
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
                        .flex_shrink_0()
                        .text_color(c_secondary)
                        .child(body(bracket)),
                )
                .into_any_element()
        }
        RowKind::Close { arr, .. } => {
            let bracket = SharedString::new_static(brackets(*arr).1);
            div()
                .flex_1()
                .overflow_hidden()
                .flex()
                .items_center()
                .whitespace_nowrap()
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(c_secondary)
                        .child(body(bracket)),
                )
                .into_any_element()
        }
        RowKind::Folded {
            key, arr, count, ..
        } => {
            let (open, close) = brackets(*arr);
            let summary = folded_summary(*arr, *count);
            let summary_at = body_at + open.len();
            let close_at = summary_at + summary.len();
            let chip_bg = colors.bg_chip;
            div()
                .flex_1()
                .overflow_hidden()
                .flex()
                .items_center()
                .whitespace_nowrap()
                .when_some(key.as_deref(), |el, k| el.child(key_span(k)))
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(c_secondary)
                        .child(body(open.into())),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .bg(chip_bg)
                        .text_color(c_secondary)
                        .child(paint.text(summary, summary_at)),
                )
                .child(
                    div()
                        .flex_shrink_0()
                        .text_color(c_secondary)
                        .child(paint.text(close, close_at)),
                )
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
