//! Body lines that would read back as comments, annotations or `###`.
//!
//! The lexer ends a body at any line whose first non blank character is
//! `#`, so the writer prefixes such a line with `\` and the lexer strips
//! it. A line already starting with `\`s before its `#` gains one more, so
//! the round trip is exact:
//!
//!   body text     file text
//!   # @tests  ->  \# @tests
//!   \# kept   ->  \\# kept

const ESCAPE: char = '\\';

/// Byte offset of the escape run when `line` is `\`s then `#` after its
/// indentation, the only lines the escape touches.
fn escape_run(line: &str) -> Option<usize> {
    let start = line.len() - line.trim_start().len();
    let rest = line[start..].trim_start_matches(ESCAPE);
    rest.starts_with('#').then_some(start)
}

/// A body line as written to a file.
pub(crate) fn escape(line: &str) -> String {
    match escape_run(line) {
        Some(at) => format!("{}{ESCAPE}{}", &line[..at], &line[at..]),
        None => line.to_string(),
    }
}

/// A body line as read from a file: one `\` fewer before a `#`.
pub(crate) fn unescape(line: &str) -> String {
    match escape_run(line) {
        Some(at) if line[at..].starts_with(ESCAPE) => {
            format!("{}{}", &line[..at], &line[at + 1..])
        }
        _ => line.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{escape, unescape};

    #[test]
    fn escape_and_unescape_are_inverse() {
        for line in [
            "# a",
            "  # @tests",
            "\\# b",
            "\\\\#c",
            "plain",
            "a # b",
            "",
            "\\x",
        ] {
            assert_eq!(unescape(&escape(line)), line);
        }
    }

    #[test]
    fn only_hash_lines_change() {
        assert_eq!(escape("  # @tests"), "  \\# @tests");
        assert_eq!(escape("a # b"), "a # b");
        assert_eq!(escape("\\x"), "\\x");
        assert_eq!(unescape("\\x"), "\\x");
    }
}
