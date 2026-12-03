//! The wiring every view with selectable surfaces shares: the root element
//! that takes the keys and follows a drag anywhere in the window, and the
//! press each surface starts a selection with.

use std::time::Duration;

use gpui::{
    App, ClipboardItem, Context, DispatchPhase, Div, InteractiveElement, IntoElement, KeyDownEvent,
    Keystroke, ListState, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement,
    Pixels, Point, ScrollHandle, Styled, Task, Window, canvas, div, px,
};
use gpui_component::dialog::CancelDialog;
use gpui_component::input::Copy;

use super::engine::TextSelection;
use super::model::SelectableLines;
use crate::DismissOverlay;

/// How often a drag held past the edge scrolls: one frame.
const AUTOSCROLL_TICK: Duration = Duration::from_millis(16);

/// What a drag past a surface's edge scrolls.
pub(crate) enum Scroller {
    /// A scrolling div, or a uniform list's base handle.
    Div(ScrollHandle),
    List(ListState),
    /// Text that does not scroll, which a drag past its edge leaves still.
    None,
}

impl Scroller {
    /// How far `point` is past the viewport's top (negative) or bottom.
    fn past(&self, point: Point<Pixels>) -> Option<Pixels> {
        let viewport = match self {
            Scroller::Div(handle) => handle.bounds(),
            Scroller::List(list) => list.viewport_bounds(),
            Scroller::None => return None,
        };
        if point.y < viewport.top() {
            return Some(point.y - viewport.top());
        }
        (point.y > viewport.bottom()).then(|| point.y - viewport.bottom())
    }

    fn scroll(&self, by: Pixels) {
        match self {
            Scroller::Div(handle) => {
                let mut offset = handle.offset();
                offset.y = (offset.y - by).clamp(-handle.max_offset().y, px(0.0));
                handle.set_offset(offset);
            }
            Scroller::List(list) => list.scroll_by(by),
            Scroller::None => {}
        }
    }
}

/// A view whose surfaces select through one `TextSelection`. A surface is
/// a run of lines, such as one JSON tree, keyed by a number the view picks.
pub(crate) trait SelectionHost: Sized + 'static {
    fn text_selection(&self) -> &TextSelection;
    fn text_selection_mut(&mut self) -> &mut TextSelection;
    /// The lines of `surface`, while it exists: by default the plain text
    /// `selectable` painted as it.
    fn lines(&self, surface: usize) -> Option<Box<dyn SelectableLines + '_>> {
        self.text_selection().painted_lines(surface)
    }
    fn scroller(&self, surface: usize) -> Scroller;
    /// After a press or drag leaves something selected.
    fn on_selected(&mut self, _text: String, _cx: &mut Context<Self>) {}
}

/// What copying the host's selection yields, if it covers anything.
pub(crate) fn selection_text<V: SelectionHost>(host: &V) -> Option<String> {
    let sel = host.text_selection();
    sel.text(&*host.lines(sel.surface()?)?)
}

fn is_select_all(keystroke: &Keystroke) -> bool {
    let mods = keystroke.modifiers;
    keystroke.key == "a" && mods.secondary() && !mods.shift && !mods.alt
}

fn select_all<V: SelectionHost>(host: &mut V, cx: &mut Context<V>) {
    let all = host
        .text_selection()
        .surface()
        .and_then(|surface| TextSelection::all(surface, &*host.lines(surface)?));
    if let Some(all) = all {
        host.text_selection_mut().set(all);
        cx.notify();
    }
}

fn copy<V: SelectionHost>(host: &mut V, cx: &mut Context<V>) {
    match selection_text(host) {
        Some(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
        None => cx.propagate(),
    }
}

/// Escape: clears the selection, or with none goes on to what is around.
fn clear_first<V: SelectionHost>(host: &mut V, cx: &mut Context<V>) {
    if host.text_selection_mut().clear() {
        cx.notify();
    } else {
        cx.propagate();
    }
}

fn clear<V: SelectionHost>(host: &mut V, cx: &mut Context<V>) {
    if host.text_selection_mut().clear() {
        cx.notify();
    }
}

/// Moves the held selection's head under `point`.
fn extend<V: SelectionHost>(
    host: &mut V,
    surface: usize,
    point: Point<Pixels>,
    cx: &mut Context<V>,
) {
    let moved = host
        .lines(surface)
        .and_then(|lines| host.text_selection().dragged(point, &*lines));
    if let Some(moved) = moved {
        host.text_selection_mut().set(moved);
        cx.notify();
    }
}

/// One step toward the mouse held past the edge; says whether it still is.
fn tick<V: SelectionHost>(host: &mut V, cx: &mut Context<V>) -> bool {
    let sel = host.text_selection();
    let (Some(surface), Some((point, _))) = (sel.pending_surface(), &sel.autoscroll) else {
        return false;
    };
    let point = *point;
    let scroller = host.scroller(surface);
    let Some(past) = scroller.past(point) else {
        host.text_selection_mut().autoscroll = None;
        return false;
    };
    scroller.scroll(past);
    extend(host, surface, point, cx);
    cx.notify();
    true
}

/// A mouse held still sends no moves, so a timer keeps the scroll going
/// until the drag ends or comes back inside.
fn autoscroll<V: SelectionHost>(cx: &mut Context<V>) -> Task<()> {
    cx.spawn(async move |host, cx| {
        loop {
            cx.background_executor().timer(AUTOSCROLL_TICK).await;
            if !matches!(host.update(cx, tick), Ok(true)) {
                break;
            }
        }
    })
}

fn drag<V: SelectionHost>(host: &mut V, point: Point<Pixels>, cx: &mut Context<V>) {
    let Some(surface) = host.text_selection().pending_surface() else {
        return;
    };
    extend(host, surface, point, cx);

    let scroller = host.scroller(surface);
    let Some(past) = scroller.past(point) else {
        host.text_selection_mut().autoscroll = None;
        return;
    };
    // Once the timer runs, moves only aim it: scrolling on them too would
    // double the speed where the platform repeats a held drag (macOS).
    if let Some((held, _)) = &mut host.text_selection_mut().autoscroll {
        *held = point;
        return;
    }
    scroller.scroll(past);
    cx.notify();
    let timer = autoscroll(cx);
    host.text_selection_mut().autoscroll = Some((point, timer));
}

fn release<V: SelectionHost>(host: &mut V, cx: &mut Context<V>) {
    host.text_selection_mut().autoscroll = None;
    if !host.text_selection_mut().release() {
        return;
    }
    if let Some(text) = selection_text(host) {
        host.on_selected(text, cx);
    }
    cx.notify();
}

/// Drops last frame's layouts before any line paints, then listens to the
/// whole window so a drag keeps going outside the surface.
fn drag_tracker<V: SelectionHost>(sel: &TextSelection, cx: &Context<V>) -> impl IntoElement {
    let layouts = sel.layouts.clone();
    let weak = cx.weak_entity();
    canvas(
        move |_, _, _| layouts.borrow_mut().clear(),
        move |_, _, window, _| {
            let host = weak.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx: &mut App| {
                if phase == DispatchPhase::Bubble && event.pressed_button == Some(MouseButton::Left)
                {
                    host.update(cx, |host, cx| drag(host, event.position, cx))
                        .ok();
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx: &mut App| {
                if phase == DispatchPhase::Capture && event.button == MouseButton::Left {
                    weak.update(cx, |host, cx| release(host, cx)).ok();
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// The element a host's surfaces sit in. A plain left press anywhere in it
/// clears the selection before a surface's press starts another, and a
/// press outside it clears it too.
pub(crate) fn selection_root<V: SelectionHost>(sel: &TextSelection, cx: &Context<V>) -> Div {
    div()
        .track_focus(&sel.focus)
        .on_action(cx.listener(|host, _: &Copy, _, cx| copy(host, cx)))
        .on_action(cx.listener(|host: &mut V, _: &DismissOverlay, _, cx| clear_first(host, cx)))
        // In an alert Escape is the alert's Cancel: a selection goes first.
        .on_action(cx.listener(|host: &mut V, _: &CancelDialog, _, cx| clear_first(host, cx)))
        // Only while the selection holds focus: an input inside the root
        // takes Cmd+A for its own text.
        .on_key_down(cx.listener(|host, event: &KeyDownEvent, window, cx| {
            if is_select_all(&event.keystroke) && host.text_selection().focus.is_focused(window) {
                select_all(host, cx);
                cx.stop_propagation();
            }
        }))
        .capture_any_mouse_down(cx.listener(|host, event: &MouseDownEvent, _, cx| {
            if event.button == MouseButton::Left && !event.modifiers.shift {
                clear(host, cx);
            }
        }))
        .on_mouse_down_out(cx.listener(|host, _, _, cx| clear(host, cx)))
        .child(drag_tracker(sel, cx))
}

/// The left press handler for `surface`.
pub(crate) fn on_press<V: SelectionHost>(
    surface: usize,
    cx: &Context<V>,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |host, event: &MouseDownEvent, window, cx| {
        let pressed = host
            .lines(surface)
            .and_then(|lines| host.text_selection().pressed(surface, event, &*lines));
        let Some(pressed) = pressed else {
            return;
        };
        host.text_selection_mut().set(pressed);
        window.focus(&host.text_selection().focus, cx);
        cx.notify();
    })
}
