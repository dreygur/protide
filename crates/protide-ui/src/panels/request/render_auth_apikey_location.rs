//! The API key's ADD TO segmented control: Header or Query Param.

use gpui::{ParentElement, Styled, div, prelude::*, px};

use super::super::request_types::ApiKeyLocation;
use crate::theme::{self, MONO_FONT, sizes, text};
use protide_core::execution::ws::WebSocketExecutor;

/// Each place the key can go: its id, glyph and label.
const LOCATIONS: [(ApiKeyLocation, &str, &str, &str); 2] = [
    (ApiKeyLocation::Header, "api-key-header", "H", "Header"),
    (
        ApiKeyLocation::QueryParam,
        "api-key-query",
        "?",
        "Query Param",
    ),
];

pub(super) fn render_apikey_location_selector<E: WebSocketExecutor>(
    location: ApiKeyLocation,
    cx: &mut gpui::Context<super::RequestPanel<E>>,
) -> gpui::Div {
    let c = theme::current(cx).colors;
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(text::META))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(c.text_secondary)
                .child("ADD TO"),
        )
        .child(
            div()
                .h(px(sizes::INPUT_MD))
                .flex()
                .items_center()
                .gap(px(4.0))
                .p(px(3.0))
                .bg(c.bg_primary)
                .text_size(px(text::META))
                .whitespace_nowrap()
                .children(LOCATIONS.iter().map(|&(at, id, glyph, label)| {
                    let on = at == location;
                    div()
                        .id(id)
                        .h_full()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .px(px(10.0))
                        .cursor_pointer()
                        .when(on, |el| {
                            el.bg(c.bg_chip)
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(c.text_primary)
                                .child(div().font_family(MONO_FONT).child(glyph))
                        })
                        .when(!on, |el| {
                            el.text_color(c.text_muted)
                                .hover(|s| s.text_color(c.text_secondary))
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if this.api_key_location != at {
                                this.toggle_api_key_location(cx);
                            }
                        }))
                        .child(label)
                })),
        )
}
