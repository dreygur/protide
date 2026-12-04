use super::MainWindow;
use crate::components::selection::{
    Scroller, SelectionHost, TextSelection, selectable, selection_root,
};
use crate::components::ui_kit::{AlertButtons, alert_shell, open_alert};
use crate::panels::{RequestPanel, TrustChoice};
use crate::theme;
use gpui::{
    App, Context, Entity, IntoElement, ParentElement, Render, ScrollHandle, SharedString, Styled,
    Window, div, prelude::*, px,
};
use std::rc::Rc;

const WARNING: &str = "This request runs a script you have not trusted. It may come from an \
    imported collection or a shared folder. Read it before running it.";
/// The tallest the script box grows before its script scrolls.
const SCRIPT_MAX_H: f32 = 320.0;
/// The script's one text surface.
const SCRIPT: usize = 0;

/// The scripts, read only and selectable, in a box that fits them up to
/// `SCRIPT_MAX_H` and scrolls past it.
pub(super) struct ScriptView {
    text: SharedString,
    selection: TextSelection,
    scroll: ScrollHandle,
}

impl ScriptView {
    pub(super) fn new(text: impl Into<SharedString>, cx: &mut Context<Self>) -> Self {
        Self {
            text: text.into(),
            selection: TextSelection::new(Some(SCRIPT), cx),
            scroll: ScrollHandle::new(),
        }
    }
}

impl SelectionHost for ScriptView {
    fn text_selection(&self) -> &TextSelection {
        &self.selection
    }

    fn text_selection_mut(&mut self) -> &mut TextSelection {
        &mut self.selection
    }

    fn scroller(&self, _surface: usize) -> Scroller {
        Scroller::Div(self.scroll.clone())
    }
}

impl Render for ScriptView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        selection_root(&self.selection, cx).w_full().child(
            div()
                .id("untrusted-script")
                .debug_selector(|| "untrusted-script".to_string())
                .w_full()
                .max_h(px(SCRIPT_MAX_H))
                .overflow_scroll()
                .track_scroll(&self.scroll)
                .px(px(8.0))
                .py(px(4.0))
                .bg(c.bg_secondary)
                .font_family(theme::MONO_FONT)
                .text_size(px(theme::CODE_FONT_SIZE))
                .line_height(px(20.0))
                .text_color(c.text_primary)
                .child(selectable(&self.selection, SCRIPT, self.text.clone(), cx)),
        )
    }
}

/// Open the trust alert over `view`. Only a click on Run and trust calls
/// `run`, which trusts and runs the held send. Enter, Escape and Cancel
/// call `drop`, which cancels it: running unread code is never a reflex.
/// After a click `drop` still answers the close, with nothing left to drop.
fn open_trust_alert(
    window: &mut Window,
    cx: &mut App,
    view: Entity<ScriptView>,
    run: impl Fn(&mut Window, &mut App) + 'static,
    drop: impl Fn(&mut Window, &mut App) -> bool + 'static,
) {
    let (run, drop) = (Rc::new(run), Rc::new(drop));
    open_alert(window, cx, move |alert, _, cx| {
        let run = run.clone();
        let buttons = AlertButtons::danger("Run and trust", move |w, cx| run(w, cx));
        let (ok, cancel) = (drop.clone(), drop.clone());
        alert_shell(alert, "Run untrusted script?", WARNING, buttons, cx)
            .width(640.0)
            .child(view.clone())
            .on_ok(move |window, cx| ok(window, cx))
            .on_cancel(move |window, cx| cancel(window, cx))
    });
}

impl MainWindow {
    /// Show the untrusted scripts of a send the request panel held back,
    /// with Run and trust / Cancel. Every other way of closing it, such as
    /// Enter or Escape, cancels the send just as Cancel does.
    pub(super) fn open_trust_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(scripts) = self.request_panel.update(cx, |p, _| p.trust_prompt()) else {
            return;
        };
        let view = cx.new(|cx| ScriptView::new(scripts.join("\n\n"), cx));
        let panel = self.request_panel.downgrade();
        let run = RequestPanel::trust_answer(panel.clone(), TrustChoice::Run);
        let drop = RequestPanel::trust_answer(panel, TrustChoice::Drop);
        open_trust_alert(window, cx, view, move |w, cx| _ = run(w, cx), drop);
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext, Modifiers, ParentElement, Pixels, TestAppContext, px};

    use super::ScriptView;
    use crate::components::ui_kit::{AlertButtons, alert_layer, alert_shell, open_alert};
    use crate::test_support::{bind_text_keys, init_theme, painted};

    fn box_height(cx: &mut TestAppContext, lines: usize) -> Pixels {
        init_theme(cx);
        let text = vec!["run();"; lines].join("\n");
        let (_, cx) = cx.add_window_view(|_, cx| ScriptView::new(text, cx));
        cx.run_until_parked();
        painted(cx, "untrusted-script".to_string()).size.height
    }

    // FIXED: the script box became a fixed 320px, where the plain text box
    // before it shrank to fit its script.
    #[gpui::test]
    async fn a_short_script_box_shrinks_to_fit(cx: &mut TestAppContext) {
        let height = box_height(cx, 2);
        assert!(height < px(100.0), "two lines fit in {height:?}");
    }

    struct Host;

    impl gpui::Render for Host {
        fn render(
            &mut self,
            window: &mut gpui::Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::Styled;
            gpui::div().size_full().children(alert_layer(window, cx))
        }
    }

    // FIXED: the script sat in a disabled input, drawn at half strength. As
    // selectable text it copies, and Escape clears a selection before it
    // cancels the alert.
    #[gpui::test]
    async fn the_script_copies_and_escape_clears_before_cancelling(cx: &mut TestAppContext) {
        cx.update(gpui_component::init);
        init_theme(cx);
        bind_text_keys(cx);
        let (_, cx) = cx.add_window_view(|_, _| Host);
        cx.update(|window, cx| {
            let view = cx.new(|cx| ScriptView::new("trust();", cx));
            open_alert(window, cx, move |alert, _, cx| {
                let buttons = AlertButtons::confirm("Run and trust");
                alert_shell(alert, "Run?", "", buttons, cx).child(view.clone())
            })
        });
        cx.run_until_parked();
        let script = painted(cx, "untrusted-script".to_string());
        cx.simulate_click(script.center(), Modifiers::none());
        cx.simulate_keystrokes("secondary-a secondary-c");
        let copied = cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(copied.as_deref(), Some("trust();"));

        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("alert").is_some(),
            "the selection went first"
        );
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(cx.debug_bounds("alert").is_none(), "then the alert");
    }

    // FIXED: Enter answered the trust alert's primary, so a reflex Enter
    // after Cmd+Enter trusted and ran a script the user never read. Enter
    // now cancels the held send; only a click on Run and trust runs it.
    #[gpui::test]
    async fn enter_never_trusts_a_script(cx: &mut TestAppContext) {
        use std::cell::Cell;
        use std::rc::Rc;

        cx.update(gpui_component::init);
        init_theme(cx);
        let (_, cx) = cx.add_window_view(|_, _| Host);
        let (runs, drops) = (Rc::new(Cell::new(0)), Rc::new(Cell::new(0)));
        let open = |cx: &mut gpui::VisualTestContext| {
            let (runs, drops) = (runs.clone(), drops.clone());
            cx.update(|window, cx| {
                let view = cx.new(|cx| ScriptView::new("trust();", cx));
                let run = move |_: &mut gpui::Window, _: &mut gpui::App| runs.set(runs.get() + 1);
                let drop = move |_: &mut gpui::Window, _: &mut gpui::App| {
                    drops.set(drops.get() + 1);
                    true
                };
                super::open_trust_alert(window, cx, view, run, drop);
            });
            cx.run_until_parked();
        };

        open(cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!((runs.get(), drops.get()), (0, 1), "Enter cancels");
        assert!(cx.debug_bounds("alert").is_none());

        open(cx);
        let ok = painted(cx, "alert-ok".to_string());
        cx.simulate_click(ok.center(), Modifiers::none());
        cx.run_until_parked();
        assert_eq!(runs.get(), 1, "a click runs");
        assert!(cx.debug_bounds("alert").is_none());
    }

    #[gpui::test]
    async fn a_long_script_box_stops_at_its_cap(cx: &mut TestAppContext) {
        let height = box_height(cx, 200);
        assert!(height <= px(320.0), "capped: {height:?}");
        assert!(height > px(280.0), "grown to the cap: {height:?}");
    }
}
