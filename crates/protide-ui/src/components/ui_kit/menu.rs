//! Menus and listboxes: one row height and one surface for every menu (D3).

use super::surface::popover_shadow;
use crate::theme::{self, sizes, text};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, AppContext, Div, ElementId, FontWeight, Hsla, MouseButton, MouseDownEvent,
    PlatformInput, Role, SharedString, Stateful, Window, anchored, deferred, div, point, px,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type Dismiss = Rc<dyn Fn(&mut Window, &mut App)>;

thread_local! {
    /// The dismiss of every `menu_popup` drawn in the current frame.
    static OPEN_POPUPS: RefCell<Vec<Dismiss>> = const { RefCell::new(Vec::new()) };
    /// Set while `pass_through` sends a right press on.
    static REPLAYING: Cell<bool> = const { Cell::new(false) };
}

/// Forget the popups of the last frame. The window root calls this first
/// in its render, before any popup of this frame is drawn.
pub fn begin_popup_frame() {
    OPEN_POPUPS.with_borrow_mut(Vec::clear);
}

/// How many popups the current frame drew.
#[cfg(test)]
pub(super) fn drawn_popups() -> usize {
    OPEN_POPUPS.with_borrow(Vec::len)
}

/// Close every open popup menu and listbox. Returns false when none was open.
fn dismiss_popups(window: &mut Window, cx: &mut App) -> bool {
    let open = OPEN_POPUPS.take();
    for dismiss in &open {
        dismiss(window, cx);
    }
    !open.is_empty()
}

/// Escape closes the open popups before anything else sees it. Key bindings
/// go to the focused element first, so a focused input would otherwise take
/// Escape for itself; with no popup open, Escape goes on as before.
pub fn close_popups_on_escape(cx: &mut App) {
    cx.intercept_keystrokes(|event, window, cx| {
        let key = &event.keystroke;
        if key.key == "escape" && !key.modifiers.modified() && dismiss_popups(window, cx) {
            cx.stop_propagation();
        }
    })
    .detach();
}

/// The floating surface of a menu or listbox. Caller positions it (anchored
/// to its button), sets `.w()` and adds rows. It occludes the mouse so a
/// click inside never reaches what lies under it. `role` is `Role::Menu`
/// around `menu_item`s and `Role::ListBox` around `listbox_option`s.
pub fn menu_surface(id: impl Into<ElementId>, role: Role, cx: &impl AppContext) -> Stateful<Div> {
    let c = theme::current(cx).colors;
    div()
        .id(id.into())
        .role(role)
        .occlude()
        .py(px(4.0))
        .flex()
        .flex_col()
        .bg(c.bg_elevated)
        .border_1()
        .border_color(c.border_control)
        .shadow(popover_shadow(&theme::current(cx)))
}

/// A 28px menu item, announced as a menu item named `label`. Caller adds an
/// optional 14px icon, the visible label, an optional `kbd(...).ml_auto()`
/// and `.on_click()`. For a destructive item set `.text_color(colors.error)`
/// and draw its icon in the same colour.
pub fn menu_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    cx: &impl AppContext,
) -> Stateful<Div> {
    let c = theme::current(cx).colors;
    div()
        .id(id.into())
        .role(Role::MenuItem)
        .aria_label(label)
        .h(px(sizes::MENU_ROW))
        .px(px(12.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_size(px(text::BODY))
        .text_color(c.text_primary)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(|s| s.bg(c.menu_hover))
}

/// A 1px rule between menu groups.
pub fn menu_separator(cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .h(px(1.0))
        .mx(px(6.0))
        .my(px(3.0))
        .bg(c.border_control)
}

/// A 32px listbox option. When `selected` a 6px square dot in `color` leads
/// it over a `color` tint; otherwise the dot's space stays empty so labels
/// line up. Screen readers hear an option named `label`, selected as
/// `selected`. Caller adds the visible label (in `color` for method lists)
/// and `.on_click()`.
pub fn listbox_option(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    selected: bool,
    color: Hsla,
    cx: &impl AppContext,
) -> Stateful<Div> {
    let c = theme::current(cx).colors;
    div()
        .id(id.into())
        .role(Role::ListBoxOption)
        .aria_label(label)
        .aria_selected(selected)
        .h(px(sizes::INPUT_MD))
        .mx(px(4.0))
        .px(px(12.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .text_size(px(text::BODY))
        .font_weight(FontWeight::MEDIUM)
        .text_color(if selected {
            c.text_primary
        } else {
            c.text_soft
        })
        .whitespace_nowrap()
        .cursor_pointer()
        .when(selected, |el| el.bg(color.opacity(0.1)))
        .when(!selected, |el| el.hover(|s| s.bg(c.menu_hover)))
        .child(
            div()
                .flex_none()
                .size(px(6.0))
                .when(selected, |el| el.bg(color)),
        )
}

/// Sends `event` again once the frame without the closed menu is drawn.
/// A press that lands on another open popup's layer is not sent a third
/// time, so a popup that will not close cannot loop.
fn pass_through(event: MouseDownEvent, window: &mut Window, cx: &mut App) {
    if REPLAYING.get() {
        return;
    }
    window.defer(cx, move |window, cx| {
        REPLAYING.set(true);
        window.draw(cx).clear(cx);
        window.dispatch_event(PlatformInput::MouseDown(event), cx);
        REPLAYING.set(false);
    });
}

/// Opens `menu` (a `menu_surface` the caller placed with `.absolute()`
/// offsets relative to its trigger's `relative()` wrapper) over everything,
/// above a transparent layer covering the window. A mouse down anywhere
/// outside the menu, the trigger included, calls `dismiss`. A left press goes
/// no further; a right press then reaches what lies under the closed menu,
/// so a right click elsewhere opens its own menu there, as native menus do.
/// Add the result with `.children(..)` to the trigger's wrapper.
pub fn menu_popup(
    window: &Window,
    menu: impl IntoElement,
    dismiss: impl Fn(&mut Window, &mut App) + 'static,
) -> [AnyElement; 2] {
    let dismiss: Dismiss = Rc::new(dismiss);
    OPEN_POPUPS.with_borrow_mut(|open| open.push(dismiss.clone()));
    let on_right = dismiss.clone();
    let size = window.viewport_size();
    let layer = div()
        .id("menu-dismiss-layer")
        .occlude()
        .w(size.width)
        .h(size.height)
        .on_mouse_down(MouseButton::Left, move |_, window, cx| dismiss(window, cx))
        .on_mouse_down(MouseButton::Right, move |event, window, cx| {
            on_right(window, cx);
            pass_through(event.clone(), window, cx);
        });
    [
        deferred(anchored().position(point(px(0.0), px(0.0))).child(layer))
            .with_priority(1)
            .into_any_element(),
        deferred(menu).with_priority(2).into_any_element(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Context, FocusHandle, KeyBinding, Render, TestAppContext};

    gpui::actions!(menu_test, [InputEscape]);

    /// A focused input that takes Escape for itself, beside a trigger
    /// whose menu is open while `open`.
    struct Trigger {
        open: bool,
        input_escapes: usize,
        input: FocusHandle,
    }

    impl Render for Trigger {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            begin_popup_frame();
            let this = cx.entity().downgrade();
            div()
                .relative()
                .child(
                    div()
                        .key_context("TestInput")
                        .track_focus(&self.input)
                        .on_action(cx.listener(|t, _: &InputEscape, _, _| t.input_escapes += 1)),
                )
                .when(self.open, |el| {
                    el.children(menu_popup(
                        window,
                        menu_surface("menu", Role::Menu, cx),
                        move |_, cx| {
                            this.update(cx, |t, cx| {
                                t.open = false;
                                cx.notify();
                            })
                            .ok();
                        },
                    ))
                })
        }
    }

    /// Escape closes an open popup even from a focused input that binds
    /// Escape itself; with none open the input gets Escape as before.
    #[gpui::test]
    fn escape_closes_the_open_popup_before_a_focused_input(cx: &mut TestAppContext) {
        crate::test_support::init_theme(cx);
        cx.update(|cx| {
            cx.bind_keys([KeyBinding::new("escape", InputEscape, Some("TestInput"))]);
            close_popups_on_escape(cx);
        });
        let (trigger, cx) = cx.add_window_view(|_, cx| Trigger {
            open: true,
            input_escapes: 0,
            input: cx.focus_handle(),
        });
        cx.update(|window, cx| window.focus(&trigger.read(cx).input.clone(), cx));
        cx.run_until_parked();

        cx.simulate_keystrokes("escape");
        assert!(!trigger.read_with(cx, |t, _| t.open), "the popup closed");
        assert_eq!(trigger.read_with(cx, |t, _| t.input_escapes), 0);

        cx.simulate_keystrokes("escape");
        assert_eq!(trigger.read_with(cx, |t, _| t.input_escapes), 1);
    }
}
