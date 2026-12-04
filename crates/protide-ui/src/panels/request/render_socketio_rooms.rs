//! Socket.IO rooms section: room name, the join and leave event names, Join,
//! and the chips of joined rooms.

use gpui::{Context, IntoElement, ParentElement, Role, SharedString, Styled, div, prelude::*, px};

use super::super::request_types::EditTarget;
use super::RequestPanel;
use super::render_compose::{action_button, section_title};
use super::render_socketio_helpers::{sio_chip, sio_chip_remove};
use super::render_socketio_namespaces::SECTION_GAP;
use crate::theme::{self, space};

impl RequestPanel {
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
            .gap(px(SECTION_GAP))
            .child(section_title("Rooms", cx))
            .child(self.render_field("Room", EditTarget::SioRoomName, "room-name", cx))
            .child(
                div()
                    .flex()
                    .gap(px(space::SM))
                    .child(
                        self.render_field("Join event", EditTarget::SioJoinEvent, "join", cx)
                            .flex_1(),
                    )
                    .child(
                        self.render_field("Leave event", EditTarget::SioLeaveEvent, "leave", cx)
                            .flex_1(),
                    ),
            )
            .child(div().flex().child(
                action_button("sio-join-btn", "Join", is_connected, cx).on_click(cx.listener(
                    move |this, _, _, cx| {
                        if is_connected {
                            this.join_socketio_room(cx);
                        }
                    },
                )),
            ))
            .when(!active_rooms.is_empty(), |el| {
                el.child(
                    div()
                        .id("sio-rooms")
                        .role(Role::List)
                        .aria_label("Joined rooms")
                        .flex()
                        .flex_wrap()
                        .gap(px(space::SM))
                        .children(active_rooms.into_iter().map(|room| {
                            let remove_id = SharedString::from(format!("leave-room-{room}"));
                            let chip_id = SharedString::from(format!("sio-room-{room}"));
                            let label = format!("Leave room {room}");
                            sio_chip(&theme, chip_id, &room, None).child(
                                sio_chip_remove(&theme, remove_id, label).on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.leave_socketio_room(room.clone(), cx);
                                    },
                                )),
                            )
                        })),
                )
            })
    }
}
