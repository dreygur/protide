//! Selectable text utilities.

/// Clamps `idx` to the nearest valid UTF-8 char boundary at or before `idx`.
/// Backstop for byte offsets that may not align to a char boundary (e.g. derived
/// from a coordinate space that no longer matches the current text). Stable-Rust
/// equivalent of the unstable `str::floor_char_boundary`.
pub(crate) fn floor_char_boundary(text: &str, idx: usize) -> usize {
    let mut i = idx.min(text.len());
    while i > 0 && !text.is_char_boundary(i) {
        i -= 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    /// "日本語" - three 3-byte chars, boundaries at 0/3/6/9.
    const CJK: &str = "日本語";
    /// One combining mark, one emoji, one ASCII - boundaries at 0/1/3/7/8.
    const MIXED: &str = "e\u{0301}🎉x";

    // ── floor_char_boundary ──────────────────────────────────────────────────

    #[test]
    fn floor_snaps_back_to_the_start_of_the_character_it_lands_in() {
        for (idx, want) in [
            (0, 0),
            (1, 0),
            (2, 0),
            (3, 3),
            (4, 3),
            (5, 3),
            (6, 6),
            (9, 9),
        ] {
            assert_eq!(floor_char_boundary(CJK, idx), want, "idx {idx}");
        }
    }

    #[test]
    fn floor_clamps_offsets_past_the_end_of_the_string() {
        assert_eq!(floor_char_boundary(CJK, 9), CJK.len());
        assert_eq!(floor_char_boundary(CJK, 10), CJK.len());
        assert_eq!(floor_char_boundary(CJK, usize::MAX), CJK.len());
        assert_eq!(floor_char_boundary("", 0), 0);
        assert_eq!(floor_char_boundary("", usize::MAX), 0);
    }

    #[test]
    fn floor_always_yields_a_sliceable_offset() {
        for text in [CJK, MIXED, "", "ascii", "a\u{0301}"] {
            for idx in 0..=text.len() + 4 {
                let i = floor_char_boundary(text, idx);
                assert!(text.is_char_boundary(i), "{text:?} idx {idx} -> {i}");
                let _ = &text[..i]; // must not panic
                let _ = &text[i..];
            }
        }
    }
}
