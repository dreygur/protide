//! Colouring spans of a fixed width text, such as a URL's `{{variable}}`
//! references, without moving a glyph.

use gpui::{Hsla, StyledText, TextRun, font};
use std::ops::Range;

/// Byte ranges of the text drawn in a colour of their own, in order and
/// apart, such as a URL's `{{variable}}` references.
pub type Tints<'a> = &'a [(Range<usize>, Hsla)];

/// Runs for `len` bytes starting at byte `offset` of the whole text: `color`,
/// with each of `tints` in its own. A colour never changes a glyph's
/// width, so the cursor, selection and clicks keep their places.
fn tint_runs(offset: usize, len: usize, color: Hsla, tints: Tints) -> Vec<TextRun> {
    let run = |len: usize, color: Hsla| TextRun {
        len,
        font: font("JetBrains Mono"),
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let end = offset + len;
    let mut runs = Vec::new();
    let mut at = offset;
    for (range, tint) in tints {
        let (start, stop) = (range.start.clamp(at, end), range.end.clamp(at, end));
        if start == stop {
            continue;
        }
        if start > at {
            runs.push(run(start - at, color));
        }
        runs.push(run(stop - start, *tint));
        at = stop;
    }
    if at < end {
        runs.push(run(end - at, color));
    }
    runs
}

/// `text`, starting at byte `offset` of the whole text, as `tint_runs` paints it.
pub(super) fn styled(text: String, offset: usize, color: Hsla, tints: Tints) -> StyledText {
    let runs = tint_runs(offset, text.len(), color, tints);
    StyledText::new(text).with_runs(runs)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tint colours only its span; a line that starts inside it gets
    /// the rest, and every run together covers the line exactly.
    #[test]
    fn a_tint_colours_only_its_span() {
        let (base, tint) = (gpui::black(), gpui::red());
        let tints = [(4..12, tint)];
        let runs = |offset, len| {
            tint_runs(offset, len, base, &tints)
                .iter()
                .map(|r| (r.len, r.color))
                .collect::<Vec<_>>()
        };
        // "GET {{host}}/x": the whole line.
        assert_eq!(runs(0, 14), [(4, base), (8, tint), (2, base)]);
        // A wrapped line from byte 6 starts inside the tint.
        assert_eq!(runs(6, 8), [(6, tint), (2, base)]);
        assert_eq!(runs(0, 3), [(3, base)]);
    }
}
