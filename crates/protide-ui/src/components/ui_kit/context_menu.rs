//! A right click menu on any element: the shared menu (D3), closed like
//! every `menu_popup` (outside press, Escape; a right click elsewhere
//! reopens it there), walked with Up, Down and Enter.

use super::menu::{menu_item, menu_popup, menu_surface};
use crate::components::icons::{ICON_MD, icon};
use crate::theme;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Div, Element, ElementId, FocusHandle, GlobalElementId,
    Hitbox, HitboxBehavior, InspectorElementId, KeyDownEvent, LayoutId, MouseButton,
    MouseDownEvent, Pixels, Point, Role, SharedString, Stateful, Window, anchored, px,
};
use std::{cell::RefCell, rc::Rc};

/// The menu's width (WebSocket.dc.html `.cmenu`).
const MENU_W: f32 = 180.0;

type Run = Rc<dyn Fn(&mut Window, &mut App)>;
/// Reads a menu's items when it opens.
type Items = Rc<dyn Fn(&App) -> Vec<MenuAction>>;

/// One item of a context menu: an optional 14px icon, a label, and what it
/// does. Its debug selector is `menu-item-{label}`.
#[derive(Clone)]
pub struct MenuAction {
    label: SharedString,
    icon: Option<&'static str>,
    run: Run,
}

/// An item that runs `run`.
pub fn menu_action(
    label: impl Into<SharedString>,
    icon: Option<&'static str>,
    run: impl Fn(&mut Window, &mut App) + 'static,
) -> MenuAction {
    MenuAction {
        label: label.into(),
        icon,
        run: Rc::new(run),
    }
}

/// An item that copies `text`.
pub fn copy_action(label: impl Into<SharedString>, text: String) -> MenuAction {
    menu_action(label, None, move |_, cx| {
        cx.write_to_clipboard(ClipboardItem::new_string(text.clone()))
    })
}

/// An open menu: where it opened, its items, the item the keyboard points
/// at, and the focus to give back when it closes.
struct Open {
    at: Point<Pixels>,
    items: Vec<MenuAction>,
    highlighted: Option<usize>,
    focus: FocusHandle,
    restore: Option<FocusHandle>,
}

/// Kept across frames by the element's id.
type State = Rc<RefCell<Option<Open>>>;

/// `el` with a right click menu of the `items` it reads when it opens.
/// With no items no menu opens, and the right click goes on to what is
/// under `el`; a menu nested inside `el` answers before it.
pub fn with_context_menu(
    el: Stateful<Div>,
    items: impl Fn(&App) -> Vec<MenuAction> + 'static,
) -> ContextMenu {
    ContextMenu {
        id: Element::id(&el),
        el: Some(el),
        items: Rc::new(items),
        first: false,
    }
}

/// `with_context_menu` of (label, text) items, each copying its text.
pub fn with_copy_menu(
    el: Stateful<Div>,
    items: impl Fn(&App) -> Vec<(String, String)> + 'static,
) -> ContextMenu {
    with_context_menu(el, move |cx| {
        items(cx)
            .into_iter()
            .map(|(label, text)| copy_action(label, text))
            .collect()
    })
}

/// The element `with_context_menu` returns: `el` with its right click menu.
pub struct ContextMenu {
    /// `el`'s id, so sibling menus each keep a state of their own.
    id: Option<ElementId>,
    el: Option<Stateful<Div>>,
    items: Items,
    first: bool,
}

impl ContextMenu {
    /// Open before anything inside `el` sees the right press, in place of
    /// a menu of its own, such as an input's.
    pub fn first(mut self) -> Self {
        self.first = true;
        self
    }
}

fn state(id: Option<&GlobalElementId>, window: &mut Window) -> State {
    window.with_optional_element_state::<State, _>(id, |state, _| {
        let state = state.flatten().unwrap_or_default();
        (state.clone(), Some(state))
    })
}

/// Shuts the menu and gives focus back to what held it.
fn close(state: &State, window: &mut Window, cx: &mut App) {
    let open = state.borrow_mut().take();
    if let Some(restore) = open.and_then(|open| open.restore) {
        window.focus(&restore, cx);
    }
    window.refresh();
}

fn choose(state: &State, run: Run, window: &mut Window, cx: &mut App) {
    close(state, window, cx);
    run(window, cx);
}

/// Up and Down move the highlight, wrapping; Enter runs its item.
fn on_key(state: &State, event: &KeyDownEvent, window: &mut Window, cx: &mut App) {
    let mut guard = state.borrow_mut();
    let Some(open) = guard.as_mut() else {
        return;
    };
    let n = open.items.len();
    match event.keystroke.key.as_str() {
        "down" => open.highlighted = Some(open.highlighted.map_or(0, |i| (i + 1) % n)),
        "up" => open.highlighted = Some(open.highlighted.map_or(n - 1, |i| (i + n - 1) % n)),
        "enter" => {
            let Some(run) = open.highlighted.map(|i| open.items[i].run.clone()) else {
                return;
            };
            drop(guard);
            cx.stop_propagation();
            return choose(state, run, window, cx);
        }
        _ => return,
    }
    cx.stop_propagation();
    window.refresh();
}

/// The open menu at the press that opened it, over `menu_popup`'s layer.
fn popup(state: &State, window: &Window, cx: &App) -> Option<[AnyElement; 2]> {
    let open = state.borrow();
    let open = open.as_ref()?;
    let c = theme::current(cx).colors;
    let items = open.items.iter().enumerate().map(|(i, item)| {
        let (state, run) = (state.clone(), item.run.clone());
        let label = item.label.clone();
        menu_item(("context-menu-item", i), item.label.clone(), cx)
            .debug_selector(move || format!("menu-item-{label}"))
            .when(open.highlighted == Some(i), |el| el.bg(c.menu_hover))
            .when_some(item.icon, |el, path| {
                el.child(icon(path, ICON_MD, c.text_secondary))
            })
            .child(item.label.clone())
            .on_click(move |_, window, cx| choose(&state, run.clone(), window, cx))
    });
    let keys = state.clone();
    let menu = anchored()
        .position(open.at)
        .snap_to_window_with_margin(px(8.0))
        .child(
            menu_surface("context-menu", Role::Menu, cx)
                .w(px(MENU_W))
                .track_focus(&open.focus)
                .on_key_down(move |event, window, cx| on_key(&keys, event, window, cx))
                .children(items),
        );
    let state = state.clone();
    Some(menu_popup(window, menu, move |window, cx| {
        close(&state, window, cx)
    }))
}

impl IntoElement for ContextMenu {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for ContextMenu {
    type RequestLayoutState = AnyElement;
    type PrepaintState = Hitbox;

    fn id(&self) -> Option<ElementId> {
        self.id.clone()
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, AnyElement) {
        let popup = popup(&state(id, window), window, cx);
        let mut el = self
            .el
            .take()
            .expect("laid out once")
            .children(popup.into_iter().flatten())
            .into_any_element();
        (el.request_layout(window, cx), el)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        el: &mut AnyElement,
        window: &mut Window,
        cx: &mut App,
    ) -> Hitbox {
        el.prepaint(window, cx);
        window.insert_hitbox(bounds, HitboxBehavior::Normal)
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        el: &mut AnyElement,
        hitbox: &mut Hitbox,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (state, items, hitbox) = (state(id, window), self.items.clone(), hitbox.clone());
        let first = self.first;
        // Before the child paints, so a menu nested inside answers first,
        // unless this one goes `first`, on the way in.
        window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
            let ours = if first {
                phase.capture()
            } else {
                phase.bubble()
            };
            if !ours || event.button != MouseButton::Right || !hitbox.is_hovered(window) {
                return;
            }
            let items = items(cx);
            if items.is_empty() {
                return;
            }
            let focus = cx.focus_handle();
            let restore = window.focused(cx);
            window.focus(&focus, cx);
            *state.borrow_mut() = Some(Open {
                at: event.position,
                items,
                highlighted: None,
                focus,
                restore,
            });
            cx.stop_propagation();
            window.refresh();
        });
        el.paint(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{copy_from_menu, menu_has};
    use crate::theme::sizes;
    use gpui::{Context, Modifiers, Render, TestAppContext, div};

    struct Host;

    impl Render for Host {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let target = |id: &'static str, text: &'static str| {
                with_copy_menu(
                    div()
                        .id(id)
                        .debug_selector(move || id.into())
                        .size(px(100.0))
                        .child("x"),
                    move |_| vec![("Copy".into(), text.into())],
                )
            };
            div()
                .size_full()
                .flex()
                // Past the menu `a` opens, so a press on `b` meets the layer.
                .gap(px(MENU_W))
                .child(target("a", "first"))
                .child(target("b", "second"))
        }
    }

    /// Rows side by side, as a log or a tree draws them.
    struct Rows;

    impl Render for Rows {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            super::super::menu::begin_popup_frame();
            div()
                .size_full()
                .flex()
                .flex_col()
                .children((0..3usize).map(|row| {
                    with_copy_menu(
                        div()
                            .id(("row", row))
                            .debug_selector(move || format!("row-{row}"))
                            .h(px(20.0))
                            .w_full()
                            .child("x"),
                        move |_| vec![("Copy".into(), row.to_string())],
                    )
                }))
        }
    }

    // FIXED: every menu took the id "context-menu-host", so sibling rows
    // shared one state and a right click on one drew a menu in every row.
    #[gpui::test]
    fn a_right_click_on_one_row_opens_one_menu(cx: &mut TestAppContext) {
        crate::test_support::init_theme(cx);
        let (_, cx) = cx.add_window_view(|_, _| Rows);
        cx.run_until_parked();
        let row = cx.debug_bounds("row-1").expect("row 1 painted");
        cx.simulate_mouse_down(row.center(), MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(super::super::menu::drawn_popups(), 1);
        assert_eq!(copy_from_menu(cx, "Copy").as_deref(), Some("1"));
    }

    /// A right click opens the shared 28px menu; its item copies and closes
    /// it. A right click elsewhere while it is open opens the menu there.
    #[gpui::test]
    fn a_right_click_opens_the_shared_menu_and_reopens_elsewhere(cx: &mut TestAppContext) {
        crate::test_support::init_theme(cx);
        let (_, cx) = cx.add_window_view(|_, _| Host);
        cx.run_until_parked();
        let (a, b) = (
            cx.debug_bounds("a").expect("a painted"),
            cx.debug_bounds("b").expect("b painted"),
        );
        cx.simulate_mouse_down(a.center(), MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        let item = cx.debug_bounds("menu-item-Copy").expect("the menu opened");
        assert_eq!(item.size.height, px(sizes::MENU_ROW));

        cx.simulate_mouse_down(b.center(), MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(copy_from_menu(cx, "Copy").as_deref(), Some("second"));
        assert!(!menu_has(cx, "Copy"), "it closed");
    }
}
