use super::text_tints::{Tints, styled};
use gpui::{Hsla, div, prelude::*, px};

/// Opacity of the accent behind selected text in an edited field.
pub const SELECTION_ALPHA: f32 = 0.25;

/// Smallest wrap width a focused field uses.
const MIN_CHARS_PER_LINE: usize = 10;

/// Order a selection from low to high and clamp it to the text.
///
/// `selection` is a **character** range (that is what `index_for_x`,
/// `find_word_*` and `char_to_byte_offset` all speak), so it must be clamped by
/// the character count. Clamping by `text.len()`, the *byte* length, lets a
/// stale selection over multibyte text stay larger than the text really is,
/// and every caller below multiplies these numbers by a width per character, so
/// the cursor and highlight get drawn past the end of the string.
fn normalized_selection(text: &str, selection: &std::ops::Range<usize>) -> (usize, usize) {
    let n = text.chars().count();
    (
        selection.start.min(selection.end).min(n),
        selection.start.max(selection.end).min(n),
    )
}

/// What a read only or edited text field draws.
pub struct TextView<'a> {
    /// The whole text; the view cuts or wraps it, never the caller.
    pub text: &'a str,
    /// Character range selected; the cursor sits at its end.
    pub selection: &'a std::ops::Range<usize>,
    /// Focused text shows the cursor and wraps; idle text is cut to fit.
    pub is_focused: bool,
    /// Size of the fixed width font, which sets the width of every char.
    pub font_size: f32,
    /// Colour of untinted text.
    pub text_color: Hsla,
    /// Shown, in `placeholder_color`, while the idle text is empty.
    pub placeholder: Option<&'a str>,
    /// Colour of `placeholder`.
    pub placeholder_color: Hsla,
    /// Idle text past this many chars ends in an ellipsis; when focused, the
    /// text wraps at this width instead.
    pub max_chars: Option<usize>,
    /// Fill behind the selected chars.
    pub selection_bg: Hsla,
    /// Horizontal pixel scroll of a single line; 0.0 for none.
    pub scroll_x: f32,
    /// Colour runs over the text, such as `{{variables}}`.
    pub tints: Tints<'a>,
}

/// Draw `view`: the text with its selection highlight and cursor.
pub fn text_view(view: TextView<'_>) -> gpui::AnyElement {
    let TextView {
        text,
        selection,
        is_focused,
        font_size,
        text_color,
        placeholder,
        placeholder_color,
        max_chars,
        selection_bg,
        scroll_x: scroll_offset_x,
        tints,
    } = view;
    let chars_per_line = max_chars.map(|m| m.max(MIN_CHARS_PER_LINE));
    use gpui::IntoElement;

    if text.is_empty() {
        if let Some(ph) = placeholder
            && !is_focused
        {
            return div()
                .flex()
                .items_center()
                .text_size(px(font_size))
                .font_family("JetBrains Mono")
                .text_color(placeholder_color)
                .child(ph.to_string())
                .into_any_element();
        }
        // Empty but focused: show the cursor
        return div()
            .flex()
            .items_center()
            .text_size(px(font_size))
            .font_family("JetBrains Mono")
            .text_color(text_color)
            .when(is_focused, |el| {
                el.child(div().w(px(1.0)).h(px(font_size + 2.0)).bg(text_color))
            })
            .into_any_element();
    }

    // Unfocused: show truncated text with ellipsis (single line)
    if !is_focused {
        let cut = max_chars
            .filter(|&max| text.chars().count() > max)
            .map(|max| {
                text.char_indices()
                    .nth(max.saturating_sub(1))
                    .map_or(text.len(), |(i, _)| i)
            });
        let shown = &text[..cut.unwrap_or(text.len())];

        return div()
            .flex()
            .items_center()
            .text_size(px(font_size))
            .font_family("JetBrains Mono")
            .text_color(text_color)
            .child(styled(shown.to_string(), 0, text_color, tints))
            .when(cut.is_some(), |el| el.child("…"))
            .into_any_element();
    }

    // Focused: show full text wrapped over several lines
    let (sel_start, sel_end) = normalized_selection(text, selection);
    let has_sel = sel_start != sel_end;
    let cursor_pos = sel_end;

    // Character width for fixed width rendering
    let char_width = font_size * 0.6;

    // If no chars_per_line specified, render single line with fixed width chars
    let cpl = match chars_per_line {
        Some(c) if c > 0 => c,
        _ => {
            // Single line with fixed width character rendering
            return div()
                .flex()
                .items_center()
                .h_full()
                .relative()
                .left(px(-scroll_offset_x))
                // Selection highlight (absolute positioned)
                .when(has_sel, |el| {
                    let sel_x = sel_start as f32 * char_width;
                    let sel_width = (sel_end - sel_start) as f32 * char_width;
                    el.child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(px(sel_x))
                            .w(px(sel_width))
                            .bg(selection_bg),
                    )
                })
                // Cursor (absolute positioned, centered vertically)
                .child(
                    div()
                        .absolute()
                        .top_1()
                        .bottom_1()
                        .left(px(cursor_pos as f32 * char_width))
                        .w(px(2.0))
                        .bg(text_color),
                )
                .child(div().text_size(px(font_size)).child(styled(
                    text.to_string(),
                    0,
                    text_color,
                    tints,
                )))
                .into_any_element();
        }
    };

    // Break text into lines
    let chars: Vec<char> = text.chars().collect();
    let mut lines: Vec<String> = Vec::new();
    let mut current_line = String::new();

    for ch in &chars {
        current_line.push(*ch);
        if current_line.chars().count() >= cpl {
            lines.push(current_line);
            current_line = String::new();
        }
    }
    if !current_line.is_empty() {
        lines.push(current_line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    // The byte each line starts at, where its tints are found.
    let line_offsets: Vec<usize> = lines
        .iter()
        .scan(0, |at, line| {
            let start = *at;
            *at += line.len();
            Some(start)
        })
        .collect();

    // Build the display over several lines with fixed width character rendering
    let line_height = font_size + 4.0;

    div()
        .flex()
        .flex_col()
        .w_full()
        .text_size(px(font_size))
        .font_family("JetBrains Mono")
        .text_color(text_color)
        .children(lines.iter().enumerate().map(|(line_idx, line_text)| {
            let line_start = line_idx * cpl;
            let line_end = line_start + line_text.chars().count();

            // Check if cursor/selection is on this line
            let cursor_on_line = !has_sel && cursor_pos >= line_start && cursor_pos <= line_end;
            let sel_intersects = has_sel && sel_start < line_end && sel_end > line_start;

            // Calculate local positions
            let local_sel_start = sel_start
                .saturating_sub(line_start)
                .min(line_text.chars().count());
            let local_sel_end = sel_end
                .saturating_sub(line_start)
                .min(line_text.chars().count());
            let local_cursor = cursor_pos
                .saturating_sub(line_start)
                .min(line_text.chars().count());

            div()
                .h(px(line_height))
                .flex()
                .items_center()
                .relative()
                // Selection highlight (absolute positioned)
                .when(sel_intersects, |el| {
                    let sel_x = local_sel_start as f32 * char_width;
                    let sel_width = (local_sel_end - local_sel_start) as f32 * char_width;
                    el.child(
                        div()
                            .absolute()
                            .top_0()
                            .bottom_0()
                            .left(px(sel_x))
                            .w(px(sel_width.max(2.0)))
                            .bg(selection_bg),
                    )
                })
                // Cursor (absolute positioned)
                .when(
                    cursor_on_line
                        || (sel_intersects && sel_end >= line_start && sel_end <= line_end),
                    |el| {
                        let cursor_x = if cursor_on_line {
                            local_cursor
                        } else {
                            local_sel_end
                        };
                        el.child(
                            div()
                                .absolute()
                                .top(px(2.0))
                                .left(px(cursor_x as f32 * char_width))
                                .w(px(2.0))
                                .h(px(font_size + 2.0))
                                .bg(text_color),
                        )
                    },
                )
                .child(div().text_size(px(font_size)).child(styled(
                    line_text.clone(),
                    line_offsets[line_idx],
                    text_color,
                    tints,
                )))
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a range from runtime values: a literal `b..a` with a > b trips
    /// clippy::reversed_empty_ranges even where reversal is the point.
    fn rng(a: usize, b: usize) -> std::ops::Range<usize> {
        a..b
    }

    /// A view of `text` with every field the tests do not vary filled in.
    fn view<'a>(
        text: &'a str,
        selection: &'a std::ops::Range<usize>,
        is_focused: bool,
        max_chars: Option<usize>,
        tints: Tints<'a>,
    ) -> TextView<'a> {
        TextView {
            text,
            selection,
            is_focused,
            font_size: 12.0,
            text_color: gpui::black(),
            placeholder: Some("placeholder"),
            placeholder_color: gpui::white(),
            max_chars,
            selection_bg: gpui::white(),
            scroll_x: 0.0,
            tints,
        }
    }

    fn render_all_shapes(text: &str, sel: std::ops::Range<usize>) {
        let tints = [(0..text.len(), gpui::red())];
        for is_focused in [true, false] {
            for max_chars in [None, Some(0), Some(1), Some(5), Some(1000)] {
                let _ = text_view(view(text, &sel, is_focused, max_chars, &tints));
            }
        }
    }

    #[test]
    fn rendering_never_panics_for_any_selection_over_multibyte_text() {
        // Selections are *character* ranges that can outrun the text after an
        // edit, so every combination has to be survivable.
        for text in ["", "ascii", "日本語", "e\u{0301}🎉x", "a b  c\td"] {
            let n = text.chars().count();
            for start in 0..n + 3 {
                for end in 0..n + 3 {
                    render_all_shapes(text, rng(start, end));
                }
            }
            render_all_shapes(text, rng(0, usize::MAX));
            render_all_shapes(text, rng(usize::MAX, 0));
        }
    }

    // FIXED: the focused render path clamped its selection with
    // `.min(text.len())`. The selection is a *character* range but `len()` is a
    // *byte* count, so over multibyte text the clamp was far too loose and a
    // stale selection drew the cursor / highlight past the end of the string
    // (every use of these numbers scales them by a width per character).
    #[test]
    fn a_selection_is_clamped_by_character_count_not_byte_length() {
        // "日本語" is 3 characters but 9 bytes.
        assert_eq!(normalized_selection("日本語", &(0..9)), (0, 3));
        assert_eq!(normalized_selection("日本語", &rng(5, 7)), (3, 3));
        assert_eq!(normalized_selection("日本語", &(1..2)), (1, 2));
        assert_eq!(normalized_selection("", &(0..4)), (0, 0));
        assert_eq!(normalized_selection("ascii", &(0..99)), (0, 5));
    }

    #[test]
    fn a_backwards_selection_is_ordered_low_to_high() {
        assert_eq!(normalized_selection("hello", &rng(4, 1)), (1, 4));
        assert_eq!(normalized_selection("hello", &(1..4)), (1, 4));
        assert_eq!(normalized_selection("hello", &rng(usize::MAX, 0)), (0, 5));
    }

    #[test]
    fn a_normalized_selection_can_always_index_the_characters_it_spans() {
        for text in ["", "ascii", "日本語", "e\u{0301}🎉x"] {
            let n = text.chars().count();
            for a in 0..n + 3 {
                for b in 0..n + 3 {
                    let (s, e) = normalized_selection(text, &rng(a, b));
                    assert!(s <= e && e <= n, "{text:?} {a}..{b} -> {s}..{e}");
                    let _: String = text.chars().skip(s).take(e - s).collect();
                }
            }
        }
    }

    #[test]
    fn truncation_of_multibyte_text_does_not_split_a_character() {
        // Exercises the `max_chars` ellipsis path, which slices by chars().take.
        for max in [0, 1, 2, 3, 10] {
            let _ = text_view(view("日本語のテキスト", &(0..0), false, Some(max), &[]));
        }
    }
}
