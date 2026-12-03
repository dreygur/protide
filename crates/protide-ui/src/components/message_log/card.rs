//! One message card: a header that folds it, over a body shown as a JSON
//! tree when it parses and as text otherwise.

use gpui::{
    Context, IntoElement, MouseButton, ParentElement, SharedString, Styled, div, prelude::*, px,
};

use super::json::Body;
use super::select::{Part, surface};
use super::{LogEntry, MessageLog};
use crate::components::clip::clip_body;
use crate::components::selection::{copy_menu, line_rows, on_press};
use crate::theme::Theme;

const ROW_GAP: f32 = 4.0;
const TEXT_FONT: f32 = 11.0;

impl<T: LogEntry> MessageLog<T> {
    /// The body as it was received, cut by `clip_body`, one selectable
    /// line per line.
    fn render_text(
        &self,
        seq: usize,
        entry: &T,
        theme: &Theme,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let prefix = self.prefix;
        let body = surface(seq, Part::Body);
        let rows = line_rows(
            &self.selection,
            body,
            &clip_body(entry.body()),
            &theme.colors,
        )
        .into_iter()
        .enumerate()
        .map(|(i, row)| row.debug_selector(move || format!("{prefix}-text-{seq}-{i}")));
        let text = div()
            .id(SharedString::from(format!("{prefix}-msg-text-{seq}")))
            .w_full()
            .flex()
            .flex_col()
            .cursor_text()
            .font_family("JetBrains Mono")
            .text_size(px(TEXT_FONT))
            .text_color(theme.colors.text_primary)
            .on_mouse_down(MouseButton::Left, on_press(body, cx))
            .children(rows);
        copy_menu(text, body, cx).into_any_element()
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
        self.render_text(seq, entry, theme, cx)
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
