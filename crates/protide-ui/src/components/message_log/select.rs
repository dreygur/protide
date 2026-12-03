//! The log as a selection host. Each message has two surfaces: its header
//! and its body, a JSON tree or plain text. A drag past the list's edge
//! scrolls the list.

use super::json::Body;
use super::{LogEntry, MessageLog};
use crate::components::clip::clip_body;
use crate::components::json_tree::JsonLines;
use crate::components::selection::{
    Scroller, SelectableLines, SelectionHost, TextLines, TextSelection,
};

/// Surfaces per message.
const PARTS: usize = 2;

/// Which surface of a message.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Part {
    Head,
    Body,
}

/// The surface key of `part` of message `seq`.
pub(super) fn surface(seq: usize, part: Part) -> usize {
    seq * PARTS + part as usize
}

/// The message seq a surface key belongs to.
pub(super) fn seq_of(surface: usize) -> usize {
    surface / PARTS
}

fn part_of(surface: usize) -> Part {
    if surface % PARTS == Part::Head as usize {
        Part::Head
    } else {
        Part::Body
    }
}

impl<T: LogEntry> SelectionHost for MessageLog<T> {
    fn text_selection(&self) -> &TextSelection {
        &self.selection
    }

    fn text_selection_mut(&mut self) -> &mut TextSelection {
        &mut self.selection
    }

    fn lines(&self, surface: usize) -> Option<Box<dyn SelectableLines + '_>> {
        let seq = seq_of(surface);
        let entry = self.entries.get_seq(seq)?;
        if part_of(surface) == Part::Head {
            return Some(Box::new(TextLines::new(self.head_line(seq, entry).0)));
        }
        match self.json.get(&seq) {
            Some(Body::Tree(json)) => Some(Box::new(JsonLines {
                rows: &json.rows,
                value: &json.value,
            })),
            _ => Some(Box::new(TextLines::new(clip_body(entry.body())))),
        }
    }

    fn scroller(&self, _surface: usize) -> Scroller {
        Scroller::List(self.list.clone())
    }
}
