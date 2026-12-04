use super::*;
use crate::components::ui_kit::field;
use crate::theme::text;
use gpui::{
    Context, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    SharedString, Styled, Window, canvas, div, px,
};

/// Text size of the explorer's own inputs (env fields, rename), in the mono font.
pub(super) const FIELD_TEXT: f32 = text::BODY;
/// Width of one mono character at `FIELD_TEXT`.
pub(super) const FIELD_CHAR_W: f32 = FIELD_TEXT * 0.6;
/// Inner left and right padding of an env field.
pub(super) const FIELD_PAD: f32 = 8.0;
/// Inner left padding of the rename field.
const RENAME_PAD: f32 = 4.0;

impl ExplorerPanel {
    /// An env editor field over `target`: `width` px wide, or filling the row
    /// when `None`.
    pub(super) fn render_text_input(
        &mut self,
        id: impl Into<SharedString>,
        target: EnvEditTarget,
        text: &str,
        placeholder: &'static str,
        is_editing: bool,
        selection: std::ops::Range<usize>,
        width: Option<f32>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = theme::current(cx);
        let scroll = if is_editing {
            self.edit_scroll_offsets
                .get(&target)
                .copied()
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let max_chars = width.map(|w| ((w - 2.0 * FIELD_PAD) / FIELD_CHAR_W).max(1.0) as usize);

        field(is_editing, cx)
            .id(id.into())
            .px(px(FIELD_PAD))
            .when_some(width, |el, w| el.flex_none().w(px(w)).min_w(px(40.0)))
            .when(width.is_none(), |el| el.flex_1().min_w(px(0.0)))
            .overflow_hidden()
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.start_editing(target, window, cx);
                    this.handle_edit_mouse_down(event, target, FIELD_CHAR_W, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.handle_edit_mouse_move(event, FIELD_CHAR_W, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| {
                    this.handle_edit_mouse_up(event, cx);
                }),
            )
            .child({
                let entity = cx.entity();
                canvas(
                    move |bounds, _, cx| {
                        entity.update(cx, |this, _| {
                            this.edit_input_origins
                                .insert(target, f32::from(bounds.origin.x) + FIELD_PAD);
                            this.edit_input_widths
                                .insert(target, f32::from(bounds.size.width));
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
                text,
                selection: &selection,
                is_focused: is_editing,
                font_size: FIELD_TEXT,
                text_color: theme.colors.text_primary,
                placeholder: Some(placeholder),
                placeholder_color: theme.colors.text_muted,
                max_chars,
                selection_bg: theme.colors.accent.opacity(SELECTION_ALPHA),
                scroll_x: scroll,
                tints: &[],
            }))
    }

    /// The rename field over a tree row's name: accent border, whole name
    /// selected when it opens.
    pub(super) fn render_rename_input(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = theme::current(cx);

        div()
            .id("rename-input")
            .flex_1()
            .min_w(px(0.0))
            .h(px(theme::sizes::INPUT_SM))
            .mr(px(6.0))
            .px(px(RENAME_PAD))
            .flex()
            .items_center()
            .bg(theme.colors.bg_elevated)
            .border_1()
            .border_color(theme.colors.accent)
            .overflow_hidden()
            .cursor_text()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(
                    move |this, event: &MouseDownEvent, window: &mut Window, cx| {
                        cx.stop_propagation();
                        this.edit_focus.focus(window, cx);
                        this.handle_rename_mouse_down(event, cx);
                    },
                ),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.handle_rename_mouse_move(event, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.rename_is_selecting = false;
                    cx.notify();
                }),
            )
            .child({
                let entity = cx.entity();
                canvas(
                    move |bounds, _, cx| {
                        entity.update(cx, |this, _| {
                            this.rename_input_origin = f32::from(bounds.origin.x) + RENAME_PAD;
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
                text: &self.rename_text,
                selection: &self.rename_selection,
                is_focused: true,
                font_size: FIELD_TEXT,
                text_color: theme.colors.text_primary,
                placeholder: None,
                placeholder_color: theme.colors.text_muted,
                max_chars: None,
                selection_bg: theme.colors.accent.opacity(SELECTION_ALPHA),
                scroll_x: 0.0,
                tints: &[],
            }))
    }
}
