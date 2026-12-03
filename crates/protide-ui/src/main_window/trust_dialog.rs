use super::MainWindow;
use crate::components::read_only_input;
use crate::theme;
use gpui::{
    App, Context, Div, Entity, ParentElement, Stateful, Styled, Window, div, prelude::*, px,
};
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::dialog::DialogFooter;
use gpui_component::input::InputState;
use gpui_component::{Size, WindowExt};

const WARNING: &str = "This request runs a script you have not trusted. It may come from an \
    imported collection or a shared folder. Read it before running it.";
/// The tallest the script box grows before its script scrolls.
const SCRIPT_MAX_H: f32 = 320.0;
const SCRIPT_PAD: f32 = 8.0;
/// The line height gpui_component's `Input` sets, in rems; the constant is
/// private there.
const INPUT_LINE_REMS: f32 = 1.25;

/// How many lines fit in the script box at its tallest.
fn script_rows(window: &Window) -> usize {
    let chrome = 2.0 * (SCRIPT_PAD + f32::from(Size::default().input_py()));
    let line = f32::from(window.rem_size()) * INPUT_LINE_REMS;
    ((SCRIPT_MAX_H - chrome) / line).floor().max(1.0) as usize
}

/// The script, read only. Auto grow rather than code editor mode, since
/// only auto grow fits its height to the text. `set_value` rather than
/// `default_value`, which leaves the row count at its minimum.
fn script_viewer(text: String, window: &mut Window, cx: &mut Context<InputState>) -> InputState {
    let mut state = InputState::new(window, cx).auto_grow(1, script_rows(window));
    state.set_value(text, window, cx);
    state
}

/// The box holding the script, which `viewer` shows read only.
fn script_box(viewer: &Entity<InputState>, cx: &App) -> Stateful<Div> {
    div()
        .id("untrusted-script")
        .debug_selector(|| "untrusted-script".to_string())
        .w_full()
        .p(px(SCRIPT_PAD))
        .rounded_md()
        .bg(theme::current(cx).colors.bg_secondary)
        .child(read_only_input(viewer))
}

impl MainWindow {
    /// Show the untrusted scripts of a send the request panel held back,
    /// with Run and trust / Cancel. Every other way of closing it, such as
    /// Escape, cancels the send just as Cancel does.
    pub(super) fn open_trust_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(scripts) = self.request_panel.update(cx, |p, _| p.trust_prompt()) else {
            return;
        };
        let text = scripts.join("\n\n");
        let viewer = cx.new(|cx| script_viewer(text, window, cx));
        let panel = self.request_panel.downgrade();
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let (run, weak) = (panel.clone(), panel.clone());
            let cancel = move |cx: &mut App| {
                weak.update(cx, |p, cx| p.resolve_trust(false, cx)).ok();
            };
            let on_close = cancel.clone();
            alert
                .on_close(move |_, _, cx| on_close(cx))
                .width(px(640.0))
                .title("Run untrusted script?")
                .description(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(WARNING)
                        .child(script_box(&viewer, cx)),
                )
                .footer(
                    DialogFooter::new()
                        .child(Button::new("trust-cancel").label("Cancel").on_click(
                            move |_, window, cx| {
                                cancel(cx);
                                window.close_dialog(cx);
                            },
                        ))
                        .child(
                            Button::new("trust-run")
                                .label("Run and trust")
                                .primary()
                                .on_click(move |_, window, cx| {
                                    run.update(cx, |p, cx| p.resolve_trust(true, cx)).ok();
                                    window.close_dialog(cx);
                                }),
                        ),
                )
        });
    }
}

#[cfg(test)]
mod tests {
    use gpui::{
        AppContext, Context, Entity, IntoElement, ParentElement, Pixels, Render, Styled,
        TestAppContext, Window, div, px,
    };
    use gpui_component::input::InputState;

    use super::script_box;
    use crate::test_support::{init_theme, painted};

    struct MockDialog(Entity<InputState>);

    impl Render for MockDialog {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().w(px(640.0)).child(script_box(&self.0, cx))
        }
    }

    fn box_height(cx: &mut TestAppContext, lines: usize) -> Pixels {
        init_theme(cx);
        let text = vec!["run();"; lines].join("\n");
        let (_, cx) = cx.add_window_view(|window, cx| {
            MockDialog(cx.new(|cx| super::script_viewer(text, window, cx)))
        });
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

    #[gpui::test]
    async fn a_long_script_box_stops_at_its_cap(cx: &mut TestAppContext) {
        let height = box_height(cx, 200);
        assert!(height <= px(320.0), "capped: {height:?}");
        assert!(height > px(280.0), "grown to the cap: {height:?}");
    }
}
