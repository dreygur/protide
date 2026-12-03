//! Tab bar and tab content routing for RequestPanel

use gpui::{Context, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};

use super::super::request_types::{AuthType, KeyValuePair, RequestMode};
use super::RequestPanel;
use crate::components::tab_item;
use crate::theme;
use protide_core::execution::ws::WebSocketExecutor;

fn active_count(pairs: &[KeyValuePair]) -> usize {
    pairs
        .iter()
        .filter(|p| p.enabled && !p.key.is_empty())
        .count()
}

impl<E: WebSocketExecutor> RequestPanel<E> {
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

    pub(super) fn render_tabs(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::current(cx);
        let tab_labels = self.request_mode.tab_labels();
        let active_tab = self.active_tab;

        div()
            .h(px(40.0))
            .w_full()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(theme.colors.border)
            .bg(theme.colors.bg_primary)
            .children(tab_labels.iter().enumerate().map(|(i, label)| {
                let is_active = i == active_tab;
                let count = self.tab_count(label);

                tab_item(
                    SharedString::from(format!("req-tab-{}", i)),
                    *label,
                    is_active,
                    cx,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_tab(i, cx);
                }))
                .when(count > 0, |el| {
                    el.child(
                        div()
                            .px(px(5.0))
                            .py(px(1.0))
                            .bg(theme.colors.accent.opacity(0.15))
                            .text_size(px(10.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme.colors.accent)
                            .child(format!("{}", count)),
                    )
                })
            }))
    }

    pub(super) fn render_tab_content(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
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
                2 => self.render_body_tab(cx),
                3 => self.render_auth_tab(cx),
                4 => self.render_scripts_tab(cx),
                5 => self.render_data_tab(cx),
                6 => self.render_settings_tab(cx),
                _ => div().into_any_element(),
            },
            RequestMode::Grpc => match self.active_tab {
                0 => self.render_grpc_message_tab(cx),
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
