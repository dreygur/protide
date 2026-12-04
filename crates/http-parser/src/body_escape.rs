//! Body and script lines that would read back as structure.
//!
//! The lexer ends a body at any line whose first non blank character is
//! `#`, takes a body's first line that opens with a method as a new request,
//! and ends a script at a `###` or `# @` line. The parser also drops blank
//! lines closing a body as layout. The writer prefixes such a line with `\`
//! and the reader strips it. A line already starting with `\`s before that
//! text gains one more, so the round trip is exact:
//!
//!   body text     file text
//!   # @tests  ->  \# @tests
//!   \# kept   ->  \\# kept
//!   GET x     ->  \GET x      (first body line only)
//!   (blank)   ->  \           (blank line opening or closing a body)
//!   \         ->  \\          (a line of only `\`s, anywhere)

use crate::line_kind::opens_with_method;

const ESCAPE: char = '\\';
const SEPARATOR: &str = "###";
const ANNOTATION: &str = "# @";

/// Where a line sits, which decides what the lexer would take it for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Spot {
    /// A body's first line, lexed before body mode starts.
    BodyStart,
    /// Any later body line.
    Body,
    /// A script line.
    Script,
}

fn is_structure(rest: &str, spot: Spot) -> bool {
    match spot {
        Spot::Script => rest.starts_with(SEPARATOR) || rest.starts_with(ANNOTATION),
        Spot::Body => rest.starts_with('#'),
        Spot::BodyStart => rest.starts_with('#') || opens_with_method(rest),
    }
}

/// Byte offset of the escape run when `line` is `\`s then structure after
/// its indentation, the only lines the escape touches.
fn escape_run(line: &str, spot: Spot) -> Option<usize> {
    let start = line.len() - line.trim_start().len();
    let rest = line[start..].trim_start_matches(ESCAPE);
    is_structure(rest, spot).then_some(start)
}

/// A line as written to a file.
pub(crate) fn escape(line: &str, spot: Spot) -> String {
    match escape_run(line, spot) {
        Some(at) => format!("{}{ESCAPE}{}", &line[..at], &line[at..]),
        None => line.to_string(),
    }
}

/// A line as read from a file: one `\` fewer before structure.
pub(crate) fn unescape(line: &str, spot: Spot) -> String {
    match escape_run(line, spot) {
        Some(at) if line[at..].starts_with(ESCAPE) => {
            format!("{}{}", &line[..at], &line[at + 1..])
        }
        _ => line.to_string(),
    }
}

fn body_spot(index: usize) -> Spot {
    if index == 0 {
        Spot::BodyStart
    } else {
        Spot::Body
    }
}

/// Whether `line` is `\`s then only whitespace, blank lines included.
fn is_blank_run(line: &str) -> bool {
    line.trim_start_matches(ESCAPE).trim().is_empty()
}

/// A script as written to a file.
pub(crate) fn escape_script(script: &str) -> String {
    script
        .split('\n')
        .map(|line| escape(line, Spot::Script))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A body as written to a file. A blank line opening or closing it gains a
/// `\`, so the parser does not trim it as layout.
pub(crate) fn escape_body(body: &str) -> String {
    let lines: Vec<&str> = body.split('\n').collect();
    let first = lines.iter().position(|l| !l.trim().is_empty());
    let last = lines.iter().rposition(|l| !l.trim().is_empty());
    let edge = |i: usize| first.is_none_or(|f| i < f) || last.is_none_or(|l| i > l);
    lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            if is_blank_run(line) && (edge(i) || line.starts_with(ESCAPE)) {
                format!("{ESCAPE}{line}")
            } else {
                escape(line, body_spot(i))
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A body as read from a file, from its lines as written. Blank lines
/// closing it are layout and dropped; `None` when nothing is left.
pub(crate) fn unescape_body(lines: &[String]) -> Option<String> {
    let end = lines.iter().rposition(|l| !l.trim().is_empty())? + 1;
    let body: Vec<String> = lines[..end]
        .iter()
        .enumerate()
        .map(|(i, line)| {
            if is_blank_run(line) && line.starts_with(ESCAPE) {
                line[ESCAPE.len_utf8()..].to_string()
            } else {
                unescape(line, body_spot(i))
            }
        })
        .collect();
    Some(body.join("\n"))
}
