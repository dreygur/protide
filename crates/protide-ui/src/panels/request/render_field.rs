//! A single line input bound to an `EditTarget`, alone or under a label.
//! Socket.IO and GraphQL fields share it.

use gpui::{Context, IntoElement, ParentElement, Styled, div, px};

use super::super::request_types::EditTarget;
use super::RequestPanel;
use super::render_socketio_helpers::sio_section_label;
use crate::theme;
use protide_core::execution::ws::WebSocketExecutor;

impl<E: WebSocketExecutor> RequestPanel<E> {
    /// The input alone, drawn as `field-{target:?}`.
    pub(super) fn render_input(
        &mut self,
        target: EditTarget,
        placeholder: &'static str,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let editing = self.active_edit == Some(target);
        let selection = if editing {
            self.edit_selection.clone()
        } else {
            0..0
        };
        let text = self.get_edit_text(target).to_string();
        self.render_kv_input_flex(
            format!("field-{target:?}"),
            target,
            &text,
            placeholder,
            editing,
            selection,
            cx,
        )
        .into_any_element()
    }

    /// The input under a small `label`.
    pub(super) fn render_field(
        &mut self,
        label: &'static str,
        target: EditTarget,
        placeholder: &'static str,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let theme = theme::current(cx);
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(sio_section_label(&theme, label))
            .child(self.render_input(target, placeholder, cx))
    }
}
