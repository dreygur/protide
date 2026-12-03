//! A tree's rows as lines a selection covers. Copying yields the pretty
//! printed JSON behind them, not the drawn lines. The last line drops its
//! comma, so a selected block copies as valid JSON.

use std::borrow::Cow;

use serde_json::Value;

use super::JsonRow;
use super::lines::row_line_text;
use super::source::{Side, SourceLine, has_comma, row_values};
use crate::components::selectable_text::floor_char_boundary;
use crate::components::selection::{Pos, SelectableLines};

/// The rows of one tree and the value they were flattened from.
pub(crate) struct JsonLines<'a> {
    pub(crate) rows: &'a [JsonRow],
    pub(crate) value: &'a Value,
}

impl SelectableLines for JsonLines<'_> {
    fn line_count(&self) -> usize {
        self.rows.len()
    }

    fn line_text(&self, line: usize) -> Cow<'_, str> {
        self.rows.get(line).map_or(Cow::Borrowed(""), row_line_text)
    }

    fn copy_text(&self, start: Pos, end: Pos) -> String {
        let Some(last) = self.rows.len().checked_sub(1) else {
            return String::new();
        };
        let end_line = end.line.min(last);
        let values = row_values(self.value, &self.rows[..=end_line]);
        (start.line..=end_line)
            .map(|i| {
                let comma = i < end_line && has_comma(self.rows, i);
                let source = SourceLine::new(&self.rows[i], values[i], comma);
                let text = &source.text;
                let mut e = text.len();
                if i == end.line {
                    e = floor_char_boundary(text, source.offset(end.offset, Side::End));
                }
                let mut s = 0;
                if i == start.line {
                    s = floor_char_boundary(text, source.offset(start.offset, Side::Start));
                }
                text[s.min(e)..e].to_string()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use serde_json::Value;

    use super::JsonLines;
    use crate::components::json_tree::{JsonRow, flatten_json, row_line_text};
    use crate::components::selection::{Pos, SelectableLines};

    fn rows(value: &Value, folded: &[&str]) -> Vec<JsonRow> {
        let folded: HashSet<String> = folded.iter().map(|p| p.to_string()).collect();
        let mut rows = Vec::new();
        flatten_json(value, 0, None, "", &folded, &mut rows);
        rows
    }

    fn copy(value: &Value, rows: &[JsonRow], start: (usize, usize), end: (usize, usize)) -> String {
        let lines = JsonLines { rows, value };
        let pos = |(line, offset)| Pos { line, offset };
        lines.copy_text(pos(start), pos(end))
    }

    fn json(text: &str) -> Value {
        serde_json::from_str(text).expect("test JSON parses")
    }

    #[test]
    fn whole_rows_copy_their_pretty_lines_with_indent_and_commas() {
        let value = json(r#"{"id":1,"name":"ada"}"#);
        let rows = rows(&value, &[]);
        let end = row_line_text(&rows[2]).len();
        assert_eq!(
            copy(&value, &rows, (1, 0), (2, end)),
            "\"id\": 1,\n  \"name\": \"ada\""
        );
    }

    #[test]
    fn a_partial_first_and_last_line_copy_only_their_selected_part() {
        // Rows: { / "id": 1 / "name": "a"b" (shown unescaped) / }
        let value = json(r#"{"id":1,"name":"a\"b"}"#);
        let rows = rows(&value, &[]);
        assert_eq!(copy(&value, &rows, (1, 6), (2, 10)), "1,\n  \"name\": \"a");
        assert_eq!(copy(&value, &rows, (2, 9), (2, 11)), "a\\\"");
    }

    #[test]
    fn a_folded_block_copies_its_whole_subtree() {
        let value = json(r#"{"a":{"b":[1,2]},"c":3}"#);
        // Rows: { / "a": { 1 keys } / "c": 3 / }
        let rows = rows(&value, &["/a"]);
        let end = row_line_text(&rows[2]).len();
        assert_eq!(
            copy(&value, &rows, (1, 0), (2, end)),
            "\"a\": {\n    \"b\": [\n      1,\n      2\n    ]\n  },\n  \"c\": 3"
        );
    }

    #[test]
    fn a_whole_nested_object_copies_as_json_that_parses() {
        let value = json(r#"{"a":{"b":"é\n","c":[true,null]},"d":"x"}"#);
        // Rows: { / "a": { / "b" / "c": [ 2 items ] / } / "d" / }
        let rows = rows(&value, &["/a/c"]);
        let open = row_line_text(&rows[1]).len() - 1;
        let copied = copy(&value, &rows, (1, open), (4, 1));
        let parsed: Value = serde_json::from_str(&copied).expect("valid JSON");
        assert_eq!(parsed, value["a"]);
    }

    #[test]
    fn any_selection_of_a_multibyte_tree_copies_without_panicking() {
        let value = json(r#"{"a":"日本語","b":{"c":"é🎉"},"d":[1,"ü"]}"#);
        let rows = rows(&value, &["/b"]);
        for sl in 0..rows.len() + 1 {
            for el in sl..rows.len() + 1 {
                for (so, eo) in [(0, 1), (1, 2), (2, 4), (3, 99), (99, 0), (0, usize::MAX)] {
                    let _ = copy(&value, &rows, (sl, so), (el, eo));
                }
            }
        }
    }
}
