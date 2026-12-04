use crate::components::edit_keys::{EditCommand, edit_command, typed_text};
use gpui::{ClipboardItem, Context, KeyDownEvent};
use std::ops::Range;

fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

pub(super) fn ordered(selection: &Range<usize>) -> Range<usize> {
    selection.start.min(selection.end)..selection.start.max(selection.end)
}

/// The bytes of `s` a char based selection covers, in either direction.
pub(super) fn selected_bytes(s: &str, selection: &Range<usize>) -> Range<usize> {
    let chars = ordered(selection);
    char_to_byte(s, chars.start)..char_to_byte(s, chars.end)
}

/// A caret motion in a one line field.
#[derive(Clone, Copy)]
enum Caret {
    Left,
    Right,
    Start,
    End,
}

impl Caret {
    fn from_key(key: &str) -> Option<Self> {
        match key {
            "left" => Some(Self::Left),
            "right" => Some(Self::Right),
            _ => None,
        }
    }

    fn from_command(command: EditCommand) -> Option<Self> {
        match command {
            EditCommand::LineStart => Some(Self::Start),
            EditCommand::LineEnd => Some(Self::End),
            _ => None,
        }
    }
}

/// Move the caret of a char based `selection` over `text`. Shift extends
/// the selection; without it, Left or Right on a selection collapses it to
/// that edge, as every desktop text field does. Shared by the rename field
/// and the environment cells so the two cannot disagree.
fn move_caret(text: &str, selection: &mut Range<usize>, motion: Caret, shift: bool) {
    let len = text.chars().count();
    let span = ordered(selection);
    let collapse = !shift && !span.is_empty();
    let edge = match motion {
        Caret::Left if collapse => span.start,
        Caret::Right if collapse => span.end,
        Caret::Left => selection.end.saturating_sub(1),
        Caret::Right => (selection.end + 1).min(len),
        Caret::Start => 0,
        Caret::End => len,
    };
    selection.end = edge;
    if !shift {
        selection.start = edge;
    }
}

/// What Backspace removes: the selection, or the char before the caret.
fn backspace_span(selection: &Range<usize>) -> Option<Range<usize>> {
    let span = ordered(selection);
    match (span.is_empty(), span.start) {
        (false, _) => Some(span),
        (true, 0) => None,
        (true, at) => Some(at - 1..at),
    }
}

use super::*;

impl ExplorerPanel {
    fn rename_replace_selection(&mut self, insert: &str, cx: &mut Context<Self>) {
        let start = ordered(&self.rename_selection).start;
        let bytes = selected_bytes(&self.rename_text, &self.rename_selection);
        self.rename_text.replace_range(bytes, insert);
        let pos = start + insert.chars().count();
        self.rename_selection = pos..pos;
        cx.notify();
    }

    fn handle_rename_command(&mut self, command: EditCommand, shift: bool, cx: &mut Context<Self>) {
        match command {
            EditCommand::SelectAll => {
                self.rename_selection = 0..self.rename_text.chars().count();
            }
            EditCommand::Copy | EditCommand::Cut => {
                let bytes = selected_bytes(&self.rename_text, &self.rename_selection);
                if bytes.is_empty() {
                    return;
                }
                let copied = self.rename_text[bytes].to_string();
                cx.write_to_clipboard(ClipboardItem::new_string(copied));
                if command == EditCommand::Cut {
                    self.rename_replace_selection("", cx);
                }
            }
            EditCommand::Paste => {
                if let Some(item) = cx.read_from_clipboard()
                    && let Some(paste) = item.text()
                {
                    self.rename_replace_selection(&paste.replace('\n', ""), cx);
                }
            }
            EditCommand::Undo | EditCommand::Redo => {}
            EditCommand::LineStart | EditCommand::LineEnd => {
                if let Some(motion) = Caret::from_command(command) {
                    move_caret(&self.rename_text, &mut self.rename_selection, motion, shift);
                }
            }
        }
        cx.notify();
    }

    fn handle_rename_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let shift = event.keystroke.modifiers.shift;
        if let Some(command) = edit_command(&event.keystroke) {
            self.handle_rename_command(command, shift, cx);
            return;
        }
        let key = event.keystroke.key.as_str();
        if let Some(motion) = Caret::from_key(key) {
            move_caret(&self.rename_text, &mut self.rename_selection, motion, shift);
            cx.notify();
            return;
        }
        match key {
            "escape" => self.cancel_rename(cx),
            "enter" => self.complete_rename(cx),
            "backspace" => {
                if let Some(span) = backspace_span(&self.rename_selection) {
                    self.rename_selection = span;
                    self.rename_replace_selection("", cx);
                }
            }
            _ => {
                if let Some(text) = typed_text(&event.keystroke) {
                    self.rename_replace_selection(text, cx);
                }
            }
        }
    }

    fn move_env_caret(&mut self, target: EnvEditTarget, motion: Caret, shift: bool) {
        let text = self.get_edit_text(target);
        move_caret(&text, &mut self.edit_selection, motion, shift);
        self.update_env_scroll(target);
    }

    fn handle_env_command(
        &mut self,
        target: EnvEditTarget,
        command: EditCommand,
        shift: bool,
        cx: &mut Context<Self>,
    ) {
        match command {
            EditCommand::SelectAll => {
                self.edit_selection = 0..self.get_edit_text(target).chars().count();
            }
            EditCommand::Copy | EditCommand::Cut => {
                let text = self.get_edit_text(target);
                let bytes = selected_bytes(&text, &self.edit_selection);
                if bytes.is_empty() {
                    return;
                }
                cx.write_to_clipboard(ClipboardItem::new_string(text[bytes].to_string()));
                if command == EditCommand::Cut {
                    self.insert_text(target, "", cx);
                }
            }
            EditCommand::Paste => {
                if let Some(item) = cx.read_from_clipboard()
                    && let Some(paste) = item.text()
                {
                    self.insert_text(target, &paste.replace('\n', ""), cx);
                }
            }
            EditCommand::Undo => self.edit_undo(cx),
            EditCommand::Redo => self.edit_redo(cx),
            EditCommand::LineStart | EditCommand::LineEnd => {
                if let Some(motion) = Caret::from_command(command) {
                    self.move_env_caret(target, motion, shift);
                }
            }
        }
        cx.notify();
    }

    pub(super) fn handle_edit_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        if self.renaming_item.is_some() {
            self.handle_rename_key(event, cx);
            return;
        }
        let Some(target) = self.active_edit else {
            return;
        };
        let shift = event.keystroke.modifiers.shift;
        if let Some(command) = edit_command(&event.keystroke) {
            self.handle_env_command(target, command, shift, cx);
            return;
        }

        let key = event.keystroke.key.as_str();
        if let Some(motion) = Caret::from_key(key) {
            self.move_env_caret(target, motion, shift);
            cx.notify();
            return;
        }
        match key {
            "escape" => {
                if target == EnvEditTarget::NewEnvName {
                    self.cancel_new_env(cx);
                } else {
                    self.stop_editing(cx);
                }
            }
            "enter" => {
                if target == EnvEditTarget::NewEnvName {
                    self.create_new_env(cx);
                } else {
                    self.stop_editing(cx);
                }
            }
            "backspace" => {
                if let Some(span) = backspace_span(&self.edit_selection) {
                    self.edit_selection = span;
                    self.insert_text(target, "", cx);
                }
            }
            _ => {
                if let Some(text) = typed_text(&event.keystroke) {
                    self.insert_text(target, text, cx);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // FIXED: the env cells moved the caret one char left of a selection
    // instead of collapsing it, unlike the rename field.
    #[test]
    fn left_or_right_collapses_a_selection_to_its_edge() {
        // A backward selection: dragged from 4 to 1.
        let mut selection = Range { start: 4, end: 1 };
        move_caret("abcdef", &mut selection, Caret::Left, false);
        assert_eq!(selection, 1..1);
        let mut selection = 1..4;
        move_caret("abcdef", &mut selection, Caret::Right, false);
        assert_eq!(selection, 4..4);
        move_caret("abcdef", &mut selection, Caret::Left, true);
        assert_eq!(selection, Range { start: 4, end: 3 });
    }
}
