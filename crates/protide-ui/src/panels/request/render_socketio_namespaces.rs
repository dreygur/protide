//! Socket.IO namespaces section: a field to connect another namespace, then
//! chips of the connected ones; the selected one is where Emit sends.

use gpui::{Context, IntoElement, ParentElement, Role, SharedString, Styled, div, prelude::*, px};

use super::super::request_types::EditTarget;
use super::RequestPanel;
use super::render_compose::{action_button, section_title};
use super::render_socketio_helpers::{sio_chip, sio_chip_remove};
use crate::theme::{self, space};

/// Between a section's title, fields and chips.
pub(super) const SECTION_GAP: f32 = 10.0;

impl RequestPanel {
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
            .gap(px(SECTION_GAP))
            .child(section_title("Namespaces", cx))
            .child(
                div()
                    .flex()
                    .gap(px(space::SM))
                    .child(self.render_input(EditTarget::SioNamespaceInput, "/another", cx))
                    .child(
                        action_button("sio-ns-add-btn", "Add", is_connected, cx).on_click(
                            cx.listener(|this, _, _, cx| this.connect_socketio_namespace(cx)),
                        ),
                    ),
            )
            .when(!namespaces.is_empty(), |el| {
                el.child(
                    div()
                        .id("sio-namespaces")
                        .role(Role::ListBox)
                        .aria_label("Namespaces")
                        .flex()
                        .flex_wrap()
                        .gap(px(space::SM))
                        .children(namespaces.into_iter().enumerate().map(|(i, ns)| {
                            let chip_id = SharedString::from(format!("sio-ns-{ns}"));
                            let selected = ns.clone();
                            sio_chip(&theme, chip_id, &ns, Some(ns == emit_ns))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.sio.emit_namespace = selected.clone();
                                    cx.notify();
                                }))
                                // The first namespace is the connection itself; Disconnect closes it.
                                .when(i > 0, |chip| {
                                    let remove_id =
                                        SharedString::from(format!("sio-ns-close-{ns}"));
                                    let label = format!("Close namespace {ns}");
                                    chip.child(sio_chip_remove(&theme, remove_id, label).on_click(
                                        cx.listener(move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.disconnect_socketio_namespace(ns.clone(), cx);
                                        }),
                                    ))
                                })
                        })),
                )
            })
    }
}
