//! One message card: a header that folds it, over a body shown as a JSON
//! tree when it parses and as text otherwise.

use gpui::{
    Context, Hsla, IntoElement, MouseButton, ParentElement, SharedString, Styled, div, prelude::*,
    px,
};

use super::json::Body;
use super::select::{Part, surface};
use super::{LogEntry, MessageLog, Tint};
use crate::components::clip::clip_body;
use crate::components::selection::{copy_menu, line_rows, on_press};
use crate::theme::{Colors, Theme, space, text};

const ROW_GAP: f32 = 4.0;
/// An error body starts under the header's lead, past the fold chevron.
const ERROR_INDENT: f32 = 22.0;

/// A card's colour, the same in every log: a sent or ack card is its
/// `tint` at 8%, a received one sits on `bg_secondary` (the board's
/// #111113 is two points from it, and its light twin is exact).
fn card_bg(tint: Option<Tint>, colors: &Colors) -> Hsla {
    tint.map_or(colors.bg_secondary, |tint| tint(colors).opacity(0.08))
}

impl<T: LogEntry> MessageLog<T> {
    /// The body as it was received, cut by `clip_body`, one selectable
    /// line per line; red and indented under the lead for an error card.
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
        let error = self.errors.contains(&seq);
        let text = div()
            .id(SharedString::from(format!("{prefix}-msg-text-{seq}")))
            .w_full()
            .flex()
            .flex_col()
            .cursor_text()
            .font_family("JetBrains Mono")
            .text_size(px(text::BODY))
            .text_color(if error {
                theme.colors.error
            } else {
                theme.colors.text_primary
            })
            .when(error, |el| el.pl(px(ERROR_INDENT)))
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
            .py(px(space::MD))
            .px(px(10.0))
            .bg(card_bg(entry.card_tint(), &theme.colors))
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
    use super::{LogEntry, card_bg};
    use crate::theme::Colors;
    use protide_core::execution::sio::{SioDirection, SioEvent};
    use protide_core::execution::ws::{WsDirection, WsMessage};

    fn ws(direction: WsDirection) -> WsMessage {
        WsMessage {
            direction,
            content: String::new(),
            timestamp: chrono::Local::now(),
        }
    }

    fn sio(direction: SioDirection, is_ack: bool) -> SioEvent {
        SioEvent {
            direction,
            namespace: "/".into(),
            event_name: "e".into(),
            payload: String::new(),
            ack_id: None,
            is_ack,
            timestamp: chrono::Local::now(),
        }
    }

    /// WebSocket and Socket.IO cards share one look (WebSocket.dc.html):
    /// sent tinted with the accent, received on `bg_secondary`, an ack
    /// tinted with info.
    #[test]
    fn sent_and_received_cards_look_alike_in_both_logs() {
        fn bg(entry: impl LogEntry, c: &Colors) -> gpui::Hsla {
            card_bg(entry.card_tint(), c)
        }
        for c in [Colors::dark(), Colors::light()] {
            let sent = c.accent.opacity(0.08);
            assert_eq!(bg(ws(WsDirection::Sent), &c), sent);
            assert_eq!(bg(sio(SioDirection::Sent, false), &c), sent);
            assert_eq!(bg(ws(WsDirection::Received), &c), c.bg_secondary);
            assert_eq!(bg(sio(SioDirection::Received, false), &c), c.bg_secondary);
            assert_eq!(
                bg(sio(SioDirection::Received, true), &c),
                c.info.opacity(0.08)
            );
        }
    }
}
