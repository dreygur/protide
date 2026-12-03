//! The console as a selection host: one surface whose lines are the
//! entries, each the text of its columns in a row.

use std::borrow::Cow;

use super::{ConsoleEntry, ConsoleEntrySource, ConsolePanel};
use crate::components::selection::{Scroller, SelectableLines, SelectionHost, TextSelection};

/// The entry rows, the console's only surface.
pub(super) const CONSOLE_SURFACE: usize = 0;
/// Between two columns in a row's line.
const COLUMN_SEP: &str = " ";

/// A column of an entry row that holds selectable text.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Column {
    Time,
    Protocol,
    Method,
    Url,
    Status,
    Duration,
}

/// Socket entries carry no method.
fn is_socket(entry: &ConsoleEntry) -> bool {
    entry.protocol == "WebSocket" || entry.protocol == "Socket.IO"
}

fn status_text(entry: &ConsoleEntry) -> String {
    if entry.error.is_some() {
        return "ERR".to_string();
    }
    if entry.status == 0 {
        return "-".to_string();
    }
    entry.status.to_string()
}

fn duration_text(entry: &ConsoleEntry) -> String {
    if entry.duration_ms == 0 {
        return String::new();
    }
    format!("{}ms", entry.duration_ms)
}

/// The columns `entry` shows, in order, each with its text and the byte of
/// the row's line it starts at. An empty column takes no room in the line.
/// A team event or a message (no protocol, such as a warning) is only its
/// time and text.
pub(super) fn columns(entry: &ConsoleEntry) -> Vec<(Column, String, usize)> {
    let mut texts = vec![(Column::Time, entry.timestamp.format("%H:%M:%S").to_string())];
    if entry.source == ConsoleEntrySource::Team || entry.protocol.is_empty() {
        texts.push((Column::Url, entry.url.clone()));
    } else {
        texts.push((Column::Protocol, entry.protocol.clone()));
        if !is_socket(entry) {
            texts.push((Column::Method, entry.method.clone()));
        }
        texts.push((Column::Url, entry.url.clone()));
        texts.push((Column::Status, status_text(entry)));
        texts.push((Column::Duration, duration_text(entry)));
    }

    let mut at = 0;
    texts
        .into_iter()
        .map(|(column, text)| {
            if at > 0 && !text.is_empty() {
                at += COLUMN_SEP.len();
            }
            let start = at;
            at += text.len();
            (column, text, start)
        })
        .collect()
}

/// Every entry, one line each; those the filters hide are kept, so a
/// toggle never moves the selection, but never copied.
struct ConsoleLines<'a>(&'a ConsolePanel);

impl SelectableLines for ConsoleLines<'_> {
    fn line_count(&self) -> usize {
        self.0.entries.len()
    }

    fn line_text(&self, line: usize) -> Cow<'_, str> {
        let Some(entry) = self.0.entries.get(line) else {
            return Cow::Borrowed("");
        };
        let texts: Vec<String> = columns(entry)
            .into_iter()
            .map(|(_, text, _)| text)
            .filter(|text| !text.is_empty())
            .collect();
        Cow::Owned(texts.join(COLUMN_SEP))
    }

    fn hidden(&self, line: usize) -> bool {
        self.0
            .entries
            .get(line)
            .is_none_or(|entry| !self.0.shows(entry))
    }
}

impl SelectionHost for ConsolePanel {
    fn text_selection(&self) -> &TextSelection {
        &self.selection
    }

    fn text_selection_mut(&mut self) -> &mut TextSelection {
        &mut self.selection
    }

    fn lines(&self, _surface: usize) -> Option<Box<dyn SelectableLines + '_>> {
        Some(Box::new(ConsoleLines(self)))
    }

    fn scroller(&self, _surface: usize) -> Scroller {
        Scroller::List(self.list.clone())
    }
}
