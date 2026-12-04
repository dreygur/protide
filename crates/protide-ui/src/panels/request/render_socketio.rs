//! Socket.IO events tab: the filter and event log over the Emit area, with
//! namespaces and rooms in a side column.

use gpui::{Context, ParentElement, Styled, div, prelude::*, px};

use super::super::request_types::{EditTarget, SioConnectionState};
use super::RequestPanel;
use super::render_compose::Compose;
use crate::theme::{self, space};
use protide_core::execution::ws::WebSocketExecutor;

/// The namespaces and rooms column.
const SIDE_W: f32 = 300.0;

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_socketio_events_tab(
        &mut self,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let is_connected = self.sio_state == SioConnectionState::Connected;
        let log = div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .child(self.render_log_filter(
                EditTarget::SioFilter,
                "Filter events by name or namespace",
                cx,
            ))
            .child(
                div()
                    .id("sio-messages-container")
                    .flex_1()
                    .w_full()
                    .min_h(px(60.0))
                    .child(self.sio_log.clone()),
            )
            .into_any_element();
        let compose = self.render_socketio_compose(is_connected, cx);
        let main = self
            .compose_split("sio-events-main", Compose::Sio, log, compose, cx)
            .flex_1()
            .min_w(px(0.0));

        div()
            .id("sio-events-tab")
            .size_full()
            .flex()
            .track_focus(&self.edit_focus)
            .child(main)
            .child(
                div()
                    .id("sio-side")
                    .w(px(SIDE_W))
                    .flex_none()
                    .h_full()
                    .flex()
                    .flex_col()
                    .gap(px(24.0))
                    .py(px(14.0))
                    .px(px(space::XL))
                    .border_l_1()
                    .border_color(c.border)
                    .bg(c.bg_secondary)
                    .overflow_scroll()
                    .child(self.render_socketio_namespaces(is_connected, cx))
                    .child(self.render_socketio_rooms(is_connected, cx)),
            )
            .into_any_element()
    }
}
