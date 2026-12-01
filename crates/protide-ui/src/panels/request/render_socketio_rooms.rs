//! Socket.IO rooms row: room name, the join and leave event names, and the
//! chips of joined rooms.

use gpui::{Context, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};

use super::super::request_types::EditTarget;
use super::RequestPanel;
use super::render_socketio_helpers::{
    sio_action_button, sio_chip, sio_chip_remove, sio_section_label,
};
use crate::theme;
use protide_core::execution::ws::WebSocketExecutor;

const EVENT_NAME_W: f32 = 90.0;

impl<E: WebSocketExecutor> RequestPanel<E> {
    /// A labelled single line input bound to `target`.
    pub(super) fn render_sio_field(
        &mut self,
        label: &'static str,
        target: EditTarget,
        placeholder: &'static str,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let theme = theme::current(cx);
        let editing = self.active_edit == Some(target);
        let selection = if editing {
            self.edit_selection.clone()
        } else {
            0..0
        };
        let text = self.get_edit_text(target).to_string();
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(sio_section_label(&theme, label))
            .child(self.render_kv_input_flex(
                format!("sio-field-{target:?}"),
                target,
                &text,
                placeholder,
                editing,
                selection,
                cx,
            ))
    }

    pub(super) fn render_socketio_rooms(
        &mut self,
        is_connected: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = theme::current(cx);
        let active_rooms = self.sio_active_rooms.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .flex()
                    .gap(px(6.0))
                    .items_end()
                    .child(
                        self.render_sio_field("ROOMS", EditTarget::SioRoomName, "room-name", cx)
                            .flex_1(),
                    )
                    .child(
                        self.render_sio_field("JOIN EVENT", EditTarget::SioJoinEvent, "join", cx)
                            .w(px(EVENT_NAME_W)),
                    )
                    .child(
                        self.render_sio_field(
                            "LEAVE EVENT",
                            EditTarget::SioLeaveEvent,
                            "leave",
                            cx,
                        )
                        .w(px(EVENT_NAME_W)),
                    )
                    .child(
                        sio_action_button(&theme, "sio-join-btn", "Join", is_connected).on_click(
                            cx.listener(move |this, _, _, cx| {
                                if is_connected {
                                    this.join_socketio_room(cx);
                                }
                            }),
                        ),
                    ),
            )
            .when(!active_rooms.is_empty(), |el| {
                el.child(div().flex().flex_wrap().gap(px(4.0)).children(
                    active_rooms.into_iter().map(|room| {
                        let remove_id = SharedString::from(format!("leave-room-{room}"));
                        let chip_id = SharedString::from(format!("sio-room-{room}"));
                        sio_chip(&theme, chip_id, &room, false).child(
                            sio_chip_remove(&theme, remove_id).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.leave_socketio_room(room.clone(), cx);
                                },
                            )),
                        )
                    }),
                ))
            })
    }
}
