//! The one editable text box every key/value table, form body, auth card and
//! labelled field draws: a framed mono field that becomes the focused field
//! (accent border, 3px ring) while it is edited.

use std::ops::Range;

use gpui::{
    Context, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, SharedString,
    Stateful, Styled, canvas, div, prelude::*, px,
};

use super::super::request_types::EditTarget;
use super::RequestPanel;
use crate::components::render_text_view_with_max;
use crate::components::ui_kit::focus_ring;
use crate::theme::{self, sizes, text};
use protide_core::execution::ws::WebSocketExecutor;

/// Width of one mono glyph at the 12px body size.
const CHAR_W: f32 = 7.2;

/// The frame of an edit box: its height and side padding.
#[derive(Clone, Copy)]
pub(super) struct BoxFrame {
    pub height: f32,
    pub pad: f32,
}

/// Key/value cells and labelled fields: 28px, padding 8.
pub(super) const KV_FRAME: BoxFrame = BoxFrame {
    height: sizes::INPUT_SM,
    pad: 8.0,
};

/// Auth card fields: 32px, padding 12.
pub(super) const AUTH_FRAME: BoxFrame = BoxFrame {
    height: sizes::INPUT_MD,
    pad: 12.0,
};

impl<E: WebSocketExecutor> RequestPanel<E> {
    /// Render text with cursor/selection for kv inputs
    pub(super) fn render_kv_text(
        &self,
        text: &str,
        placeholder: &'static str,
        is_focused: bool,
        selection: Range<usize>,
        max_chars: Option<usize>,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let theme = theme::current(cx);
        render_text_view_with_max(
            text,
            &selection,
            is_focused,
            text::BODY,
            theme.colors.text_primary,
            Some(placeholder),
            theme.colors.text_muted,
            max_chars,
            theme.colors.accent.opacity(0.25),
        )
    }

    /// An edit box bound to `target`, showing `shown` (the text, or its mask).
    /// Caller sets the width. `max_chars` cuts the idle text to fit.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_edit_box(
        &mut self,
        id: String,
        target: EditTarget,
        shown: &str,
        placeholder: &'static str,
        is_editing: bool,
        selection: Range<usize>,
        frame: BoxFrame,
        max_chars: Option<usize>,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let c = theme::current(cx).colors;
        let BoxFrame { height, pad } = frame;
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id)
            .min_w(px(0.0))
            .px(px(pad))
            .flex()
            .bg(c.bg_tertiary)
            .border_1()
            .cursor_text()
            .text_size(px(text::BODY))
            .when(!is_editing, |el| {
                el.h(px(height))
                    .overflow_hidden()
                    .items_center()
                    .border_color(c.border_control)
            })
            .when(is_editing, |el| {
                el.min_h(px(height))
                    .py(px((height - 20.0) / 2.0))
                    .border_color(c.focus_ring)
                    .shadow(focus_ring(c.focus_ring))
            })
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.skip_blur = true;
                    this.start_editing(target, window, cx);
                    this.handle_edit_mouse_down(event, target, CHAR_W, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.handle_edit_mouse_move(event, CHAR_W, cx);
            }))
            .on_mouse_up(
                gpui::MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| {
                    this.handle_edit_mouse_up(event, cx);
                }),
            )
            .child({
                // Text starts after the 1px border and the side padding.
                let entity = cx.entity();
                canvas(
                    move |bounds, _, cx| {
                        entity.update(cx, |this, _| {
                            this.edit_input_origins
                                .insert(target, f32::from(bounds.origin.x) + 1.0 + pad);
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full()
            })
            .child(self.render_kv_text(shown, placeholder, is_editing, selection, max_chars, cx))
    }

    /// A key/value input field `width` wide (the key column).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn render_kv_input(
        &mut self,
        id: String,
        target: EditTarget,
        text: &str,
        placeholder: &'static str,
        is_editing: bool,
        selection: Range<usize>,
        width: Pixels,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let max_chars = (((f32::from(width) - 2.0 * KV_FRAME.pad) / CHAR_W).max(1.0)) as usize;
        self.render_edit_box(
            id,
            target,
            text,
            placeholder,
            is_editing,
            selection,
            KV_FRAME,
            Some(max_chars),
            cx,
        )
        .flex_none()
        .w(width)
    }

    /// A key/value input field taking the remaining width (the value column).
    pub(super) fn render_kv_input_flex(
        &mut self,
        id: String,
        target: EditTarget,
        text: &str,
        placeholder: &'static str,
        is_editing: bool,
        selection: Range<usize>,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        self.render_edit_box(
            id,
            target,
            text,
            placeholder,
            is_editing,
            selection,
            KV_FRAME,
            None,
            cx,
        )
        .flex_1()
    }
}
