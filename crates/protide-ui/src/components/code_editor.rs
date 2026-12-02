//! A `code_input` that pairs brackets and quotes and formats JSON.
//!
//! gpui-component's editor has neither, and its `Input` element takes no
//! listeners, so a wrapping div intercepts input first: keystrokes and the
//! `Backspace` / `Enter` actions in the capture phase, before `InputState`
//! sees them.

use std::ops::Range;

use gpui::{App, Div, Entity, KeyDownEvent, Window, div, prelude::*};
use gpui_component::input::{Backspace, Enter, InputState};

use super::auto_pair::{self, Edit};
use super::code_input;
use super::edit_keys::typed_text;

gpui::actions!(code_editor, [FormatCode]);

fn single_char(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let c = chars.next()?;
    chars.next().is_none().then_some(c)
}

/// Runs `plan` on the editor's text and selection, and when it yields an
/// edit, applies it and swallows the input that asked for it.
fn edit(
    state: &Entity<InputState>,
    window: &mut Window,
    cx: &mut App,
    plan: impl FnOnce(&str, Range<usize>) -> Option<Edit>,
) {
    let (text, sel) = {
        let s = state.read(cx);
        (s.value(), s.selected_range())
    };
    let Some(edit) = plan(&text, sel) else {
        return;
    };

    state.update(cx, |s, cx| {
        if !edit.range.is_empty() || !edit.text.is_empty() {
            s.set_selected_range(edit.range, cx);
            s.replace(edit.text, window, cx);
        }
        s.set_selected_range(edit.cursor, cx);
    });
    cx.stop_propagation();
}

fn format(state: &Entity<InputState>, window: &mut Window, cx: &mut App) {
    state.update(cx, |s, cx| {
        let text = s.value();
        if let Some(pretty) = auto_pair::format_json(&text)
            && pretty != text
        {
            s.replace_all(pretty, window, cx);
        }
    });
}

/// Wraps `child`, the element holding focus for `state`.
fn pairing(state: &Entity<InputState>, child: impl IntoElement) -> Div {
    let (keys, back, enter, fmt) = (state.clone(), state.clone(), state.clone(), state.clone());
    div()
        .size_full()
        .capture_key_down(move |event: &KeyDownEvent, window, cx| {
            let Some(typed) = typed_text(&event.keystroke).and_then(single_char) else {
                return;
            };
            edit(&keys, window, cx, |text, sel| {
                auto_pair::on_char(text, sel, typed)
            });
        })
        .capture_action(move |_: &Backspace, window, cx| {
            edit(&back, window, cx, auto_pair::on_backspace);
        })
        .capture_action(move |action: &Enter, window, cx| {
            if !action.secondary {
                edit(&enter, window, cx, auto_pair::on_enter);
            }
        })
        .on_action(move |_: &FormatCode, window, cx| format(&fmt, window, cx))
        .child(child)
}

/// A code editor over `state` that fills `size_full` of its parent.
pub fn code_editor(state: &Entity<InputState>) -> Div {
    pairing(state, code_input(state).appearance(false).h_full())
}

#[cfg(test)]
mod tests {
    use super::pairing;
    use crate::test_support::init_theme;
    use gpui::{
        AppContext as _, Context, Entity, FocusHandle, IntoElement, Render, TestAppContext,
        VisualTestContext, Window, div, prelude::*,
    };
    use gpui_component::input::InputState;

    /// Stands in for `Input`, which panics when rendered focused in a
    /// headless macOS test window. It joins the `Input` key context so the
    /// editor's `Backspace` and `Enter` bindings still fire.
    struct Harness {
        state: Entity<InputState>,
        focus: FocusHandle,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let child = div().key_context("Input").track_focus(&self.focus);
            pairing(&self.state, child.size_full())
        }
    }

    #[gpui::test]
    async fn keys_pair_brackets_and_the_shortcut_formats_json(cx: &mut TestAppContext) {
        init_theme(cx);
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::main_window::shortcuts::register_keybindings(cx);
        });
        let (view, cx) = cx.add_window_view(|window, cx| Harness {
            state: cx.new(|cx| InputState::new(window, cx).multi_line(true)),
            focus: cx.focus_handle(),
        });
        cx.update(|window, cx| {
            let focus = view.read(cx).focus.clone();
            window.focus(&focus, cx);
        });
        let text = |cx: &mut VisualTestContext| {
            view.read_with(cx, |h, cx| h.state.read(cx).value().to_string())
        };

        cx.simulate_input("[");
        assert_eq!(text(cx), "[]");
        cx.simulate_keystrokes("enter");
        assert_eq!(text(cx), "[\n  \n]");
        cx.simulate_input("{");
        assert_eq!(text(cx), "[\n  {}\n]");
        cx.simulate_keystrokes("backspace");
        assert_eq!(text(cx), "[\n  \n]");

        view.update_in(cx, |h, window, cx| {
            h.state
                .update(cx, |s, cx| s.set_value(r#"{"a":1}"#, window, cx));
        });
        cx.simulate_keystrokes("shift-alt-f");
        assert_eq!(text(cx), "{\n  \"a\": 1\n}");
    }
}
