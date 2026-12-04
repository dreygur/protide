use super::*;
use crate::components::edit_keys::{EditCommand, edit_command, typed_text};
use crate::components::{find_word_end, find_word_start};
use gpui::{ClipboardItem, Context, KeyDownEvent, MouseDownEvent, MouseMoveEvent, MouseUpEvent};

impl RequestPanel {
    /// Replace the URL, with the cursor at its end.
    pub(super) fn set_url(&mut self, url: String) {
        let len = url.chars().count();
        self.url = url;
        self.url_selection = len..len;
    }

    pub(super) fn cursor(&self) -> usize {
        self.url_selection.end
    }

    pub(super) fn move_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let char_count = self.url.chars().count();
        let offset = offset.min(char_count);
        self.url_selection = offset..offset;
        cx.notify();
    }

    pub(super) fn select_to(&mut self, offset: usize, cx: &mut Context<Self>) {
        let char_count = self.url.chars().count();
        let offset = offset.min(char_count);
        self.url_selection.end = offset;
        if self.url_selection.end < self.url_selection.start {
            self.url_selection = self.url_selection.end..self.url_selection.start;
        }
        cx.notify();
    }

    pub(super) fn select_all(&mut self, cx: &mut Context<Self>) {
        self.url_selection = 0..self.url.chars().count();
        cx.notify();
    }

    pub(super) fn has_selection(&self) -> bool {
        self.url_selection.start != self.url_selection.end
    }

    pub(super) fn selected_text(&self) -> String {
        let lo = self.url_selection.start.min(self.url_selection.end);
        let hi = self.url_selection.start.max(self.url_selection.end);
        let byte_lo = char_to_byte_offset(&self.url, lo);
        let byte_hi = char_to_byte_offset(&self.url, hi);
        self.url[byte_lo..byte_hi].to_string()
    }

    pub(super) fn delete_selection(&mut self, cx: &mut Context<Self>) {
        if self.has_selection() {
            self.save_url_state();
            self.delete_selection_no_save(cx);
        }
    }

    pub(super) fn delete_selection_no_save(&mut self, cx: &mut Context<Self>) {
        if self.has_selection() {
            let char_start = self.url_selection.start.min(self.url_selection.end);
            let char_end = self.url_selection.start.max(self.url_selection.end);
            let byte_start = char_to_byte_offset(&self.url, char_start);
            let byte_end = char_to_byte_offset(&self.url, char_end);
            self.url.replace_range(byte_start..byte_end, "");
            self.url_selection = char_start..char_start;
            self.sync_params_from_url(cx);
            cx.notify();
        }
    }

    pub(super) fn save_url_state(&mut self) {
        self.url_undo_stack
            .push_back((self.url.clone(), self.url_selection.clone()));
        if self.url_undo_stack.len() > 100 {
            self.url_undo_stack.pop_front();
        }
        self.url_redo_stack.clear();
    }

    pub(super) fn url_undo(&mut self, cx: &mut Context<Self>) {
        if let Some((text, selection)) = self.url_undo_stack.pop_back() {
            self.url_redo_stack
                .push_back((self.url.clone(), self.url_selection.clone()));
            self.url = text;
            self.url_selection = selection;
            self.sync_params_from_url(cx);
            cx.notify();
        }
    }

    pub(super) fn url_redo(&mut self, cx: &mut Context<Self>) {
        if let Some((text, selection)) = self.url_redo_stack.pop_back() {
            self.url_undo_stack
                .push_back((self.url.clone(), self.url_selection.clone()));
            self.url = text;
            self.url_selection = selection;
            self.sync_params_from_url(cx);
            cx.notify();
        }
    }

    pub(super) fn insert_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.save_url_state();
        self.delete_selection_no_save(cx);
        let char_pos = self.url_selection.start;
        let byte_pos = char_to_byte_offset(&self.url, char_pos);
        self.url.insert_str(byte_pos, text);
        let new_char_pos = char_pos + text.chars().count();
        self.url_selection = new_char_pos..new_char_pos;
        self.sync_params_from_url(cx);
        cx.notify();
    }

    pub(super) fn handle_url_mouse_down(&mut self, event: &MouseDownEvent, cx: &mut Context<Self>) {
        self.is_selecting = true;
        let index = self.index_for_event_x(f32::from(event.position.x));

        let effective_click = if event.click_count >= 4 {
            1
        } else {
            event.click_count
        };
        match effective_click {
            2 => {
                let start = find_word_start(&self.url, index);
                let end = find_word_end(&self.url, index);
                self.url_selection = start..end;
                cx.notify();
            }
            3 => {
                self.select_all(cx);
            }
            _ => {
                if event.modifiers.shift {
                    self.select_to(index, cx);
                } else {
                    self.move_to(index, cx);
                }
            }
        }
    }

    pub(super) fn handle_url_mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        if self.is_selecting {
            let index = self.index_for_event_x(f32::from(event.position.x));
            self.url_selection.end = index.min(self.url.chars().count());
            cx.notify();
        }
    }

    pub(super) fn handle_url_mouse_up(&mut self, _event: &MouseUpEvent, _cx: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn handle_url_command(&mut self, command: EditCommand, shift: bool, cx: &mut Context<Self>) {
        match command {
            EditCommand::SelectAll => self.select_all(cx),
            EditCommand::Copy | EditCommand::Cut => {
                if self.has_selection() {
                    cx.write_to_clipboard(ClipboardItem::new_string(self.selected_text()));
                    if command == EditCommand::Cut {
                        self.delete_selection(cx);
                    }
                }
            }
            EditCommand::Paste => {
                if let Some(item) = cx.read_from_clipboard()
                    && let Some(text) = item.text()
                {
                    self.insert_text(&text.replace('\n', ""), cx);
                }
            }
            EditCommand::Undo => self.url_undo(cx),
            EditCommand::Redo => self.url_redo(cx),
            EditCommand::LineStart | EditCommand::LineEnd => {
                let edge = if command == EditCommand::LineStart {
                    0
                } else {
                    self.url.chars().count()
                };
                if shift {
                    self.url_selection.end = edge;
                    cx.notify();
                } else {
                    self.move_to(edge, cx);
                }
            }
        }
    }

    pub(super) fn handle_url_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let shift = event.keystroke.modifiers.shift;

        if let Some(command) = edit_command(&event.keystroke) {
            self.handle_url_command(command, shift, cx);
            self.update_url_scroll();
            return;
        }

        match key {
            "left" => {
                if shift {
                    if self.url_selection.end > 0 {
                        self.url_selection.end -= 1;
                        cx.notify();
                    }
                } else if self.has_selection() {
                    let start = self.url_selection.start.min(self.url_selection.end);
                    self.move_to(start, cx);
                } else if self.cursor() > 0 {
                    self.move_to(self.cursor() - 1, cx);
                }
            }
            "right" => {
                let char_count = self.url.chars().count();
                if shift {
                    if self.url_selection.end < char_count {
                        self.url_selection.end += 1;
                        cx.notify();
                    }
                } else if self.has_selection() {
                    let end = self.url_selection.start.max(self.url_selection.end);
                    self.move_to(end, cx);
                } else if self.cursor() < char_count {
                    self.move_to(self.cursor() + 1, cx);
                }
            }
            "backspace" => {
                if self.has_selection() {
                    self.delete_selection(cx);
                } else if self.cursor() > 0 {
                    self.save_url_state();
                    let char_pos = self.cursor() - 1;
                    let byte_pos = char_to_byte_offset(&self.url, char_pos);
                    let next_byte_pos = char_to_byte_offset(&self.url, char_pos + 1);
                    self.url.replace_range(byte_pos..next_byte_pos, "");
                    self.url_selection = char_pos..char_pos;
                    self.sync_params_from_url(cx);
                    cx.notify();
                }
            }
            "delete" => {
                let char_count = self.url.chars().count();
                if self.has_selection() {
                    self.delete_selection(cx);
                } else if self.cursor() < char_count {
                    self.save_url_state();
                    let cursor = self.cursor();
                    let byte_pos = char_to_byte_offset(&self.url, cursor);
                    let next_byte_pos = char_to_byte_offset(&self.url, cursor + 1);
                    self.url.replace_range(byte_pos..next_byte_pos, "");
                    self.sync_params_from_url(cx);
                    cx.notify();
                }
            }
            "enter" => {
                self.send_or_connect(cx);
            }
            _ => {
                if let Some(text) = typed_text(&event.keystroke) {
                    self.insert_text(text, cx);
                }
            }
        }
        self.update_url_scroll();
    }
}
