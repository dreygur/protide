//! The Socket.IO Emit area: namespace and event, the JSON payload, the
//! ACK request and Emit.

use gpui::{
    AnyElement, Context, IntoElement, ParentElement, Role, Styled, Toggled, div, prelude::*, px,
};

use super::super::request_types::EditTarget;
use super::RequestPanel;
use super::render_compose::{payload_box, send_button};
use super::render_socketio_helpers::sio_section_label;
use crate::components::ui_kit::checkbox_box;
use crate::theme::{self, space, text};

/// The namespace field beside the event field.
const NAMESPACE_W: f32 = 140.0;

impl RequestPanel {
    pub(super) fn render_socketio_compose(
        &mut self,
        is_connected: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let theme = theme::current(cx);
        let want_ack = self.sio_want_ack;
        let fields = div()
            .flex()
            .gap(px(space::MD))
            .child(
                self.render_field("Namespace", EditTarget::SioNamespace, "/", cx)
                    .w(px(NAMESPACE_W)),
            )
            .child(
                self.render_field("Event", EditTarget::SioEventName, "message", cx)
                    .flex_1(),
            );
        let payload = div()
            .flex_1()
            .min_h(px(0.0))
            .flex()
            .flex_col()
            .gap(px(space::XS))
            .child(sio_section_label(&theme, "Payload (JSON)"))
            .child(payload_box(&self.sio_payload_editor, cx));
        let actions = div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .id("sio-ack-toggle")
                    .role(Role::CheckBox)
                    .aria_label("Request ACK")
                    .aria_toggled(Toggled::from(want_ack))
                    .flex()
                    .items_center()
                    .gap(px(space::MD))
                    .text_size(px(text::BODY))
                    .text_color(theme.colors.text_primary)
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.sio_want_ack = !this.sio_want_ack;
                        cx.notify();
                    }))
                    .child(checkbox_box(want_ack, cx))
                    .child("Request ACK"),
            )
            .child(
                send_button("sio-emit-btn", "Emit", is_connected, cx).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if is_connected {
                            this.emit_socketio_event(cx);
                        }
                    },
                )),
            );
        vec![
            fields.into_any_element(),
            payload.into_any_element(),
            actions.into_any_element(),
        ]
    }
}
