//! Tab strip and tab content routing for RequestPanel

use gpui::{
    Context, Hsla, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px,
};

use super::super::request_types::{
    AuthType, KeyValuePair, RequestMode, SioConnectionState, WsConnectionState,
};
use super::RequestPanel;
use crate::components::tab_item;
use crate::components::ui_kit::{count_chip, status_dot, tab_row, tab_strip};
use crate::theme::{self, Colors, text};

fn active_count(pairs: &[KeyValuePair]) -> usize {
    pairs.iter().filter(|p| p.is_sent()).count()
}

/// How a live connection reads at the right of the tab strip: label, colour,
/// tint alpha, and whether a square dot leads it (not while connecting).
fn connection_badge(state: WsConnectionState, c: &Colors) -> (&'static str, Hsla, f32, bool) {
    match state {
        WsConnectionState::Connected => ("Connected", c.accent, 0.12, true),
        WsConnectionState::Connecting => ("Connecting...", c.accent, 0.12, false),
        WsConnectionState::Error => ("Error", c.error, 0.12, true),
        WsConnectionState::Disconnected => ("Disconnected", c.text_secondary, 0.15, true),
    }
}

impl RequestPanel {
    /// The number a tab label carries; 0 shows none.
    pub(super) fn tab_count(&self, label: &str) -> usize {
        match label {
            "Params" => active_count(&self.params),
            "Headers" => active_count(&self.headers),
            "Metadata" => active_count(&self.grpc_metadata),
            "Auth" if self.request_mode == RequestMode::SocketIo => {
                usize::from(!self.sio.auth.trim().is_empty())
            }
            "Auth" => usize::from(self.auth_type != AuthType::None),
            _ => 0,
        }
    }

    /// The live connection's state in WebSocket terms, for the modes that hold one.
    fn connection_state(&self) -> Option<WsConnectionState> {
        match self.request_mode {
            RequestMode::WebSocket => Some(self.ws_state),
            RequestMode::SocketIo => Some(match self.sio_state {
                SioConnectionState::Connected => WsConnectionState::Connected,
                SioConnectionState::Connecting => WsConnectionState::Connecting,
                SioConnectionState::Disconnected => WsConnectionState::Disconnected,
                SioConnectionState::Error => WsConnectionState::Error,
            }),
            _ => None,
        }
    }

    pub(super) fn render_tabs(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let tab_labels = self.request_mode.tab_labels();
        let active_tab = self.active_tab;

        tab_strip(cx)
            .px(px(4.0))
            .child(
                tab_row("req-tabs", "Request").children(tab_labels.iter().enumerate().map(
                    |(i, label)| {
                        let count = self.tab_count(label);
                        tab_item(
                            SharedString::from(format!("req-tab-{}", i)),
                            *label,
                            i == active_tab,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_tab(i, cx);
                        }))
                        .when(count > 0, |el| {
                            el.child(count_chip(count.to_string(), None, cx))
                        })
                    },
                )),
            )
            .when_some(self.connection_state(), |el, state| {
                let (label, color, alpha, dot) = connection_badge(state, &c);
                el.child(
                    div()
                        .id("connection-badge")
                        .flex_none()
                        .mr(px(12.0))
                        .px(px(8.0))
                        .py(px(2.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(text::BODY))
                        .text_color(color)
                        .bg(color.opacity(alpha))
                        .when(dot, |el| el.child(status_dot(6.0, color, true)))
                        .child(label),
                )
            })
    }

    pub(super) fn render_tab_content(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        match self.request_mode {
            RequestMode::GraphQL => match self.active_tab {
                0 => self.render_graphql_query_tab(cx),
                1 => self.render_graphql_variables_tab(cx),
                2 => self.render_headers_tab(cx),
                3 => self.render_auth_tab(cx),
                4 => self.render_graphql_schema_tab(cx),
                _ => div().into_any_element(),
            },
            RequestMode::WebSocket => match self.active_tab {
                0 => self.render_websocket_messages_tab(cx),
                1 => self.render_headers_tab(cx),
                _ => div().into_any_element(),
            },
            RequestMode::SocketIo => match self.active_tab {
                0 => self.render_socketio_events_tab(cx),
                1 => self.render_headers_tab(cx),
                2 => self.render_socketio_auth_tab(cx),
                _ => div().into_any_element(),
            },
            RequestMode::Http => match self.active_tab {
                0 => self.render_params_tab(cx),
                1 => self.render_headers_tab(cx),
                2 => self.render_body_tab(window, cx),
                3 => self.render_auth_tab(cx),
                4 => self.render_scripts_tab(cx),
                5 => self.render_data_tab(cx),
                6 => self.render_settings_tab(cx),
                _ => div().into_any_element(),
            },
            RequestMode::Grpc => match self.active_tab {
                0 => self.render_grpc_message_tab(window, cx),
                1 => self.render_grpc_metadata_tab(cx),
                2 => self.render_grpc_proto_tab(cx),
                _ => div().into_any_element(),
            },
            RequestMode::Trpc => match self.active_tab {
                0 => self.render_trpc_playground_tab(cx),
                1 => self.render_headers_tab(cx),
                2 => self.render_auth_tab(cx),
                _ => div().into_any_element(),
            },
        }
    }
}
