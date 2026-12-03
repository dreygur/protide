//! Plain text as the lines a selection covers, copied as it reads.

use std::borrow::Cow;

use super::model::SelectableLines;

pub(crate) struct TextLines<'a> {
    text: Cow<'a, str>,
    /// Byte each line starts at.
    starts: Vec<usize>,
}

impl<'a> TextLines<'a> {
    pub(crate) fn new(text: impl Into<Cow<'a, str>>) -> Self {
        let text = text.into();
        let starts = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(at, _)| at + 1))
            .collect();
        Self { text, starts }
    }

    /// The byte line `line` starts at.
    pub(super) fn start(&self, line: usize) -> usize {
        self.starts.get(line).copied().unwrap_or(self.text.len())
    }
}

impl SelectableLines for TextLines<'_> {
    fn line_count(&self) -> usize {
        self.starts.len()
    }

    /// Line `line` without its break, a CRLF's carriage return included.
    fn line_text(&self, line: usize) -> Cow<'_, str> {
        let Some(&start) = self.starts.get(line) else {
            return Cow::Borrowed("");
        };
        let end = self
            .starts
            .get(line + 1)
            .map_or(self.text.len(), |next| next - 1);
        let text = &self.text[start..end];
        Cow::Borrowed(text.strip_suffix('\r').unwrap_or(text))
    }
}

#[cfg(test)]
mod tests {
    use super::TextLines;
    use crate::components::selection::{Pos, SelectableLines};

    #[test]
    fn lines_split_on_breaks_and_copy_back_as_they_read() {
        let lines = TextLines::new("a b\r\n\nc");
        let texts: Vec<_> = (0..lines.line_count())
            .map(|i| lines.line_text(i))
            .collect();
        assert_eq!(texts, ["a b", "", "c"]);
        let end = Pos { line: 2, offset: 1 };
        assert_eq!(lines.copy_text(Pos { line: 0, offset: 2 }, end), "b\n\nc");
    }
}
