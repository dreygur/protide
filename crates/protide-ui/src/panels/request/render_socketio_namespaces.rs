//! Socket.IO namespaces row: chips of connected namespaces, the selected one
//! is where Emit sends, plus a field to connect another.

use gpui::{Context, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};

use super::super::request_types::EditTarget;
use super::RequestPanel;
use super::render_socketio_helpers::{sio_action_button, sio_chip, sio_chip_remove};
use crate::theme;
use protide_core::execution::ws::WebSocketExecutor;

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_socketio_namespaces(
        &mut self,
        is_connected: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = theme::current(cx);
        let namespaces = self.sio.namespaces.clone();
        let emit_ns = self.sio.emit_namespace.clone();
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
                        self.render_sio_field(
                            "CONNECTED NAMESPACES",
                            EditTarget::SioNamespaceInput,
                            "/another",
                            cx,
                        )
                        .flex_1(),
                    )
                    .child(
                        sio_action_button(&theme, "sio-ns-add-btn", "Add", is_connected).on_click(
                            cx.listener(|this, _, _, cx| this.connect_socketio_namespace(cx)),
                        ),
                    ),
            )
            .when(!namespaces.is_empty(), |el| {
                el.child(div().flex().flex_wrap().gap(px(4.0)).children(
                    namespaces.into_iter().enumerate().map(|(i, ns)| {
                        let chip_id = SharedString::from(format!("sio-ns-{ns}"));
                        let selected = ns.clone();
                        sio_chip(&theme, chip_id, &ns, ns == emit_ns)
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.sio.emit_namespace = selected.clone();
                                cx.notify();
                            }))
                            // The first namespace is the connection itself; Disconnect closes it.
                            .when(i > 0, |chip| {
                                let remove_id = SharedString::from(format!("sio-ns-close-{ns}"));
                                chip.child(sio_chip_remove(&theme, remove_id).on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.disconnect_socketio_namespace(ns.clone(), cx);
                                    }),
                                ))
                            })
                    }),
                ))
            })
    }
}
