//! One message card: a header that folds it, over a body shown as a JSON
//! tree when it parses and as text otherwise.

use gpui::{
    Context, Hsla, IntoElement, ParentElement, SharedString, StyleRefinement, Styled, div,
    prelude::*, px,
};
use gpui_component::text::{TextView, TextViewStyle};

use super::json::Body;
use super::{LogEntry, MessageLog};
use crate::components::clip::clip_body;
use crate::components::icons::{ICON_CHEVRON_DOWN, ICON_CHEVRON_RIGHT, ICON_SM, icon};
use crate::theme::Theme;

const PREVIEW_CHARS: usize = 120;
const ROW_GAP: f32 = 4.0;

/// First line of `text`, cut to `PREVIEW_CHARS` characters.
fn preview(text: &str) -> String {
    let line = text.lines().next().unwrap_or("");
    let mut out: String = line.chars().take(PREVIEW_CHARS).collect();
    if out.len() < line.len() || text.lines().nth(1).is_some() {
        out.push('…');
    }
    out
}

/// Wraps `text` in a Markdown code fence longer than any backtick run inside
/// it, so the message is shown verbatim whatever it contains.
fn fenced_code(text: &str) -> String {
    let longest_run = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest_run.max(2) + 1);
    format!("{fence}\n{text}\n{fence}")
}

/// Small muted header text, such as a time or a namespace.
pub(crate) fn meta_label(text: String, theme: &Theme) -> gpui::AnyElement {
    div()
        .text_size(px(9.0))
        .text_color(theme.colors.text_muted)
        .child(text)
        .into_any_element()
}

/// The header's lead: an `arrow` icon and `text`, such as "Sent".
pub(crate) fn direction_label(
    arrow: &'static str,
    arrow_color: Hsla,
    text: String,
    text_color: Hsla,
) -> gpui::AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .text_size(px(10.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(text_color)
        .child(icon(arrow, ICON_SM, arrow_color))
        .child(text)
        .into_any_element()
}

fn body_style() -> TextViewStyle {
    TextViewStyle::default().code_block(
        StyleRefinement::default()
            .p(px(0.0))
            .bg(gpui::transparent_black())
            .text_size(px(11.0)),
    )
}

impl<T: LogEntry> MessageLog<T> {
    fn render_header(
        &self,
        seq: usize,
        entry: &T,
        folded: bool,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let prefix = self.prefix;
        div()
            .id(SharedString::from(format!("{prefix}-msg-head-{seq}")))
            .debug_selector(move || format!("{prefix}-msg-head-{seq}"))
            .flex()
            .items_center()
            .gap(px(6.0))
            .cursor_pointer()
            .on_click(cx.listener(move |log, _, _, cx| log.toggle_card(seq, cx)))
            .child(icon(
                if folded {
                    ICON_CHEVRON_RIGHT
                } else {
                    ICON_CHEVRON_DOWN
                },
                ICON_SM,
                theme.colors.text_muted,
            ))
            .children(entry.header(theme))
            .when(folded, |el| {
                el.child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(10.0))
                        .font_family("JetBrains Mono")
                        .text_color(theme.colors.text_muted)
                        .child(preview(entry.body())),
                )
            })
    }

    /// The tree once parsed; until then, or when it is not JSON, the text.
    fn render_body(
        &self,
        seq: usize,
        entry: &T,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        if let Some(Body::Tree(json)) = self.json.get(&seq) {
            return self.render_json(seq, json, &theme.colors, cx);
        }
        div()
            .text_color(theme.colors.text_primary)
            .child(
                TextView::markdown(
                    SharedString::from(format!("{}-msg-text-{seq}", self.prefix)),
                    fenced_code(&clip_body(entry.body())),
                )
                .style(body_style())
                .selectable(true),
            )
            .into_any_element()
    }

    /// List row `ix`, carrying the gap above it since a list has no `gap`.
    pub(super) fn render_row(&mut self, ix: usize, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(&seq) = self.shown.get(ix) else {
            return div().into_any_element();
        };
        let folded = self.folded.contains(&seq);
        if !folded {
            self.cache_body(seq, cx);
        }
        let Some(entry) = self.entries.get_seq(seq) else {
            return div().into_any_element();
        };
        let theme = crate::theme::current(cx);

        let card = div()
            .id(SharedString::from(format!("{}-msg-{seq}", self.prefix)))
            .w_full()
            .p(px(8.0))
            .bg(entry.card_bg(&theme))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(self.render_header(seq, entry, folded, &theme, cx))
            .when(!folded, |el| {
                el.child(self.render_body(seq, entry, &theme, cx))
            });
        div()
            .when(ix > 0, |el| el.pt(px(ROW_GAP)))
            .child(card)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{fenced_code, preview};

    #[test]
    fn the_fence_outgrows_any_backtick_run_in_the_message() {
        assert_eq!(fenced_code("hi"), "```\nhi\n```");
        assert_eq!(fenced_code("a ``` b"), "````\na ``` b\n````");
        assert_eq!(fenced_code("`````"), "``````\n`````\n``````");
    }

    #[test]
    fn a_preview_is_one_line_and_marks_what_it_hides() {
        assert_eq!(preview("pong"), "pong");
        assert_eq!(preview(""), "");
        assert_eq!(preview("{\n  \"a\": 1\n}"), "{…");
        let long = "é".repeat(200);
        let p = preview(&long);
        assert_eq!(p.chars().count(), 121);
        assert!(p.ends_with('…'));
    }
}
