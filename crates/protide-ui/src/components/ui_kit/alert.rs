//! Alerts drawn on Protide's own centred shell: `open_alert` queues one,
//! the window root draws `alert_layer`, and `close_alert` takes the top one
//! away, handing focus back to what held it before.

use super::dialog::{dialog_surface, modal_backdrop};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, FocusHandle, FontWeight, Global, MouseButton, SharedString, WeakFocusHandle,
    Window, WindowControlArea, div, px,
};
use gpui_component::FocusTrapElement;
use gpui_component::dialog::{CancelDialog, ConfirmDialog};
use std::rc::Rc;

/// Width of an alert unless it sets its own.
pub(super) const ALERT_WIDTH: f32 = 420.0;

/// An `on_ok` or `on_cancel`: true closes the alert.
type Answer = Rc<dyn Fn(&mut Window, &mut App) -> bool>;
type Build = Rc<dyn Fn(Alert, &mut Window, &mut App) -> Alert>;

/// One alert, rebuilt every frame by its `open_alert` builder. Fill it with
/// `alert_shell`, then `.on_ok`, `.on_cancel`, `.width` and children.
pub struct Alert {
    pub(super) title: SharedString,
    pub(super) description: SharedString,
    pub(super) footer: Option<AnyElement>,
    width: f32,
    children: Vec<AnyElement>,
    on_ok: Answer,
    on_cancel: Answer,
}

impl Alert {
    fn new() -> Self {
        Self {
            title: SharedString::default(),
            description: SharedString::default(),
            footer: None,
            width: ALERT_WIDTH,
            children: Vec::new(),
            on_ok: Rc::new(|_, _| true),
            on_cancel: Rc::new(|_, _| true),
        }
    }

    /// Runs on Enter and on the primary; true closes the alert.
    pub fn on_ok(mut self, f: impl Fn(&mut Window, &mut App) -> bool + 'static) -> Self {
        self.on_ok = Rc::new(f);
        self
    }

    /// Runs on Escape and on Cancel; true closes the alert.
    pub fn on_cancel(mut self, f: impl Fn(&mut Window, &mut App) -> bool + 'static) -> Self {
        self.on_cancel = Rc::new(f);
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }
}

impl ParentElement for Alert {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

struct OpenAlert {
    build: Build,
    focus: FocusHandle,
    restore: Option<WeakFocusHandle>,
}

/// The open alerts, bottom first.
#[derive(Default)]
struct Alerts(Vec<OpenAlert>);

impl Global for Alerts {}

/// Open an alert over the window and focus it, so Enter and Escape reach it.
pub fn open_alert(
    window: &mut Window,
    cx: &mut App,
    build: impl Fn(Alert, &mut Window, &mut App) -> Alert + 'static,
) {
    let restore = window.focused(cx).map(|f| f.downgrade());
    let focus = cx.focus_handle();
    window.focus(&focus, cx);
    let alert = OpenAlert {
        build: Rc::new(build),
        focus,
        restore,
    };
    cx.default_global::<Alerts>().0.push(alert);
    window.refresh();
}

/// Close the top alert and give focus back to what held it before.
pub fn close_alert(window: &mut Window, cx: &mut App) {
    let Some(alert) = cx.default_global::<Alerts>().0.pop() else {
        return;
    };
    if let Some(focus) = alert.restore.and_then(|f| f.upgrade()) {
        window.focus(&focus, cx);
    }
    window.refresh();
}

/// Run `answer`; when it says so, close the alert.
fn answer(run: &Answer, window: &mut Window, cx: &mut App) {
    if run(window, cx) {
        close_alert(window, cx);
    }
}

/// Every open alert, centred on a dimmed layer over the window. A click
/// outside closes nothing; the layer still drags the window.
pub fn alert_layer(window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let open: Vec<(Build, FocusHandle)> = cx
        .try_global::<Alerts>()
        .map(|a| a.0.iter().map(|o| (o.build.clone(), o.focus.clone())))
        .into_iter()
        .flatten()
        .collect();
    let c = crate::theme::current(cx).colors;
    open.into_iter()
        .enumerate()
        .map(|(ix, (build, focus))| {
            let alert = build(Alert::new(), window, cx);
            let (ok, cancel) = (alert.on_ok.clone(), alert.on_cancel.clone());
            let head = div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .text_size(px(crate::theme::text::ALERT_TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(c.text_primary)
                        .child(alert.title),
                )
                .child(
                    div()
                        .text_size(px(crate::theme::text::EMPHASIS))
                        .line_height(px(20.0))
                        .text_color(c.text_soft)
                        .child(alert.description),
                );
            let surface = dialog_surface(alert.width, cx)
                .id(("alert", ix))
                .debug_selector(|| "alert".to_string())
                .track_focus(&focus)
                .focus_trap(format!("alert-{ix}"), &focus)
                .key_context("Dialog")
                .on_action(move |_: &ConfirmDialog, window, cx| answer(&ok, window, cx))
                .on_action(move |_: &CancelDialog, window, cx| answer(&cancel, window, cx))
                .p(px(20.0))
                .gap(px(16.0))
                .child(head)
                .children(alert.children)
                .children(alert.footer);
            modal_backdrop(cx)
                .id(("alert-layer", ix))
                .window_control_area(WindowControlArea::Drag)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(surface)
                .into_any_element()
        })
        .collect()
}
