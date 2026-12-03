//! Basic and API Key auth cards for RequestPanel.

use gpui::{Context, IntoElement, ParentElement, Styled, div, px};

use super::super::request_types::{ApiKeyLocation, EditTarget};
use super::RequestPanel;
use super::render_auth_apikey_location::render_apikey_location_selector;
use super::render_auth_content::{auth_card, auth_card_head};
use crate::components::icons::{ICON_KEY, ICON_USER};
use protide_core::execution::ws::WebSocketExecutor;

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_basic_content(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        auth_card(cx)
            .child(auth_card_head(
                ICON_USER,
                "Basic Authentication",
                "Authorization: Basic <base64>",
                true,
                cx,
            ))
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(self.render_auth_field(
                        "USERNAME",
                        "basic-username",
                        EditTarget::BasicUsername,
                        "Enter username...",
                        false,
                        cx,
                    ))
                    .child(self.render_auth_field(
                        "PASSWORD",
                        "basic-password",
                        EditTarget::BasicPassword,
                        "Enter password...",
                        true,
                        cx,
                    )),
            )
            .into_any_element()
    }

    pub(super) fn render_apikey_content(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let location = self.api_key_location;
        let hint = match location {
            ApiKeyLocation::Header => "Sent as request header",
            ApiKeyLocation::QueryParam => "Sent as query parameter",
        };
        auth_card(cx)
            .child(auth_card_head(ICON_KEY, "API Key", hint, false, cx))
            .child(
                div()
                    .flex()
                    .gap(px(12.0))
                    .child(self.render_auth_field(
                        "KEY NAME",
                        "api-key-name",
                        EditTarget::ApiKeyName,
                        "e.g., X-API-Key",
                        false,
                        cx,
                    ))
                    .child(self.render_auth_field(
                        "VALUE",
                        "api-key-value",
                        EditTarget::ApiKeyValue,
                        "Enter API key...",
                        true,
                        cx,
                    ))
                    .child(render_apikey_location_selector(location, cx)),
            )
            .into_any_element()
    }
}
