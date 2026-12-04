//! A `code_input` that pairs brackets and quotes and formats JSON, and a
//! read only one for code the user reads but never edits.
//!
//! gpui-component's editor has neither, and its `Input` element takes no
//! listeners, so a wrapping div intercepts input first: keystrokes and the
//! editing actions in the capture phase, before `InputState` sees them.

use std::ops::Range;

use gpui::{
    App, Div, ElementId, Entity, KeyDownEvent, SharedString, Stateful, Window, div, prelude::*,
};
use gpui_component::input::{
    Backspace, Cut, Delete, DeleteToBeginningOfLine, DeleteToEndOfLine, DeleteToNextWordEnd,
    DeleteToPreviousWordStart, Enter, Escape, Indent, IndentInline, InputState, Outdent,
    OutdentInline, Paste, Redo, ShowCharacterPalette, Undo,
};

use super::auto_pair::{self, Edit};
use super::code_input;
use super::edit_keys::typed_text;
use super::ui_kit::{input_group, with_copy_menu};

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

/// The `input_group` id for the editor over `state`, unique per editor.
fn group_id(state: &Entity<InputState>) -> ElementId {
    ElementId::View(state.entity_id())
}

/// A code editor over `state` that fills `size_full` of its parent, a group
/// screen readers announce as `label`.
pub fn code_editor(state: &Entity<InputState>, label: impl Into<SharedString>) -> Stateful<Div> {
    let editor = pairing(state, code_input(state).appearance(false).h_full());
    input_group(editor, group_id(state), label)
}

/// Swallows each listed action in the capture phase, before the input.
macro_rules! swallow {
    ($el:expr, $($action:ty),+) => {
        $el$(.capture_action(|_: &$action, _, cx| cx.stop_propagation()))+
    };
}

/// What the Copy item copies: the selection, or all of the text.
fn copy_text(state: &InputState) -> String {
    let range = state.selected_range();
    let text = state.value();
    match text.get(range) {
        Some(selected) if !selected.is_empty() => selected.to_string(),
        _ => text.to_string(),
    }
}

/// Wraps `child`, the element holding focus for `state`, so no edit
/// reaches it while selection, Copy, moves, search and scrolling do. Those
/// are bindings, dispatched before any key down: a key down that still
/// arrives is text or an IME composition, and is swallowed. Escape clears
/// a selection before it goes on. A right click opens the shared Copy menu
/// before the input's own, and goes no further.
fn read_only(state: &Entity<InputState>, child: impl IntoElement) -> impl IntoElement {
    let (escaped, copied) = (state.clone(), state.clone());
    let el = div()
        .id("read-only-input")
        .debug_selector(|| "read-only-input".to_string())
        .size_full()
        .cursor_text()
        .capture_key_down(|_: &KeyDownEvent, _, cx| cx.stop_propagation())
        .on_action(move |_: &Escape, window, cx| {
            escaped.update(cx, |state, cx| {
                if state.selected_range().is_empty() {
                    cx.propagate();
                } else {
                    state.unselect(window, cx);
                }
            });
        });
    let el = swallow!(
        el,
        Backspace,
        Delete,
        DeleteToBeginningOfLine,
        DeleteToEndOfLine,
        DeleteToPreviousWordStart,
        DeleteToNextWordEnd,
        Enter,
        Indent,
        Outdent,
        IndentInline,
        OutdentInline,
        Cut,
        Paste,
        Undo,
        Redo,
        ShowCharacterPalette
    );
    with_copy_menu(el.child(child), move |cx| {
        vec![("Copy".to_string(), copy_text(copied.read(cx)))]
    })
    .first()
}

/// `state` read only at full colour, keeping its highlighting, line
/// numbers, Cmd+F and virtual scrolling. Build `state` with
/// `.replaceable(false)` so its search offers no Replace. Screen readers
/// announce it as a group named `label`.
pub fn read_only_code(
    state: &Entity<InputState>,
    label: impl Into<SharedString>,
) -> impl IntoElement {
    let viewer = read_only(state, code_input(state).appearance(false).h_full());
    input_group(div().size_full().child(viewer), group_id(state), label)
}

#[cfg(test)]
mod tests {
    use super::pairing;
    use crate::test_support::{copy_from_menu, init_theme, menu_has};
    use gpui::{
        AppContext as _, Context, Entity, FocusHandle, IntoElement, Render, TestAppContext,
        VisualTestContext, Window, div, prelude::*,
    };
    use gpui_component::input::{
        Backspace, Copy, Cut, Delete, Enter, Indent, InputState, Paste, SelectAll, Undo,
    };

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

    /// Stands in for `Input` (see `Harness`) behind the read only wrapper:
    /// text input goes to the state itself, every editing action replaces
    /// the selection with "EDIT", and Select All and Copy do their work.
    struct Viewer {
        state: Entity<InputState>,
        focus: FocusHandle,
        /// Right presses that reached the panel around the viewer.
        outer_right: std::rc::Rc<std::cell::Cell<u32>>,
        /// Right presses that reached the stand in input, which would open
        /// its own menu of Cut, Copy and Paste.
        inner_right: std::rc::Rc<std::cell::Cell<u32>>,
    }

    impl Render for Viewer {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let (state, focus) = (self.state.clone(), self.focus.clone());
            let input = gpui::canvas(
                |_, _, _| {},
                move |bounds, _, window, cx| {
                    let handler = gpui::ElementInputHandler::new(bounds, state.clone());
                    window.handle_input(&focus, handler, cx);
                },
            )
            .size_full();
            let s = self.state.clone();
            let edit = move |window: &mut Window, cx: &mut gpui::App| {
                s.update(cx, |s, cx| s.replace("EDIT", window, cx));
            };
            let inner = self.inner_right.clone();
            let child = div()
                .key_context("Input")
                .track_focus(&self.focus)
                .size_full()
                .on_mouse_down(gpui::MouseButton::Right, move |_, _, _| {
                    inner.set(inner.get() + 1)
                })
                .child(input);
            let (all, copy) = (self.state.clone(), self.state.clone());
            let child = edits!(
                child, edit, Backspace, Delete, Enter, Indent, Cut, Paste, Undo
            )
            .on_action(move |_: &SelectAll, _, cx| {
                all.update(cx, |s, cx| {
                    let len = s.value().len();
                    s.set_selected_range(0..len, cx)
                })
            })
            .on_action(move |_: &Copy, _, cx| {
                let s = copy.read(cx);
                let text = s.value()[s.selected_range()].to_string();
                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            });
            let outer = self.outer_right.clone();
            div()
                .size_full()
                .on_mouse_down(gpui::MouseButton::Right, move |_, _, _| {
                    outer.set(outer.get() + 1)
                })
                .child(super::read_only(&self.state, child))
        }
    }

    macro_rules! edits {
        ($el:expr, $edit:ident, $($action:ty),+) => {
            $el$(.on_action({
                let edit = $edit.clone();
                move |_: &$action, window, cx| edit(window, cx)
            }))+
        };
    }
    use edits;

    // FIXED: the code viewers were disabled inputs, drawn at half strength.
    // Enabled, they still take no edit while Cmd+A and Cmd+C work.
    #[gpui::test]
    async fn a_read_only_viewer_takes_no_edit_but_copies(cx: &mut TestAppContext) {
        init_theme(cx);
        cx.update(gpui_component::init);
        let (view, cx) = cx.add_window_view(|window, cx| Viewer {
            state: cx.new(|cx| InputState::new(window, cx).default_value("{\"a\": 1}")),
            focus: cx.focus_handle(),
            outer_right: Default::default(),
            inner_right: Default::default(),
        });
        cx.update(|window, cx| {
            let focus = view.read(cx).focus.clone();
            window.focus(&focus, cx);
        });
        cx.run_until_parked();
        let text = |cx: &mut VisualTestContext| {
            view.read_with(cx, |v, cx| v.state.read(cx).value().to_string())
        };
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("pasted".into()));

        cx.simulate_input("x");
        cx.simulate_keystrokes("backspace delete enter tab secondary-v");
        cx.simulate_keystrokes("secondary-a secondary-x secondary-z");
        assert_eq!(text(cx), "{\"a\": 1}", "no edit landed");

        cx.simulate_keystrokes("secondary-a secondary-c");
        let copied = cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(copied.as_deref(), Some("{\"a\": 1}"));
    }

    // FIXED: a right click opened the input's own menu, whose Cut and Paste
    // did nothing. The shared Copy menu opens instead, copying the
    // selection, or all of the text with none; the panel around never sees
    // the press.
    #[gpui::test]
    async fn a_right_click_on_a_read_only_viewer_offers_only_copy(cx: &mut TestAppContext) {
        init_theme(cx);
        cx.update(gpui_component::init);
        let (view, cx) = cx.add_window_view(|window, cx| Viewer {
            state: cx.new(|cx| InputState::new(window, cx).default_value("{\"a\": 1}")),
            focus: cx.focus_handle(),
            outer_right: Default::default(),
            inner_right: Default::default(),
        });
        cx.run_until_parked();
        let at = cx.debug_bounds("read-only-input").expect("drawn").center();
        let right_click = |cx: &mut VisualTestContext| {
            cx.simulate_mouse_down(at, gpui::MouseButton::Right, gpui::Modifiers::none());
            cx.run_until_parked();
        };

        right_click(cx);
        assert!(!menu_has(cx, "Cut") && !menu_has(cx, "Paste"));
        assert_eq!(copy_from_menu(cx, "Copy").as_deref(), Some("{\"a\": 1}"));

        let state = view.read_with(cx, |v, _| v.state.clone());
        cx.update(|_, cx| state.update(cx, |s, cx| s.set_selected_range(1..4, cx)));
        right_click(cx);
        assert_eq!(copy_from_menu(cx, "Copy").as_deref(), Some("\"a\""));
        view.read_with(cx, |v, _| {
            assert_eq!((v.inner_right.get(), v.outer_right.get()), (0, 0));
        });
    }

    #[gpui::test]
    fn a_code_editor_is_a_group_named_for_screen_readers(cx: &mut TestAppContext) {
        init_theme(cx);
        cx.update(gpui_component::init);
        let (_, cx) = cx.add_window_view(|_, _| gpui::Empty);
        cx.update(|window, cx| {
            let state = cx.new(|cx| InputState::new(window, cx).multi_line(true));
            let editor = super::code_editor(&state, "Body");
            let mut node = gpui::accesskit::Node::new(gpui::Role::Unknown);
            gpui::Element::write_a11y_info(&editor, &mut node);
            assert_eq!(gpui::Element::a11y_role(&editor), Some(gpui::Role::Group));
            assert_eq!(node.label(), Some("Body"));
        });
    }
}
