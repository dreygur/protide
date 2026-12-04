//! A card's header: the fold chevron, then the entry's items and, when
//! folded, a preview of the body, all one selectable line.

use gpui::{
    ClickEvent, Context, Div, Hsla, IntoElement, MouseButton, ParentElement, Role, SharedString,
    Stateful, Styled, div, prelude::*, px,
};

use super::select::{Part, surface};
use super::{LogEntry, MessageLog};
use crate::components::icons::{ICON_CHEVRON_DOWN, ICON_CHEVRON_RIGHT, ICON_SM, icon};
use crate::components::selection::{LinePaint, copy_menu, on_press, plain_click};
use crate::theme::{Colors, Theme, space, text};

const PREVIEW_CHARS: usize = 120;
/// A header is one 20px line.
const HEAD_H: f32 = 20.0;
/// Between two header items in the header's line.
const ITEM_SEP: &str = " ";

/// Picks a header color from the theme, so an entry describes its header
/// without holding one.
pub(crate) type Tint = fn(&Colors) -> Hsla;

enum Look {
    /// The lead: an arrow icon, then the text.
    Lead {
        arrow: &'static str,
        arrow_tint: Tint,
        text_tint: Tint,
    },
    /// Small muted text, such as a time.
    Meta,
}

/// One text item of a card's header.
pub(crate) struct HeaderItem {
    text: String,
    look: Look,
}

/// Small muted header text, such as a time or a namespace.
pub(crate) fn meta_label(text: String) -> HeaderItem {
    HeaderItem {
        text,
        look: Look::Meta,
    }
}

/// The header's lead: an `arrow` icon and `text`, such as "Sent".
pub(crate) fn direction_label(
    arrow: &'static str,
    arrow_tint: Tint,
    text: String,
    text_tint: Tint,
) -> HeaderItem {
    HeaderItem {
        text,
        look: Look::Lead {
            arrow,
            arrow_tint,
            text_tint,
        },
    }
}

/// First line of `text`, cut to `PREVIEW_CHARS` characters.
fn preview(text: &str) -> String {
    let line = text.lines().next().unwrap_or("");
    let mut out: String = line.chars().take(PREVIEW_CHARS).collect();
    if out.len() < line.len() || text.lines().nth(1).is_some() {
        out.push('…');
    }
    out
}

/// `texts` as one line, with the byte each starts at.
fn join(texts: &[&str]) -> (String, Vec<usize>) {
    let mut line = String::new();
    let mut starts = Vec::with_capacity(texts.len());
    for text in texts {
        if !line.is_empty() {
            line.push_str(ITEM_SEP);
        }
        starts.push(line.len());
        line.push_str(text);
    }
    (line, starts)
}

/// Header text starting at byte `at`: a click on it places the caret or
/// selects, so it never reaches the header to fold the card.
fn text_cell(at: usize) -> Stateful<Div> {
    div()
        .id(("head-text", at))
        .cursor_text()
        .on_click(|_, _, cx| cx.stop_propagation())
}

/// One header item. An error card's lead is neutral, its body carrying the
/// red.
fn render_item(
    item: HeaderItem,
    at: usize,
    error: bool,
    paint: &LinePaint,
    colors: &Colors,
) -> Div {
    let label = paint.text(item.text, at);
    match item.look {
        Look::Lead {
            arrow,
            arrow_tint,
            text_tint,
        } => {
            let (arrow_color, text_color) = if error {
                (colors.text_soft, colors.text_soft)
            } else {
                (arrow_tint(colors), text_tint(colors))
            };
            div()
                .flex()
                .items_center()
                .gap(px(space::XS))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(text_color)
                .child(icon(arrow, ICON_SM, arrow_color))
                .child(text_cell(at).child(label))
        }
        Look::Meta => div()
            .text_size(px(text::META))
            .text_color(colors.text_secondary)
            .child(text_cell(at).child(label)),
    }
}

impl<T: LogEntry> MessageLog<T> {
    /// What header `seq` reads, and the byte each of its items and its
    /// preview start at.
    pub(super) fn head_line(&self, seq: usize, entry: &T) -> (String, Vec<usize>) {
        self.head_text(seq, entry, &entry.header())
    }

    /// `head_line` of header `items` already built.
    fn head_text(&self, seq: usize, entry: &T, items: &[HeaderItem]) -> (String, Vec<usize>) {
        let preview = self.folded.contains(&seq).then(|| preview(entry.body()));
        let texts: Vec<&str> = items
            .iter()
            .map(|item| item.text.as_str())
            .chain(preview.as_deref())
            .collect();
        join(&texts)
    }

    pub(super) fn render_header(
        &self,
        seq: usize,
        entry: &T,
        folded: bool,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let prefix = self.prefix;
        let head = surface(seq, Part::Head);
        let items = entry.header();
        let (line, starts) = self.head_text(seq, entry, &items);
        let preview_at = starts.get(items.len()).copied();
        let paint = self.selection.paint(head, 0, &theme.colors);
        let colors = &theme.colors;
        let error = self.errors.contains(&seq);

        let header = paint
            .track(div())
            .id(SharedString::from(format!("{prefix}-msg-head-{seq}")))
            .debug_selector(move || format!("{prefix}-msg-head-{seq}"))
            .role(Role::Button)
            .aria_label(line)
            .aria_expanded(!folded)
            .h(px(HEAD_H))
            .flex()
            .items_center()
            .gap(px(space::MD))
            .text_size(px(text::BODY))
            .whitespace_nowrap()
            .min_w(px(0.0))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, on_press(head, cx))
            // Reached only from the chevron or the space between items.
            .on_click(cx.listener(move |log, event: &ClickEvent, _, cx| {
                if plain_click(log, event) {
                    log.toggle_card(seq, cx);
                }
            }))
            .child(
                div()
                    .debug_selector(move || format!("{prefix}-msg-fold-{seq}"))
                    .flex()
                    .child(icon(
                        if folded {
                            ICON_CHEVRON_RIGHT
                        } else {
                            ICON_CHEVRON_DOWN
                        },
                        ICON_SM,
                        colors.text_secondary,
                    )),
            )
            .children(
                items
                    .into_iter()
                    .zip(starts)
                    .map(|(item, at)| render_item(item, at, error, &paint, colors)),
            )
            .when_some(preview_at, |el, at| {
                el.child(
                    text_cell(at)
                        .flex_1()
                        .min_w(px(0.0))
                        .overflow_hidden()
                        .font_family("JetBrains Mono")
                        .text_color(colors.text_secondary)
                        .child(paint.text(preview(entry.body()), at)),
                )
            });
        copy_menu(header, head, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::preview;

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
