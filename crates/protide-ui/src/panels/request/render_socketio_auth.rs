//! Socket.IO Auth tab: the JSON object sent with every namespace CONNECT.

use gpui::{Context, IntoElement, ParentElement, Styled, div, px};

use super::super::request_types::EditTarget;
use super::RequestPanel;
use crate::theme::{self, space, text};
use protide_core::execution::ws::WebSocketExecutor;

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_socketio_auth_tab(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let theme = theme::current(cx);
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(space::MD))
            .p(px(space::LG))
            .child(self.render_field(
                "Auth (JSON object)",
                EditTarget::SioAuth,
                r#"{"token": "{{token}}"}"#,
                cx,
            ))
            .child(
                div()
                    .text_size(px(text::META))
                    .text_color(theme.colors.text_secondary)
                    .child("Sent with each namespace CONNECT. Leave blank to send none."),
            )
            .into_any_element()
    }
}
