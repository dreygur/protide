//! Auth cards: the shared card frame and header, the None card and the
//! Bearer card.

use gpui::{AppContext, Context, IntoElement, ParentElement, Styled, div, px};

use super::super::request_types::{AuthType, EditTarget};
use super::RequestPanel;
use crate::components::icons::{ICON_CIRCLE_X, ICON_FORM, ICON_LG, ICON_MD, icon};
use crate::theme::{self, MONO_FONT, text};
use protide_core::execution::ws::WebSocketExecutor;

/// The 32px tile leading a card's header.
const TILE: f32 = 32.0;

/// A card on the raised chip colour at half strength.
pub(super) fn auth_card(cx: &impl AppContext) -> gpui::Div {
    let c = theme::current(cx).colors;
    div()
        .w_full()
        .p(px(16.0))
        .bg(c.bg_chip.opacity(0.5))
        .border_1()
        .border_color(c.border_control.opacity(0.6))
        .flex()
        .flex_col()
        .gap(px(12.0))
}

/// A card's header: the accent tile with `icon_path`, the `title`, and the
/// `hint` under it (set in mono when it shows a header line).
pub(super) fn auth_card_head(
    icon_path: &'static str,
    title: &'static str,
    hint: &'static str,
    mono_hint: bool,
    cx: &impl AppContext,
) -> gpui::Div {
    let c = theme::current(cx).colors;
    div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .child(
            div()
                .flex_none()
                .size(px(TILE))
                .flex()
                .items_center()
                .justify_center()
                .bg(c.accent.opacity(0.1))
                .child(icon(icon_path, ICON_LG, c.accent)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(c.text_primary)
                        .child(title),
                )
                .child({
                    let hint_el = div()
                        .text_size(px(text::META))
                        .text_color(c.text_muted)
                        .child(hint);
                    if mono_hint {
                        hint_el.font_family(MONO_FONT)
                    } else {
                        hint_el
                    }
                }),
        )
}

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_auth_content(
        &mut self,
        auth_type: AuthType,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        match auth_type {
            AuthType::None => render_auth_none(cx).into_any_element(),
            AuthType::Bearer => self.render_bearer_content(cx),
            AuthType::Basic => self.render_basic_content(cx),
            AuthType::ApiKey => self.render_apikey_content(cx),
        }
    }

    fn render_bearer_content(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        auth_card(cx)
            .child(auth_card_head(
                ICON_FORM,
                "Bearer Token",
                "Authorization: Bearer <token>",
                true,
                cx,
            ))
            .child(self.render_auth_field(
                "TOKEN",
                "bearer-token",
                EditTarget::BearerToken,
                "Enter bearer token...",
                false,
                cx,
            ))
            .into_any_element()
    }
}

fn render_auth_none(cx: &impl AppContext) -> gpui::Div {
    let c = theme::current(cx).colors;
    auth_card(cx)
        .flex_row()
        .items_center()
        .child(
            div()
                .flex_none()
                .size(px(TILE))
                .flex()
                .items_center()
                .justify_center()
                .bg(c.text_muted.opacity(0.1))
                .child(icon(ICON_CIRCLE_X, ICON_MD, c.text_muted)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .p(px(20.0))
                .child(
                    div()
                        .text_size(px(text::BODY))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(c.text_secondary)
                        .child("No Authentication"),
                )
                .child(
                    div()
                        .text_size(px(text::META))
                        .text_color(c.text_muted)
                        .child("Request will be sent without auth headers"),
                ),
        )
}
