//! Socket.IO events tab rendering for RequestPanel

use gpui::{Context, ParentElement, Styled, div, prelude::*, px};

use super::super::request_types::{EditTarget, SioConnectionState};
use super::RequestPanel;
use super::render_socketio_helpers::{render_sio_event_item, render_sio_status_bar};
use crate::theme;
use protide_core::execution::ws::WebSocketExecutor;

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_socketio_events_tab(
        &mut self,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let theme = theme::current(cx);
        let sio_state = self.sio_state;
        let is_connected = sio_state == SioConnectionState::Connected;
        let is_connecting = sio_state == SioConnectionState::Connecting;
        let want_ack = self.sio_want_ack;
        let sio_scroll = self.sio_scroll.clone();

        // Filtering is display only; indices stay those of the ring buffer.
        let filter = self.sio.filter.clone();
        let visible: Vec<_> = self
            .sio_messages
            .iter()
            .enumerate()
            .filter(|(_, event)| event.matches(&filter))
            .map(|(i, event)| render_sio_event_item(i, event, &theme))
            .collect();
        let empty_text = if self.sio_messages.is_empty() {
            "No events yet. Connect to start."
        } else {
            "No events match the filter."
        };

        div()
            .id("sio-events-tab")
            .w_full()
            .h_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .track_focus(&self.edit_focus)
            .child(render_sio_status_bar(
                &theme,
                sio_state,
                is_connected,
                is_connecting,
            ))
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(
                        self.render_sio_field("NAMESPACE", EditTarget::SioNamespace, "/", cx)
                            .w(px(140.0)),
                    )
                    .child(
                        self.render_sio_field(
                            "EVENT NAME",
                            EditTarget::SioEventName,
                            "message",
                            cx,
                        )
                        .flex_1(),
                    ),
            )
            .child(self.render_socketio_namespaces(is_connected, cx))
            .child(self.render_socketio_rooms(is_connected, cx))
            .child(self.render_sio_field(
                "FILTER EVENTS",
                EditTarget::SioFilter,
                "event name or namespace",
                cx,
            ))
            .child(
                div()
                    .id("sio-messages-container")
                    .flex_1()
                    .w_full()
                    .min_h(px(100.0))
                    .border_1()
                    .border_color(theme.colors.border)
                    .bg(theme.colors.bg_primary)
                    .overflow_scroll()
                    .track_scroll(&sio_scroll)
                    .flex()
                    .flex_col()
                    .when(visible.is_empty(), |el| {
                        el.items_center().justify_center().child(
                            div()
                                .text_size(px(12.0))
                                .text_color(theme.colors.text_muted)
                                .child(empty_text),
                        )
                    })
                    .when(!visible.is_empty(), |el| {
                        el.p(px(8.0)).gap(px(4.0)).children(visible)
                    }),
            )
            .child(self.render_socketio_compose(want_ack, is_connected, cx))
            .into_any_element()
    }
}
