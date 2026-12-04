//! What the WebSocket and Socket.IO tabs share: the log filter, the log over
//! a compose area split by a drag resized divider, the bordered payload
//! editor, section titles, and the buttons (Send / Emit, Add / Join).

use gpui::{
    AnyElement, Axis, Context, Div, Entity, FontWeight, MouseButton, MouseDownEvent,
    MouseMoveEvent, ParentElement, SharedString, Stateful, Styled, div, prelude::*, px,
};
use gpui_component::input::InputState;

use super::super::request_types::EditTarget;
use super::RequestPanel;
use super::render_kv_input::BoxFrame;
use crate::components::code_editor;
use crate::components::icons::{ICON_SEARCH, ICON_SM, icon};
use crate::components::ui_kit::{ButtonKind, KbdStyle, button, kbd, resize_handle, tooltip_text};
use crate::main_window::shortcuts::{SEND_KEYS, shortcut_label};
use crate::theme::{self, sizes, space, text};
use protide_core::execution::ws::WebSocketExecutor;

/// Heights a compose area can be dragged to.
const MAX_COMPOSE_H: f32 = 500.0;
/// The 44px row holding a log filter.
const FILTER_ROW_H: f32 = 44.0;
/// The filter's text starts after its search icon.
const FILTER_FRAME: BoxFrame = BoxFrame {
    height: sizes::INPUT_SM,
    pad: 28.0,
};

/// Which compose area a divider resizes.
#[derive(Clone, Copy)]
pub(super) enum Compose {
    Ws,
    Sio,
}

impl Compose {
    pub(super) fn default_h(self) -> f32 {
        match self {
            Self::Ws => 148.0,
            Self::Sio => 202.0,
        }
    }

    /// The least height that still shows every control and a line of payload.
    fn min_h(self) -> f32 {
        match self {
            Self::Ws => 60.0,
            Self::Sio => 158.0,
        }
    }
}

/// A section title in a compose area or side column ("Message", "Rooms").
pub(super) fn section_title(title: &'static str, cx: &impl gpui::AppContext) -> Div {
    div()
        .text_size(px(text::BODY))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::current(cx).colors.text_primary)
        .child(title)
}

/// The multi line payload editor, framed.
pub(super) fn payload_box(editor: &Entity<InputState>, cx: &impl gpui::AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .flex_1()
        .min_h(px(0.0))
        .bg(c.bg_primary)
        .border_1()
        .border_color(c.border_control)
        .overflow_hidden()
        .child(code_editor(editor))
}

/// A secondary button ("Add", "Join"), disabled while `enabled` is false.
/// Caller adds `.on_click()`.
pub(super) fn action_button(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    cx: &impl gpui::AppContext,
) -> Stateful<Div> {
    let kind = if enabled {
        ButtonKind::Secondary
    } else {
        ButtonKind::Disabled
    };
    button(id, kind, cx).child(label)
}

/// The primary send button with its keys; disabled, and borderless, while
/// `enabled` is false. Caller adds `.on_click()`.
pub(super) fn send_button(
    id: &'static str,
    label: &'static str,
    enabled: bool,
    cx: &impl gpui::AppContext,
) -> Stateful<Div> {
    let (kind, keys) = if enabled {
        (ButtonKind::Primary, KbdStyle::OnAccent)
    } else {
        (ButtonKind::Disabled, KbdStyle::Normal)
    };
    button(id, kind, cx)
        .pl(px(space::XL))
        .pr(px(space::SM))
        .gap(px(10.0))
        .font_weight(FontWeight::SEMIBOLD)
        .when(!enabled, |el| {
            el.border_color(theme::current(cx).colors.bg_elevated)
        })
        .tooltip(tooltip_text(shortcut_label(SEND_KEYS)))
        .child(label)
        .child(kbd(SEND_KEYS, keys, cx))
}

impl<E: WebSocketExecutor> RequestPanel<E> {
    /// The filter row over a message log, a search icon leading its text.
    pub(super) fn render_log_filter(
        &mut self,
        target: EditTarget,
        placeholder: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let editing = self.active_edit == Some(target);
        let selection = if editing {
            self.edit_selection.clone()
        } else {
            0..0
        };
        let text = self.get_edit_text(target).to_string();
        let field = self
            .render_edit_box(
                format!("field-{target:?}"),
                target,
                &text,
                placeholder,
                editing,
                selection,
                FILTER_FRAME,
                None,
                cx,
            )
            .flex_1()
            .child(
                div()
                    .absolute()
                    .left_0()
                    .top_0()
                    .bottom_0()
                    .pl(px(space::MD))
                    .flex()
                    .items_center()
                    .child(icon(ICON_SEARCH, ICON_SM, c.text_secondary)),
            );
        div()
            .flex_none()
            .h(px(FILTER_ROW_H))
            .px(px(space::XL))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(c.border)
            .child(field)
    }

    fn compose_h_mut(&mut self, which: Compose) -> &mut f32 {
        match which {
            Compose::Ws => &mut self.ws_compose_h,
            Compose::Sio => &mut self.sio_compose_h,
        }
    }

    /// `log` filling the space above the `compose` rows, which sit under a
    /// divider that drags their height.
    pub(super) fn compose_split(
        &mut self,
        id: &'static str,
        which: Compose,
        log: AnyElement,
        compose: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let c = theme::current(cx).colors;
        let height = *self.compose_h_mut(which);
        div()
            .id(SharedString::from(id))
            .size_full()
            .flex()
            .flex_col()
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if let Some((start_y, start_h)) = this.compose_drag {
                    let delta = f32::from(event.position.y) - start_y;
                    *this.compose_h_mut(which) =
                        (start_h - delta).clamp(which.min_h(), MAX_COMPOSE_H);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.compose_drag.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .child(log)
            .child(
                resize_handle(
                    SharedString::from(format!("{id}-divider")),
                    Axis::Vertical,
                    self.compose_drag.is_some(),
                    cx,
                )
                .debug_selector(move || format!("{id}-divider"))
                .border_t_1()
                .border_color(c.border)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.compose_drag =
                            Some((f32::from(event.position.y), *this.compose_h_mut(which)));
                        cx.notify();
                    }),
                ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(height))
                    .flex_none()
                    .flex()
                    .flex_col()
                    .gap(px(space::MD))
                    .pt(px(10.0))
                    .pb(px(space::LG))
                    .px(px(space::XL))
                    .overflow_hidden()
                    .children(compose),
            )
    }
}
