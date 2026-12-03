//! Where a selection starts and ends, and how a drag after a double or
//! triple click grows it by words or lines.

use std::borrow::Cow;

use crate::components::selectable_text::floor_char_boundary;
use crate::components::word_select::{find_word_end, find_word_start};

/// A byte offset into one line of a surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Pos {
    pub(crate) line: usize,
    pub(crate) offset: usize,
}

/// The bytes of `line` that `start..end` covers. An end past the line is
/// `usize::MAX`, for the caller to clamp to whatever text it holds.
pub(crate) fn covered(start: Pos, end: Pos, line: usize) -> Option<(usize, usize)> {
    if line < start.line || line > end.line {
        return None;
    }
    let s = if line == start.line { start.offset } else { 0 };
    let e = if line == end.line {
        end.offset
    } else {
        usize::MAX
    };
    Some((s, e))
}

/// The lines a selectable surface shows.
pub(crate) trait SelectableLines {
    fn line_count(&self) -> usize;
    fn line_text(&self, line: usize) -> Cow<'_, str>;

    /// A line the surface keeps but does not show, such as a filtered out
    /// log entry, which copying leaves out.
    fn hidden(&self, _line: usize) -> bool {
        false
    }

    /// What copying `start..end` yields: by default the shown text of each
    /// line, joined by newlines.
    fn copy_text(&self, start: Pos, end: Pos) -> String {
        let Some(last) = self.line_count().checked_sub(1) else {
            return String::new();
        };
        (start.line..=end.line.min(last))
            .filter(|line| !self.hidden(*line))
            .filter_map(|line| {
                let (s, e) = covered(start, end, line)?;
                let text = self.line_text(line);
                let e = floor_char_boundary(&text, e);
                let s = floor_char_boundary(&text, s).min(e);
                Some(text[s..e].to_string())
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// Byte offset of char `n` of `text`, or its length past the end.
fn byte_of_char(text: &str, n: usize) -> usize {
    text.char_indices().nth(n).map_or(text.len(), |(at, _)| at)
}

/// The word or separator run a double click at `at` selects, per
/// `word_select`, whose indices count chars.
fn word_range(lines: &dyn SelectableLines, at: Pos) -> (Pos, Pos) {
    let text = lines.line_text(at.line);
    let char_ix = text[..floor_char_boundary(&text, at.offset)]
        .chars()
        .count();
    let start = byte_of_char(&text, find_word_start(&text, char_ix));
    let end = byte_of_char(&text, find_word_end(&text, char_ix));
    (
        Pos {
            offset: start,
            ..at
        },
        Pos { offset: end, ..at },
    )
}

fn line_range(lines: &dyn SelectableLines, at: Pos) -> (Pos, Pos) {
    let len = lines.line_text(at.line).len();
    (
        Pos {
            line: at.line,
            offset: 0,
        },
        Pos {
            line: at.line,
            offset: len,
        },
    )
}

/// What a drag extends by: the range a double or triple click first took
/// stays selected whichever way the drag goes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Granularity {
    Char,
    Word(Pos, Pos),
    Line(Pos, Pos),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Selection {
    pub(super) surface: usize,
    anchor: Pos,
    head: Pos,
    granularity: Granularity,
    /// The mouse button that started it is still down.
    pub(super) pending: bool,
}

impl Selection {
    /// A press: nothing selected yet, only a place a drag or a shift+click
    /// extends from.
    pub(super) fn caret(surface: usize, at: Pos) -> Self {
        Self {
            pending: true,
            ..Self::range(surface, at, at)
        }
    }

    /// `anchor..head`, the mouse up.
    pub(super) fn range(surface: usize, anchor: Pos, head: Pos) -> Self {
        Self {
            surface,
            anchor,
            head,
            granularity: Granularity::Char,
            pending: false,
        }
    }

    pub(super) fn word(surface: usize, at: Pos, lines: &dyn SelectableLines) -> Self {
        let (start, end) = word_range(lines, at);
        Self::by(surface, Granularity::Word(start, end), start, end)
    }

    pub(super) fn line(surface: usize, at: Pos, lines: &dyn SelectableLines) -> Self {
        let (start, end) = line_range(lines, at);
        Self::by(surface, Granularity::Line(start, end), start, end)
    }

    fn by(surface: usize, granularity: Granularity, start: Pos, end: Pos) -> Self {
        Self {
            granularity,
            pending: true,
            ..Self::range(surface, start, end)
        }
    }

    /// The selection still held down, extended to `head`.
    pub(super) fn extend(self, head: Pos) -> Self {
        Self {
            head,
            granularity: Granularity::Char,
            pending: true,
            ..self
        }
    }

    /// Start and end, in reading order.
    pub(super) fn ordered(&self) -> (Pos, Pos) {
        (self.anchor.min(self.head), self.anchor.max(self.head))
    }

    pub(super) fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// Moves the head to `head`, by whole words or lines after a double or
    /// triple click, the original range kept.
    pub(super) fn set_head(&mut self, head: Pos, lines: &dyn SelectableLines) {
        let (orig_start, orig_end, head_range) = match self.granularity {
            Granularity::Char => {
                self.head = head;
                return;
            }
            Granularity::Word(s, e) => (s, e, word_range(lines, head)),
            Granularity::Line(s, e) => (s, e, line_range(lines, head)),
        };
        if head < orig_start {
            self.anchor = orig_end;
            self.head = head_range.0;
        } else if head >= orig_end {
            self.anchor = orig_start;
            self.head = head_range.1;
        } else {
            self.anchor = orig_start;
            self.head = orig_end;
        }
    }

    /// Lines `first..first + old` became `new` lines; this selection sits
    /// below them, so every line it names moves by the difference.
    pub(super) fn shift(&mut self, old: usize, new: usize) {
        let move_pos = |p: &mut Pos| p.line = p.line - old + new;
        move_pos(&mut self.anchor);
        move_pos(&mut self.head);
        if let Granularity::Word(s, e) | Granularity::Line(s, e) = &mut self.granularity {
            move_pos(s);
            move_pos(e);
        }
    }
}
