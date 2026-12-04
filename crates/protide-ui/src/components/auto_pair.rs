//! Bracket and quote pairing plus JSON formatting for the code editors.
//! Offsets are UTF-8 bytes, the unit `InputState` selections use.

use std::ops::Range;

const PAIRS: [(char, char); 6] = [
    ('{', '}'),
    ('[', ']'),
    ('(', ')'),
    ('"', '"'),
    ('\'', '\''),
    ('`', '`'),
];
/// Matches the default `TabSize` of gpui-component's code editor.
const INDENT: &str = "  ";

/// Replace `range` with `text`, then select `cursor`.
#[derive(Debug, PartialEq)]
pub(super) struct Edit {
    pub(super) range: Range<usize>,
    pub(super) text: String,
    pub(super) cursor: Range<usize>,
}

fn closer(open: char) -> Option<char> {
    PAIRS.iter().find(|(o, _)| *o == open).map(|(_, c)| *c)
}

fn is_quote(c: char) -> bool {
    matches!(c, '"' | '\'' | '`')
}

fn is_closer(c: char) -> bool {
    PAIRS.iter().any(|(_, close)| *close == c)
}

fn caret(at: usize) -> Range<usize> {
    at..at
}

/// A pair opens only where a value could end, so typing in front of a word
/// stays plain.
fn opens_before(next: Option<char>) -> bool {
    next.is_none_or(|c| c.is_whitespace() || is_closer(c) || matches!(c, ',' | ':' | ';'))
}

/// A quote right after a word or a backslash is an apostrophe or an escape.
fn quote_allowed(prev: Option<char>) -> bool {
    prev.is_none_or(|c| !c.is_alphanumeric() && c != '\\')
}

/// The edit for typing `typed` over `sel`: wrap a selection, step over a
/// closer already in place, or insert the pair.
pub(super) fn on_char(text: &str, sel: Range<usize>, typed: char) -> Option<Edit> {
    let close = closer(typed);
    if !sel.is_empty() {
        let close = close?;
        return Some(Edit {
            text: format!("{typed}{}{close}", &text[sel.clone()]),
            cursor: sel.start + 1..sel.end + 1,
            range: sel,
        });
    }

    let at = sel.start;
    let after = at + typed.len_utf8();
    let next = text[at..].chars().next();
    let prev = text[..at].chars().next_back();
    if is_closer(typed) && next == Some(typed) {
        return Some(Edit {
            range: caret(at),
            text: String::new(),
            cursor: caret(after),
        });
    }

    let close = close?;
    if !opens_before(next) || (is_quote(typed) && !quote_allowed(prev)) {
        return None;
    }
    Some(Edit {
        range: caret(at),
        text: format!("{typed}{close}"),
        cursor: caret(after),
    })
}

/// The open and close characters around a bare caret, when they pair.
fn pair_around(text: &str, sel: &Range<usize>) -> Option<(char, char)> {
    if !sel.is_empty() {
        return None;
    }
    let open = text[..sel.start].chars().next_back()?;
    let close = closer(open)?;
    text[sel.start..]
        .starts_with(close)
        .then_some((open, close))
}

/// Backspace inside an empty pair removes both halves.
pub(super) fn on_backspace(text: &str, sel: Range<usize>) -> Option<Edit> {
    let (open, close) = pair_around(text, &sel)?;
    let start = sel.start - open.len_utf8();
    Some(Edit {
        range: start..sel.start + close.len_utf8(),
        text: String::new(),
        cursor: caret(start),
    })
}

/// Enter between a bracket pair opens an indented line and pushes the
/// closer onto its own line.
pub(super) fn on_enter(text: &str, sel: Range<usize>) -> Option<Edit> {
    let (open, _) = pair_around(text, &sel)?;
    if is_quote(open) {
        return None;
    }

    let line_start = text[..sel.start].rfind('\n').map_or(0, |i| i + 1);
    let indent: String = text[line_start..]
        .chars()
        .take_while(|c| matches!(c, ' ' | '\t'))
        .collect();
    let inner = format!("\n{indent}{INDENT}");
    let at = sel.start + inner.len();
    Some(Edit {
        range: caret(sel.start),
        text: format!("{inner}\n{indent}"),
        cursor: caret(at),
    })
}

fn newline(out: &mut String, depth: usize) {
    out.push('\n');
    out.push_str(&INDENT.repeat(depth));
}

fn copy_string(chars: &mut impl Iterator<Item = char>, out: &mut String) {
    let mut escaped = false;
    for c in chars.by_ref() {
        out.push(c);
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == '"' {
            return;
        }
    }
}

/// Indents valid JSON again, token by token. Values keep their exact spelling,
/// which a parse and print round trip through `f64` would not. `None` when
/// `text` is not JSON.
pub(super) fn format_json(text: &str) -> Option<String> {
    serde_json::from_str::<serde::de::IgnoredAny>(text).ok()?;

    let mut out = String::with_capacity(text.len() * 2);
    let mut depth = 0;
    let mut opened = false;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            continue;
        }
        if matches!(c, '}' | ']') {
            depth -= 1;
            if !opened {
                newline(&mut out, depth);
            }
            opened = false;
            out.push(c);
            continue;
        }
        if opened {
            newline(&mut out, depth);
            opened = false;
        }
        match c {
            '{' | '[' => {
                out.push(c);
                depth += 1;
                opened = true;
            }
            ',' => {
                out.push(c);
                newline(&mut out, depth);
            }
            ':' => out.push_str(": "),
            '"' => {
                out.push(c);
                copy_string(&mut chars, &mut out);
            }
            _ => out.push(c),
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::{Edit, format_json, on_backspace, on_char, on_enter};

    /// Applies `edit` to `text` and marks the caret with `|`.
    fn run(text: &str, edit: Option<Edit>) -> Option<String> {
        let edit = edit?;
        let mut out = text.to_string();
        out.replace_range(edit.range, &edit.text);
        out.insert(edit.cursor.end, '|');
        Some(out)
    }

    fn typed(text: &str, at: usize, c: char) -> Option<String> {
        run(text, on_char(text, at..at, c))
    }

    #[test]
    fn an_opener_or_quote_inserts_its_pair() {
        assert_eq!(typed("", 0, '{').as_deref(), Some("{|}"));
        assert_eq!(typed("[]", 1, '"').as_deref(), Some("[\"|\"]"));
        assert_eq!(typed("a, ", 3, '(').as_deref(), Some("a, (|)"));
    }

    #[test]
    fn no_pair_opens_in_front_of_a_word_or_a_quote_after_one() {
        assert_eq!(typed("abc", 0, '{'), None);
        assert_eq!(typed("don", 3, '\''), None);
        assert_eq!(typed("\\", 1, '"'), None);
    }

    #[test]
    fn typing_a_closer_steps_over_the_one_in_place() {
        assert_eq!(typed("{}", 1, '}').as_deref(), Some("{}|"));
        assert_eq!(typed("\"a\"", 2, '"').as_deref(), Some("\"a\"|"));
        assert_eq!(typed("{", 1, '}'), None);
    }

    #[test]
    fn an_opener_wraps_the_selection_and_keeps_it_selected() {
        let edit = on_char("say hi", 4..6, '"').unwrap();
        assert_eq!(edit.text, "\"hi\"");
        assert_eq!(edit.cursor, 5..7);
        assert_eq!(on_char("say hi", 4..6, '}'), None);
    }

    #[test]
    fn backspace_in_an_empty_pair_deletes_both_halves() {
        assert_eq!(run("{}", on_backspace("{}", 1..1)).as_deref(), Some("|"));
        assert_eq!(on_backspace("{a}", 2..2), None);
    }

    #[test]
    fn enter_between_brackets_indents_and_moves_the_closer_down() {
        let text = "  {}";
        assert_eq!(
            run(text, on_enter(text, 3..3)).as_deref(),
            Some("  {\n    |\n  }")
        );
        assert_eq!(on_enter("\"\"", 1..1), None);
    }

    #[test]
    fn format_reindents_json_and_keeps_every_value_as_typed() {
        let src = r#"{"a":[1.10,1e3,{}],"b":"x, \"y\": {z}","c":[]}"#;
        let want = "{\n  \"a\": [\n    1.10,\n    1e3,\n    {}\n  ],\n  \"b\": \"x, \\\"y\\\": {z}\",\n  \"c\": []\n}";
        assert_eq!(format_json(src).as_deref(), Some(want));
        assert_eq!(format_json("{\"a\": {{token}}}"), None);
    }
}
