//! WebSocket messages tab: the filter and message log over the compose area.

use gpui::{Context, ParentElement, Styled, div, prelude::*, px};

use super::super::request_types::{EditTarget, WsConnectionState};
use super::RequestPanel;
use super::render_compose::{Compose, payload_box, section_title, send_button};
use protide_core::execution::ws::WebSocketExecutor;

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_websocket_messages_tab(
        &mut self,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let is_connected = self.ws_state == WsConnectionState::Connected;
        let log = div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .child(self.render_log_filter(EditTarget::WsFilter, "Filter messages", cx))
            .child(
                div()
                    .id("ws-messages-container")
                    .debug_selector(|| "ws-messages".to_string())
                    .flex_1()
                    .w_full()
                    .min_h(px(60.0))
                    .child(self.ws_log.clone()),
            )
            .into_any_element();
        let compose = vec![
            section_title("Message", cx).into_any_element(),
            payload_box(&self.ws_message_editor, cx).into_any_element(),
            div()
                .flex()
                .justify_end()
                .child(
                    send_button("ws-send-btn", "Send", is_connected, cx).on_click(cx.listener(
                        move |this, _, _, cx| {
                            if is_connected {
                                this.send_websocket_message(cx);
                            }
                        },
                    )),
                )
                .into_any_element(),
        ];
        self.compose_split("websocket-messages-tab", Compose::Ws, log, compose, cx)
            .track_focus(&self.edit_focus)
            .into_any_element()
    }
}
