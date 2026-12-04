//! Send (Cancel while busy), Save and the "..." More button at the end of the URL row.

use gpui::{Context, FontWeight, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::super::request_types::{RequestMode, SioConnectionState, WsConnectionState};
use super::RequestPanel;
use crate::components::icons::{ICON_ELLIPSIS, ICON_LG, ICON_MD, ICON_STOP, icon};
use crate::components::toolbar_btn;
use crate::components::ui_kit::{ButtonKind, KbdStyle, button, kbd, status_dot, tooltip_text};
use crate::main_window::shortcuts::SEND_KEYS;
use crate::theme::{self, sizes, text};
use protide_core::execution::ws::WebSocketExecutor;

/// Fits "Saved!" and the changed on disk dot, so the label swap never moves the URL field.
const SAVE_BTN_W: f32 = 64.0;
/// Cancel keeps one width so the row does not shift while a request runs.
const CANCEL_BTN_W: f32 = 104.0;

/// What the Send button does in the panel's current state.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SendAction {
    Send,
    Cancel,
    Connect,
    Connecting,
    Disconnect,
}

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn send_action(&self) -> SendAction {
        if self.is_loading() {
            return SendAction::Cancel;
        }
        let live = match self.request_mode {
            RequestMode::WebSocket => match self.ws_state {
                WsConnectionState::Connected => Some(true),
                WsConnectionState::Connecting => None,
                _ => Some(false),
            },
            RequestMode::SocketIo => match self.sio_state {
                SioConnectionState::Connected => Some(true),
                SioConnectionState::Connecting => None,
                SioConnectionState::Disconnected | SioConnectionState::Error => Some(false),
            },
            _ => return SendAction::Send,
        };
        match live {
            Some(true) => SendAction::Disconnect,
            Some(false) => SendAction::Connect,
            None => SendAction::Connecting,
        }
    }

    pub(super) fn render_send_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let action = self.send_action();
        let kind = match action {
            SendAction::Cancel => ButtonKind::Secondary,
            SendAction::Disconnect => ButtonKind::Danger,
            _ => ButtonKind::Primary,
        };
        let label = match action {
            SendAction::Send => "Send",
            SendAction::Cancel => "Cancel",
            SendAction::Connect => "Connect",
            SendAction::Connecting => "Connecting...",
            SendAction::Disconnect => "Disconnect",
        };
        button("send-button", kind, cx)
            .debug_selector(|| "send-button".to_string())
            .h(px(sizes::INPUT_MD))
            .px(px(16.0))
            .text_size(px(text::EMPHASIS))
            .font_weight(FontWeight::SEMIBOLD)
            .when(action == SendAction::Cancel, |el| {
                el.w(px(CANCEL_BTN_W))
                    .gap(px(8.0))
                    .border_color(c.border_strong)
                    .child(icon(ICON_STOP, ICON_MD, c.text_primary))
            })
            .when(action == SendAction::Connecting, |el| {
                el.bg(c.accent.opacity(0.5))
                    .hover(|s| s.bg(c.accent.opacity(0.5)))
            })
            .child(label)
            .when(action == SendAction::Send, |el| {
                el.pr(px(8.0))
                    .gap(px(10.0))
                    .child(kbd(SEND_KEYS, KbdStyle::OnAccent, cx))
            })
            .on_click(cx.listener(move |this, _, _, cx| match action {
                SendAction::Cancel => this.cancel(cx),
                SendAction::Disconnect if this.request_mode == RequestMode::WebSocket => {
                    this.disconnect_websocket(cx)
                }
                SendAction::Disconnect => this.disconnect_socketio(cx),
                _ => this.send_or_connect(cx),
            }))
    }

    pub(super) fn render_save_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let is_saved = self.save_feedback;
        let has_conflict = self.external_change_pending && !is_saved;
        let tone = if is_saved {
            Some(c.accent)
        } else if has_conflict {
            Some(c.warning)
        } else {
            None
        };
        button("save-button", ButtonKind::Outline(tone), cx)
            .debug_selector(|| "save-button".to_string())
            .h(px(sizes::INPUT_MD))
            .w(px(SAVE_BTN_W))
            .when(has_conflict, |el| {
                el.tooltip(tooltip_text("File changed on disk"))
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.save_request(cx);
            }))
            .child(if is_saved { "Saved!" } else { "Save" })
            .when(has_conflict, |el| {
                el.child(status_dot(6.0, c.warning, true))
            })
    }

    pub(super) fn render_more_button(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let open = self.more_menu_open;
        div()
            .relative()
            .flex_none()
            .child(
                toolbar_btn("more-button", cx)
                    .debug_selector(|| "more-button".to_string())
                    .group("more-button")
                    .w(px(sizes::INPUT_MD))
                    .px_0()
                    .when(open, |el| el.bg(c.bg_chip))
                    .child(
                        icon(
                            ICON_ELLIPSIS,
                            ICON_LG,
                            if open {
                                c.text_primary
                            } else {
                                c.text_secondary
                            },
                        )
                        .group_hover("more-button", |s| s.text_color(c.text_primary)),
                    )
                    .when(!open, |el| el.tooltip(tooltip_text("More")))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_url_menus();
                        this.more_menu_open = true;
                        cx.notify();
                    })),
            )
            .when(open, |el| el.children(self.render_more_menu(window, cx)))
    }
}
