//! One selection over a host's surfaces: what a press, a drag and the keys
//! do to it, decided from the lines a surface supplies and the layouts it
//! painted.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::{App, FocusHandle, MouseDownEvent, Pixels, Point, Task};

use super::layouts::{Layouts, LinePaint};
use super::model::{Pos, SelectableLines, Selection, covered};
use super::text::TextLines;
use crate::components::selectable_text::floor_char_boundary;

/// Highlight strength over the theme accent.
const SELECTION_ALPHA: f32 = 0.3;

pub(crate) struct TextSelection {
    selection: Option<Selection>,
    /// The surface pressed last, which Cmd+A selects when nothing is.
    surface: Option<usize>,
    pub(super) layouts: Rc<RefCell<Layouts>>,
    /// Takes Cmd+A, Cmd+C and Escape once a surface is pressed.
    pub(super) focus: FocusHandle,
    /// While a drag is held past a surface's edge: where the mouse is, and
    /// the timer scrolling toward it.
    pub(super) autoscroll: Option<(Point<Pixels>, Task<()>)>,
}

impl TextSelection {
    /// `surface` is what Cmd+A selects before any press, for a host with
    /// one surface.
    pub(crate) fn new(surface: Option<usize>, cx: &mut App) -> Self {
        Self {
            selection: None,
            surface,
            layouts: Rc::default(),
            focus: cx.focus_handle(),
            autoscroll: None,
        }
    }

    /// The lines of plain text `surface`, as painted last frame.
    pub(crate) fn painted_lines(&self, surface: usize) -> Option<Box<dyn SelectableLines>> {
        let text = self.layouts.borrow().text(surface)?;
        Some(Box::new(TextLines::new(text.to_string())))
    }

    /// The selection, unless it covers nothing.
    fn selected(&self) -> Option<Selection> {
        self.selection.filter(|sel| !sel.is_empty())
    }

    /// The surface the selection is on, or else the one pressed last.
    pub(crate) fn surface(&self) -> Option<usize> {
        self.selection.map(|sel| sel.surface).or(self.surface)
    }

    pub(super) fn pending_surface(&self) -> Option<usize> {
        self.selection
            .filter(|sel| sel.pending)
            .map(|sel| sel.surface)
    }

    /// What line `line` of `surface` needs to render selectable.
    pub(crate) fn paint(
        &self,
        surface: usize,
        line: usize,
        colors: &crate::theme::Colors,
    ) -> LinePaint {
        let covered = self
            .selected()
            .filter(|sel| sel.surface == surface)
            .and_then(|sel| {
                let (start, end) = sel.ordered();
                covered(start, end, line)
            });
        LinePaint::new(
            (surface, line),
            covered,
            colors.accent.opacity(SELECTION_ALPHA),
            self.layouts.clone(),
        )
    }

    fn hit(
        &self,
        surface: usize,
        point: Point<Pixels>,
        lines: &dyn SelectableLines,
    ) -> Option<Pos> {
        let (line, offset) = self.layouts.borrow().hit(surface, point)?;
        if line >= lines.line_count() {
            return None;
        }
        let offset = floor_char_boundary(&lines.line_text(line), offset);
        Some(Pos { line, offset })
    }

    /// What a left press on `surface` selects: a caret, a shift+click
    /// extension, a word on a double click, the line on a triple.
    pub(super) fn pressed(
        &self,
        surface: usize,
        event: &MouseDownEvent,
        lines: &dyn SelectableLines,
    ) -> Option<Selection> {
        let at = self.hit(surface, event.position, lines)?;
        let held = self.selection.filter(|sel| sel.surface == surface);
        Some(match (event.click_count, held) {
            (1, Some(held)) if event.modifiers.shift => held.extend(at),
            (1, _) => Selection::caret(surface, at),
            (2, _) => Selection::word(surface, at, lines),
            _ => Selection::line(surface, at, lines),
        })
    }

    /// The held selection with its head moved under `point`, if that
    /// changes it.
    pub(super) fn dragged(
        &self,
        point: Point<Pixels>,
        lines: &dyn SelectableLines,
    ) -> Option<Selection> {
        let held = self.selection.filter(|sel| sel.pending)?;
        let head = self.hit(held.surface, point, lines)?;
        let mut moved = held;
        moved.set_head(head, lines);
        (moved != held).then_some(moved)
    }

    pub(super) fn set(&mut self, selection: Selection) {
        self.surface = Some(selection.surface);
        self.selection = Some(selection);
    }

    /// Ends a drag; says whether one was held.
    pub(super) fn release(&mut self) -> bool {
        match &mut self.selection {
            Some(sel) if sel.pending => {
                sel.pending = false;
                true
            }
            _ => false,
        }
    }

    pub(super) fn all(surface: usize, lines: &dyn SelectableLines) -> Option<Selection> {
        let last = lines.line_count().checked_sub(1)?;
        let end = Pos {
            line: last,
            offset: lines.line_text(last).len(),
        };
        Some(Selection::range(surface, Pos::default(), end))
    }

    /// Says whether there was anything to clear.
    pub(crate) fn clear(&mut self) -> bool {
        self.selection.take().is_some()
    }

    /// Forgets every surface `keep` rejects, such as an evicted message.
    pub(crate) fn retain_surfaces(&mut self, keep: impl Fn(usize) -> bool) {
        self.selection.take_if(|sel| !keep(sel.surface));
        self.surface.take_if(|surface| !keep(*surface));
    }

    /// What copying the selection yields, if it covers anything.
    pub(super) fn text(&self, lines: &dyn SelectableLines) -> Option<String> {
        let (start, end) = self.selected()?.ordered();
        Some(lines.copy_text(start, end)).filter(|text| !text.is_empty())
    }

    /// Lines `first..first + old` of `surface` became `new` lines, as a
    /// fold does. A selection touching them goes; one below them moves.
    pub(crate) fn lines_replaced(&mut self, surface: usize, first: usize, old: usize, new: usize) {
        let Some(sel) = self.selection.as_mut().filter(|sel| sel.surface == surface) else {
            return;
        };
        let (start, end) = sel.ordered();
        if end.line < first {
            return;
        }
        if start.line < first + old {
            self.selection = None;
            return;
        }
        sel.shift(old, new);
    }
}
