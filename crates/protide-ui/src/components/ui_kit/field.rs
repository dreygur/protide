//! Text field frames and select triggers.

use super::surface::focus_ring;
use crate::components::icons::{ICON_CHEVRON_DOWN, ICON_CHEVRON_UP, ICON_SM, icon};
use crate::theme::{self, Colors, sizes, text};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, AppContext, Div, ElementId, Entity, Focusable, Refineable, RenderOnce, Role,
    SharedString, Stateful, StyleRefinement, Svg, Window, div, px,
};
use gpui_component::input::{Input, InputState};

/// A `field` around an `Input` over `state` that works out its own focus at
/// paint time, for renderers that have no `Window` to ask. Size it like a
/// `Div` (`.w()`, `.h()`, `.font_family()`).
#[derive(IntoElement)]
pub struct InputField {
    state: Entity<InputState>,
    label: SharedString,
    style: StyleRefinement,
}

/// An `InputField` over `state`, an `input_group` named `label`.
pub fn input_field(state: &Entity<InputState>, label: impl Into<SharedString>) -> InputField {
    InputField {
        state: state.clone(),
        label: label.into(),
        style: StyleRefinement::default(),
    }
}

impl Styled for InputField {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for InputField {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focused = self.state.read(cx).focus_handle(cx).is_focused(window);
        // The Input sets its own 14px text, so hand it the frame's size.
        let size = self.style.text.font_size.unwrap_or(px(text::BODY).into());
        let id = ElementId::View(self.state.entity_id());
        let mut frame = input_group(field(focused, cx), id, self.label);
        frame.style().refine(&self.style);
        frame.child(
            Input::new(&self.state)
                .appearance(false)
                .p_0()
                .size_full()
                .text_size(size),
        )
    }
}

/// `frame`, the box around a text `Input`, as a group named `label`: the
/// `Input` names nothing itself, so screen readers announce the group as
/// focus enters the field.
pub fn input_group(
    frame: Div,
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
) -> Stateful<Div> {
    frame.id(id).role(Role::Group).aria_label(label)
}

/// The frame of a 28px text field: put an `Input` with `.appearance(false)`
/// inside. Focused, it takes the accent border and the 3px ring. Use `.h()`
/// for 32 on the URL row.
pub fn field(focused: bool, cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .h(px(sizes::INPUT_SM))
        .px(px(8.0))
        .flex()
        .items_center()
        .text_size(px(text::BODY))
        .bg(c.bg_tertiary)
        .border_1()
        .border_color(c.border_control)
        .when(focused, |el| {
            el.border_color(c.focus_ring)
                .shadow(focus_ring(c.focus_ring))
        })
}

fn chevron(open: bool, c: &Colors) -> Svg {
    if open {
        icon(ICON_CHEVRON_UP, ICON_SM, c.accent)
    } else {
        icon(ICON_CHEVRON_DOWN, ICON_SM, c.text_secondary)
    }
}

fn trigger(
    id: ElementId,
    name: SharedString,
    content: AnyElement,
    open: bool,
    c: &Colors,
) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::ComboBox)
        .aria_label(name)
        .aria_expanded(open)
        .flex_none()
        .h(px(sizes::INPUT_SM))
        .flex()
        .items_center()
        .gap(px(6.0))
        .text_size(px(text::BODY))
        .whitespace_nowrap()
        .cursor_pointer()
        .child(content)
        .child(chevron(open, c).flex_none().ml_auto())
}

/// A 28px select showing `content` and a chevron; while `open` it takes the
/// accent border and the chevron points up. Screen readers hear a combo box
/// named `name`, expanded while `open`. Caller adds `.on_click()` and `.w()`,
/// and draws the listbox (see `menu_surface`, `listbox_option`).
pub fn select_trigger(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    content: impl IntoElement,
    open: bool,
    cx: &impl AppContext,
) -> Stateful<Div> {
    let c = theme::current(cx).colors;
    trigger(id.into(), name.into(), content.into_any_element(), open, &c)
        .pl(px(10.0))
        .pr(px(8.0))
        .bg(c.bg_tertiary)
        .border_1()
        .border_color(if open { c.accent } else { c.border_control })
        .text_color(c.text_primary)
}

/// A 24px select with no frame, for pickers inside a bar ("JSON", "Pretty").
/// While `open` it takes the raised fill and a border, as the boards show.
/// Named and expanded for screen readers as `select_trigger` is.
pub fn ghost_select(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    content: impl IntoElement,
    open: bool,
    cx: &impl AppContext,
) -> Stateful<Div> {
    let c = theme::current(cx).colors;
    trigger(id.into(), name.into(), content.into_any_element(), open, &c)
        .h(px(sizes::INPUT_XS))
        .px(px(8.0))
        .border_1()
        .border_color(if open {
            c.border_control
        } else {
            gpui::transparent_black()
        })
        .when(open, |el| el.bg(c.bg_elevated))
        .text_color(if open {
            c.text_primary
        } else {
            c.text_secondary
        })
        .hover(|s| s.bg(c.hover).text_color(c.text_primary))
}
