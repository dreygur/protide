//! Caps on text handed to layout. Megabytes on one line (a CDP screenshot's
//! base64) freeze the UI, since GPUI lays out a whole line at once.

use std::borrow::Cow;

use crate::components::selection::{Pos, SelectableLines, TextLines};

/// Longest run of text laid out in full.
const MAX_BODY_CHARS: usize = 10_000;

/// The byte `clip_body` cuts `text` at, `None` when it fits.
fn clip_end(text: &str) -> Option<usize> {
    text.char_indices().nth(MAX_BODY_CHARS).map(|(end, _)| end)
}

/// `text` cut to `MAX_BODY_CHARS` characters, saying how much was cut.
pub(crate) fn clip_body(text: &str) -> Cow<'_, str> {
    match clip_end(text) {
        None => Cow::Borrowed(text),
        Some(end) => Cow::Owned(format!(
            "{}\n({} more bytes hidden)",
            &text[..end],
            text.len() - end
        )),
    }
}

/// A text as `clip_body` draws it, for selecting. A selection reaching the
/// "bytes hidden" line copies the hidden rest too, so a copy yields the text
/// itself, never the cut one.
pub(crate) struct ClippedLines<'a> {
    shown: TextLines<'a>,
    source: &'a str,
    end: Option<usize>,
}

impl<'a> ClippedLines<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        Self {
            shown: TextLines::new(clip_body(source)),
            source,
            end: clip_end(source),
        }
    }
}

impl SelectableLines for ClippedLines<'_> {
    fn line_count(&self) -> usize {
        self.shown.line_count()
    }

    fn line_text(&self, line: usize) -> Cow<'_, str> {
        self.shown.line_text(line)
    }

    fn copy_text(&self, start: Pos, end: Pos) -> String {
        let note = self.line_count() - 1;
        let Some(cut) = self.end.filter(|_| start.line < note && end.line >= note) else {
            return self.shown.copy_text(start, end);
        };
        let last_shown = Pos {
            line: note - 1,
            offset: usize::MAX,
        };
        self.shown.copy_text(start, last_shown) + &self.source[cut..]
    }
}

/// `text` with every line cut by `clip_body`, so a long document of short
/// lines stays whole.
pub(crate) fn clip_lines(text: &str) -> Cow<'_, str> {
    if text.split('\n').all(|line| line.len() <= MAX_BODY_CHARS) {
        return Cow::Borrowed(text);
    }
    Cow::Owned(
        text.split('\n')
            .map(clip_body)
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

#[cfg(test)]
mod tests {
    use super::{MAX_BODY_CHARS, clip_body, clip_lines};

    #[test]
    fn a_huge_message_body_is_clipped_for_display() {
        assert_eq!(clip_body("pong"), "pong");
        // A CDP screenshot: megabytes of base64 on one line froze the UI.
        let huge = format!("{{\"data\":\"{}\"}}", "é".repeat(2_000_000));
        let shown = clip_body(&huge);
        assert!(shown.chars().count() < MAX_BODY_CHARS + 64);
        assert!(shown.ends_with("bytes hidden)"));
    }

    #[test]
    fn only_the_huge_line_of_a_document_is_clipped() {
        let doc = format!(
            "{{\n  \"data\": \"{}\",\n  \"id\": 1\n}}",
            "A".repeat(3_000_000)
        );
        let shown = clip_lines(&doc);
        assert!(shown.len() < MAX_BODY_CHARS + 128);
        assert!(shown.starts_with("{\n  \"data\": \"AAA"));
        assert!(shown.ends_with("\n  \"id\": 1\n}"));
    }
}
