//! Dialog shells: the alert shell for `open_alert` and the framed shell
//! (header, body, footer) for Protide's own dialogs.

use super::alert::Alert;
use super::button::{ButtonKind, button};
use super::surface::dialog_shadow;
use crate::theme::{self, sizes, text};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, AppContext, Div, FontWeight, MouseButton, SharedString, Stateful, Window, div,
    px,
};
use gpui_component::dialog::{CancelDialog, ConfirmDialog};
use std::rc::Rc;

/// What a danger primary does when clicked.
type DangerRun = Rc<dyn Fn(&mut Window, &mut App)>;

/// The buttons of an alert, left to right: Cancel, the extras, then the
/// primary. Cancel runs the alert's `on_cancel` as Escape does. A primary
/// runs its `on_ok` as Enter does; either callback's return value decides
/// whether the alert closes. A danger primary never answers Enter: only its
/// click runs it, and Enter closes the alert untouched.
pub struct AlertButtons {
    cancel: bool,
    extra: Vec<AnyElement>,
    ok: SharedString,
    danger: Option<DangerRun>,
}

impl AlertButtons {
    /// The primary alone: a notice.
    pub fn ok(label: impl Into<SharedString>) -> Self {
        Self {
            cancel: false,
            extra: Vec::new(),
            ok: label.into(),
            danger: None,
        }
    }

    /// Cancel, then the primary.
    pub fn confirm(label: impl Into<SharedString>) -> Self {
        Self {
            cancel: true,
            ..Self::ok(label)
        }
    }

    /// Cancel, then a destructive primary that clicking runs as `run`. Never
    /// point the alert's `on_ok` at the action: Enter answers `on_ok`, and a
    /// click answers it too, after `run`.
    pub fn danger(
        label: impl Into<SharedString>,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            danger: Some(Rc::new(run)),
            ..Self::confirm(label)
        }
    }

    /// A button between Cancel and the primary, built with `alert_button`
    /// and carrying its own click handler.
    pub fn extra(mut self, button: impl IntoElement) -> Self {
        self.extra.push(button.into_any_element());
        self
    }
}

/// A labelled alert button, `DIALOG_BUTTON` tall as the boards draw it, that
/// screen readers hear as a button named `label`.
pub fn alert_button(
    id: &'static str,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    cx: &impl AppContext,
) -> Stateful<Div> {
    let label: SharedString = label.into();
    button(id, label.clone(), kind, cx)
        .h(px(sizes::DIALOG_BUTTON))
        .debug_selector(move || id.to_string())
        .child(label)
}

/// The footer row of `buttons`: right aligned, gap 8.
fn alert_footer(buttons: AlertButtons, cx: &impl AppContext) -> Div {
    let kind = match buttons.danger {
        Some(_) => ButtonKind::Danger,
        None => ButtonKind::Primary,
    };
    let danger = buttons.danger;
    div()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(8.0))
        .when(buttons.cancel, |row| {
            row.child(
                alert_button("alert-cancel", "Cancel", ButtonKind::Secondary, cx)
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(CancelDialog), cx)),
            )
        })
        .children(buttons.extra)
        .child(
            alert_button("alert-ok", buttons.ok, kind, cx).on_click(move |_, window, cx| {
                if let Some(run) = &danger {
                    run(window, cx);
                }
                window.dispatch_action(Box::new(ConfirmDialog), cx)
            }),
        )
}

/// One shell for every alert (D3): a 15px title, a 13px description and
/// the footer of `buttons`. Use inside `open_alert`; set `.on_ok(...)` /
/// `.on_cancel(...)` as needed.
pub fn alert_shell(
    mut alert: Alert,
    title: impl Into<SharedString>,
    description: impl Into<SharedString>,
    buttons: AlertButtons,
    cx: &impl AppContext,
) -> Alert {
    alert.title = title.into();
    alert.description = description.into();
    alert.footer = Some(alert_footer(buttons, cx).into_any_element());
    alert
}

/// The dimmed layer behind a framed dialog, centring it. Caller adds
/// `.on_mouse_down(MouseButton::Left, ...)` to close on a click outside.
pub fn modal_backdrop(cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .occlude()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(c.overlay)
}

/// The surface of a framed dialog `width` px wide. A click inside stays
/// inside, so the backdrop's close handler never sees it.
pub fn dialog_surface(width: f32, cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .w(px(width))
        .flex()
        .flex_col()
        .bg(c.bg_elevated)
        .border_1()
        .border_color(c.border_control)
        .shadow(dialog_shadow(&theme::current(cx)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// Header row: 14px title and a close control (an `icon_btn` with `ICON_CLOSE`).
pub fn dialog_header(
    title: impl Into<SharedString>,
    close: impl IntoElement,
    cx: &impl AppContext,
) -> Div {
    let c = theme::current(cx).colors;
    div()
        .flex_none()
        .px(px(20.0))
        .py(px(10.0))
        .flex()
        .items_center()
        .justify_between()
        .border_b_1()
        .border_color(c.border_control)
        .child(
            div()
                .text_size(px(text::DIALOG_TITLE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.text_primary)
                .child(title.into()),
        )
        .child(close)
}

/// Footer row: a top divider and right aligned buttons (or a hint) gap 8.
pub fn dialog_footer(cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .flex_none()
        .px(px(20.0))
        .py(px(10.0))
        .flex()
        .items_center()
        .justify_end()
        .gap(px(8.0))
        .border_t_1()
        .border_color(c.border_control)
}

#[cfg(test)]
mod tests {
    use super::super::alert::{alert_layer, open_alert};
    use super::*;
    use crate::test_support::{init_theme, painted};
    use gpui::{Context, Modifiers, Pixels, Render, TestAppContext};
    use std::cell::Cell;

    /// A window drawing only the alert layer, as the main window does last.
    struct Host;

    impl Render for Host {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().children(alert_layer(window, cx))
        }
    }

    /// Opens a Reset alert whose danger action counts in `ran`, and returns
    /// how often it ran and how often the alert's `on_ok` answered.
    fn open_reset(
        cx: &mut TestAppContext,
    ) -> (Rc<Cell<u32>>, Rc<Cell<u32>>, &mut gpui::VisualTestContext) {
        // Binds Enter and Escape in "Dialog" and keeps the focus traps.
        cx.update(gpui_component::init);
        init_theme(cx);
        let (ran, oks) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let (_, cx) = cx.add_window_view(|_, _| Host);
        let counts = (ran.clone(), oks.clone());
        cx.update(|window, cx| {
            open_alert(window, cx, move |alert, _, cx| {
                let (ran, oks) = (counts.0.clone(), counts.1.clone());
                let buttons = AlertButtons::danger("Reset", move |_, _| ran.set(ran.get() + 1));
                alert_shell(alert, "Reset?", "Peers drop out.", buttons, cx).on_ok(move |_, _| {
                    oks.set(oks.get() + 1);
                    true
                })
            })
        });
        cx.run_until_parked();
        (ran, oks, cx)
    }

    fn is_open(cx: &mut gpui::VisualTestContext) -> bool {
        cx.debug_bounds("alert").is_some()
    }

    #[gpui::test]
    async fn the_alert_action_sits_at_the_footer_right_edge(cx: &mut TestAppContext) {
        let (_, _, cx) = open_reset(cx);
        let cancel = painted(cx, "alert-cancel".to_string());
        let ok = painted(cx, "alert-ok".to_string());
        let alert = painted(cx, "alert".to_string());
        assert_eq!(
            ok.right(),
            alert.right() - px(21.0),
            "the action is rightmost"
        );
        assert_eq!(
            cancel.right() + px(8.0),
            ok.left(),
            "Cancel sits 8px left of it"
        );
        let tall = px(sizes::DIALOG_BUTTON);
        assert_eq!((cancel.size.height, ok.size.height), (tall, tall));
    }

    // FIXED: alerts sat a tenth of the way down the window, where the boards
    // centre them.
    #[gpui::test]
    async fn an_alert_is_centred_in_the_window(cx: &mut TestAppContext) {
        let (_, _, cx) = open_reset(cx);
        let alert = painted(cx, "alert".to_string());
        let view = cx.update(|window, _| window.viewport_size());
        let gap = |a: Pixels, b: Pixels| (a - b).abs() <= px(1.0);
        assert!(gap(alert.center().x, view.width / 2.0), "{alert:?}");
        assert!(gap(alert.center().y, view.height / 2.0), "{alert:?}");
    }

    #[gpui::test]
    async fn escape_closes_the_alert(cx: &mut TestAppContext) {
        let (ran, oks, cx) = open_reset(cx);
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!is_open(cx), "Escape cancelled the alert");
        assert_eq!((ran.get(), oks.get()), (0, 0));
    }

    // Enter must never run a destructive action (Reset sync group): it only
    // closes the alert, as it did before the shared alert buttons.
    #[gpui::test]
    async fn enter_never_fires_a_danger_action(cx: &mut TestAppContext) {
        let (ran, oks, cx) = open_reset(cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!((ran.get(), oks.get()), (0, 1), "Enter only answers ok");
        assert!(!is_open(cx), "and closes the alert");
    }

    #[gpui::test]
    async fn a_click_on_a_danger_action_runs_it(cx: &mut TestAppContext) {
        let (ran, _, cx) = open_reset(cx);
        let ok = painted(cx, "alert-ok".to_string());
        cx.simulate_click(ok.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(ran.get(), 1, "a click resets");
        assert!(!is_open(cx), "then closes");
    }

    #[gpui::test]
    async fn a_click_outside_leaves_the_alert_open(cx: &mut TestAppContext) {
        let (_, _, cx) = open_reset(cx);
        cx.simulate_click(gpui::point(px(5.0), px(400.0)), Modifiers::none());
        cx.run_until_parked();
        assert!(is_open(cx));
    }
}
