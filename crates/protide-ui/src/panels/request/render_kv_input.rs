//! The one editable text box every key/value table, form body, auth card and
//! labelled field draws: a framed mono field that becomes the focused field
//! (accent border, 3px ring) while it is edited.

use std::ops::Range;

use gpui::{
    Context, Div, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement, Pixels, Role,
    SharedString, Stateful, Styled, canvas, div, prelude::*, px,
};

use super::super::request_types::EditTarget;
use super::RequestPanel;
use crate::components::ui_kit::focus_ring;
use crate::components::{SELECTION_ALPHA, TextView, text_view};
use crate::theme::{self, sizes, text};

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

/// Marks a hand drawn text box as a text input named `label` holding `value`.
pub(super) fn text_input_a11y(
    el: Stateful<Div>,
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
) -> Stateful<Div> {
    el.role(Role::TextInput).aria_label(label).aria_value(value)
}

/// What a screen reader calls the box editing `target`; table rows count from 1.
fn edit_label(target: EditTarget) -> SharedString {
    use EditTarget::*;
    let row = |what: &str, i: usize, part: &str| format!("{what} {} {part}", i + 1).into();
    match target {
        ParamKey(i) => row("Param", i, "key"),
        ParamValue(i) => row("Param", i, "value"),
        HeaderKey(i) => row("Header", i, "name"),
        HeaderValue(i) => row("Header", i, "value"),
        FormKey(i) => row("Form field", i, "key"),
        FormValue(i) => row("Form field", i, "value"),
        GrpcMetaKey(i) => row("Metadata", i, "key"),
        GrpcMetaValue(i) => row("Metadata", i, "value"),
        BearerToken => "Token".into(),
        BasicUsername => "Username".into(),
        BasicPassword => "Password".into(),
        ApiKeyName => "Key name".into(),
        ApiKeyValue => "API key".into(),
        SioNamespace => "Namespace".into(),
        SioEventName => "Event".into(),
        SioRoomName => "Room".into(),
        SioAuth => "Auth (JSON object)".into(),
        SioJoinEvent => "Join event".into(),
        SioLeaveEvent => "Leave event".into(),
        SioNamespaceInput => "Add namespace".into(),
        SioFilter => "Filter events".into(),
        WsFilter => "Filter messages".into(),
        GqlOperation => "Operation name".into(),
        GqlSchemaSearch => "Filter types".into(),
    }
}

impl RequestPanel {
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
        let el = div().id(SharedString::from(id.clone()));
        text_input_a11y(el, edit_label(target), shown.to_string())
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
            .child(text_view(TextView {
                text: shown,
                selection: &selection,
                is_focused: is_editing,
                font_size: text::BODY,
                text_color: c.text_primary,
                placeholder: Some(placeholder),
                placeholder_color: c.text_muted,
                max_chars,
                selection_bg: c.accent.opacity(SELECTION_ALPHA),
                scroll_x: 0.0,
                tints: &[],
            }))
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

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::Element;
    use gpui::accesskit::Node;

    /// The role, label and value a text box built by `text_input_a11y` reports.
    fn announced(label: SharedString, value: &str) -> (Option<Role>, Node) {
        let el = text_input_a11y(div().id("t"), label, value.to_string());
        let mut node = Node::new(Role::Unknown);
        el.write_a11y_info(&mut node);
        (el.a11y_role(), node)
    }

    #[test]
    fn a_text_box_is_a_named_text_input_holding_its_text() {
        let (role, node) = announced("Request URL".into(), "https://x.dev");
        assert_eq!(role, Some(Role::TextInput));
        assert_eq!(node.label(), Some("Request URL"));
        assert_eq!(node.value(), Some("https://x.dev"));
    }

    #[test]
    fn an_edit_box_is_named_after_its_target_and_row() {
        let (_, node) = announced(edit_label(EditTarget::HeaderValue(1)), "json");
        assert_eq!(node.label(), Some("Header 2 value"));
        assert_eq!(&*edit_label(EditTarget::ParamKey(0)), "Param 1 key");
        assert_eq!(&*edit_label(EditTarget::BasicPassword), "Password");
    }
}
