//! The text layouts every line painted in the last frame, for exact hit
//! testing (the way Zed's markdown keeps a `TextLayout` per rendered line).
//! A line off screen, such as a virtualized row, has no entry: it was not
//! painted, so its layout holds no position.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    Bounds, Div, HighlightStyle, Hsla, Pixels, Point, SharedString, StyledText, TextLayout,
    combine_highlights,
};

use crate::components::selectable_text::floor_char_boundary;

/// Keeps a hit inside the last pixel row of a layout, which
/// `index_for_position` would place below it.
const EDGE_INSET: f32 = 0.5;

/// One run of a line's text, starting at byte `at` of the line.
struct Piece {
    at: usize,
    layout: TextLayout,
}

struct Painted {
    bounds: Bounds<Pixels>,
    pieces: Rc<RefCell<Vec<Piece>>>,
}

/// How far `point` is from `bounds` vertically, then horizontally.
fn distance(bounds: Bounds<Pixels>, point: Point<Pixels>) -> (f32, f32) {
    let gap = |p: Pixels, lo: Pixels, hi: Pixels| f32::from((lo - p).max(p - hi)).max(0.0);
    (
        gap(point.y, bounds.top(), bounds.bottom()),
        gap(point.x, bounds.left(), bounds.right()),
    )
}

fn nearer(a: (f32, f32), b: (f32, f32)) -> std::cmp::Ordering {
    a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
}

/// The character boundary of `layout` nearest `point`, the way an editor
/// places a caret. gpui's `index_for_position` takes the character under
/// the point, and its `closest_index_for_x` gives the end of the line for
/// any point on the last character, so the midpoint is measured here.
fn closest_index(layout: &TextLayout, point: Point<Pixels>) -> usize {
    let ix = match layout.index_for_position(point) {
        Ok(ix) => ix,
        Err(ix) => return ix,
    };
    let text = layout.text();
    let Some(ch) = text.get(ix..).and_then(|rest| rest.chars().next()) else {
        return ix;
    };
    let next = ix + ch.len_utf8();
    match (
        layout.position_for_index(ix),
        layout.position_for_index(next),
    ) {
        (Some(from), Some(to)) if point.x - from.x > to.x - point.x => next,
        _ => ix,
    }
}

/// Lines painted last frame, by (surface, line), and the text of each
/// plain text surface painted with them.
#[derive(Default)]
pub(super) struct Layouts {
    lines: BTreeMap<(usize, usize), Painted>,
    texts: BTreeMap<usize, SharedString>,
}

impl Layouts {
    pub(super) fn clear(&mut self) {
        self.lines.clear();
        self.texts.clear();
    }

    pub(super) fn record_text(&mut self, surface: usize, text: SharedString) {
        self.texts.insert(surface, text);
    }

    /// The text of plain text `surface`, while it is painted.
    pub(super) fn text(&self, surface: usize) -> Option<SharedString> {
        self.texts.get(&surface).cloned()
    }

    /// The line of `surface` nearest `point` and the byte of it under
    /// `point`, as rendered. Past either end of the text it lands on that end.
    pub(super) fn hit(&self, surface: usize, point: Point<Pixels>) -> Option<(usize, usize)> {
        let (&(_, line), painted) = self
            .lines
            .range((surface, 0)..=(surface, usize::MAX))
            .min_by(|(_, a), (_, b)| {
                nearer(distance(a.bounds, point), distance(b.bounds, point))
            })?;
        let pieces = painted.pieces.borrow();
        let piece = pieces.iter().min_by(|a, b| {
            nearer(
                distance(a.layout.bounds(), point),
                distance(b.layout.bounds(), point),
            )
        })?;
        let bounds = piece.layout.bounds();
        let bottom = (bounds.bottom() - gpui::px(EDGE_INSET)).max(bounds.top());
        let inside = gpui::point(point.x, point.y.clamp(bounds.top(), bottom));
        Some((line, piece.at + closest_index(&piece.layout, inside)))
    }
}

/// One line as it renders: the part of it the selection covers is
/// highlighted, and its layouts are recorded once laid out.
pub(crate) struct LinePaint {
    key: (usize, usize),
    covered: Option<(usize, usize)>,
    color: Hsla,
    pieces: Rc<RefCell<Vec<Piece>>>,
    layouts: Rc<RefCell<Layouts>>,
}

impl LinePaint {
    pub(super) fn new(
        key: (usize, usize),
        covered: Option<(usize, usize)>,
        color: Hsla,
        layouts: Rc<RefCell<Layouts>>,
    ) -> Self {
        Self {
            key,
            covered,
            color,
            pieces: Rc::default(),
            layouts,
        }
    }

    /// `text`, which starts at byte `at` of the line, highlighted where
    /// selected. The text may be cut shorter than the line, so the range is
    /// clamped to it.
    pub(crate) fn text(&self, text: impl Into<SharedString>, at: usize) -> StyledText {
        self.styled(text, at, Vec::new())
    }

    /// `text` as `text` paints it, coloured by `styles`: sorted, apart byte
    /// ranges of the text, such as a syntax highlighter's.
    pub(crate) fn styled(
        &self,
        text: impl Into<SharedString>,
        at: usize,
        styles: Vec<(Range<usize>, HighlightStyle)>,
    ) -> StyledText {
        let text = text.into();
        let selected = self.covered.and_then(|(s, e)| {
            let s = floor_char_boundary(&text, s.saturating_sub(at));
            let e = floor_char_boundary(&text, e.saturating_sub(at));
            let highlight = HighlightStyle {
                background_color: Some(self.color),
                ..Default::default()
            };
            (s < e).then_some((s..e, highlight))
        });
        let styled = StyledText::new(text).with_highlights(combine_highlights(styles, selected));
        self.pieces.borrow_mut().push(Piece {
            at,
            layout: styled.layout().clone(),
        });
        styled
    }

    /// `row`, the element holding this line, recording the line's layouts
    /// once its children are laid out and placed.
    pub(crate) fn track(&self, row: Div) -> Div {
        let key = self.key;
        let pieces = self.pieces.clone();
        let layouts = self.layouts.clone();
        row.on_children_prepainted(move |children, _, _| {
            let Some(bounds) = children.into_iter().reduce(|a, b| a.union(&b)) else {
                return;
            };
            let pieces = pieces.clone();
            layouts
                .borrow_mut()
                .lines
                .insert(key, Painted { bounds, pieces });
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::LinePaint;

    /// Moved from `render_selectable_json_value`, then `sel_text`.
    #[test]
    fn every_offset_pair_highlights_a_span_without_panicking() {
        let layouts = Rc::new(RefCell::new(super::Layouts::default()));
        for text in ["日本語", "e\u{0301}🎉x", "", "ascii"] {
            for at in 0..3 {
                for s in 0..=text.len() + 4 {
                    for e in 0..=text.len() + 4 {
                        let paint =
                            LinePaint::new((0, 0), Some((s, e)), gpui::white(), layouts.clone());
                        let _ = paint.text(text, at);
                    }
                }
            }
        }
    }
}
