//! The explorer's text inputs: one `InputState` per environment cell and for
//! the new environment name, plus the rename field. Their events write the
//! environment, and Enter or Escape ends the edit.

use super::*;
use gpui::{App, Context, Entity, Focusable, Window};
use gpui_component::input::{InputEvent, InputState};

/// How an edit ends.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EditEnd {
    /// Enter: create the environment or apply the rename.
    Commit,
    /// Escape: drop the new environment or the rename.
    Cancel,
}

/// Characters a pasted value may carry that an environment cell drops.
const LINE_BREAKS: [char; 2] = ['\n', '\r'];

/// The text of `input` with any line breaks taken out (a single line input
/// still accepts them from a paste), the caret kept after the same text.
fn one_line(input: &Entity<InputState>, window: &mut Window, cx: &mut App) -> String {
    let (text, cursor) = {
        let state = input.read(cx);
        (state.value().to_string(), state.cursor())
    };
    if !text.contains(LINE_BREAKS) {
        return text;
    }
    let caret = cursor - text[..cursor].matches(LINE_BREAKS).count();
    let flat = text.replace(LINE_BREAKS, "");
    let value = flat.clone();
    input.update(cx, |state, cx| {
        state.replace_all(value, window, cx);
        state.set_selected_range(caret..caret, cx);
    });
    flat
}

impl EnvEditTarget {
    fn placeholder(self) -> &'static str {
        match self {
            Self::VarKey(_) => "Key",
            Self::VarValue(_) => "Value",
            Self::NewEnvName => "Environment name",
        }
    }
}

impl ExplorerPanel {
    /// A single line input showing `placeholder`, its events handed to
    /// `on_event`.
    fn new_input(
        &mut self,
        placeholder: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
        on_event: impl Fn(&mut Self, &Entity<InputState>, &InputEvent, &mut Window, &mut Context<Self>)
        + 'static,
    ) -> Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subscription = cx.subscribe_in(&input, window, on_event);
        self.input_subs.push(subscription);
        input
    }

    /// The input over `target`, made on first use. While the user is not
    /// typing in it, it shows the environment's text, which other edits
    /// (reorder, delete, sync) may have changed.
    pub(super) fn cell_input(
        &mut self,
        target: EnvEditTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        let input = match self.cell_inputs.get(&target) {
            Some(input) => input.clone(),
            None => {
                let input = self.new_input(
                    target.placeholder(),
                    window,
                    cx,
                    move |this, input, event, window, cx| {
                        this.on_cell_event(target, input, event, window, cx);
                    },
                );
                self.cell_inputs.insert(target, input.clone());
                input
            }
        };
        let text = self.get_edit_text(target);
        let typing = input.read(cx).focus_handle(cx).is_focused(window);
        if !typing && input.read(cx).value() != text {
            input.update(cx, |state, cx| state.set_value(text, window, cx));
        }
        input
    }

    fn on_cell_event(
        &mut self,
        target: EnvEditTarget,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => {
                let text = one_line(input, window, cx);
                self.set_edit_text(target, text, cx);
                cx.notify();
            }
            InputEvent::Focus => {
                self.active_edit = Some(target);
                cx.notify();
            }
            // Focus moving to another cell may land before this blur.
            InputEvent::Blur if self.active_edit == Some(target) => self.stop_editing(cx),
            InputEvent::Blur => {}
            InputEvent::PressEnter { .. } => {
                self.end_edit(EditEnd::Commit, window, cx);
            }
        }
    }

    /// Open the rename field on `name`, focused with all of it selected.
    pub(super) fn open_rename_input(
        &mut self,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = match &self.rename_input {
            Some(input) => input.clone(),
            None => {
                let input = self.new_input("", window, cx, |this, _, event, window, cx| {
                    if let InputEvent::PressEnter { .. } = event {
                        this.end_edit(EditEnd::Commit, window, cx);
                    }
                });
                self.rename_input = Some(input.clone());
                input
            }
        };
        let len = name.len();
        input.update(cx, |state, cx| {
            state.set_value(name, window, cx);
            state.set_selected_range(0..len, cx);
            state.focus(window, cx);
        });
    }

    /// The rename field's text, trimmed.
    pub(super) fn rename_value(&self, cx: &Context<Self>) -> String {
        self.rename_input
            .as_ref()
            .map(|input| input.read(cx).value().trim().to_string())
            .unwrap_or_default()
    }

    /// End the rename or the edit in progress the way `end` says and let go
    /// of the keyboard. False when nothing was being edited.
    pub(super) fn end_edit(
        &mut self,
        end: EditEnd,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        match (self.renaming_item.is_some(), self.active_edit, end) {
            (true, _, EditEnd::Commit) => self.complete_rename(cx),
            (true, _, EditEnd::Cancel) => self.cancel_rename(cx),
            (false, Some(EnvEditTarget::NewEnvName), EditEnd::Commit) => self.create_new_env(cx),
            (false, Some(EnvEditTarget::NewEnvName), EditEnd::Cancel) => self.cancel_new_env(cx),
            (false, Some(_), _) => self.stop_editing(cx),
            (false, None, _) => return false,
        }
        window.blur();
        true
    }
}
