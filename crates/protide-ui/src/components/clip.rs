//! Caps on text handed to layout. Megabytes on one line (a CDP screenshot's
//! base64) freeze the UI, since GPUI lays out a whole line at once.

use std::borrow::Cow;

/// Longest run of text laid out in full.
const MAX_BODY_CHARS: usize = 10_000;

/// `text` cut to `MAX_BODY_CHARS` characters, saying how much was cut.
pub(crate) fn clip_body(text: &str) -> Cow<'_, str> {
    match text.char_indices().nth(MAX_BODY_CHARS) {
        None => Cow::Borrowed(text),
        Some((end, _)) => Cow::Owned(format!(
            "{}\n({} more bytes hidden)",
            &text[..end],
            text.len() - end
        )),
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
