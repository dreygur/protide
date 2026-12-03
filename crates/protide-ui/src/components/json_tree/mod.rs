//! JSON tree rows shared by the response panel and the message log.

use std::rc::Rc;

use gpui::App;

pub(crate) const GUTTER_W: f32 = 44.0;
pub(crate) const INDENT_W: f32 = 16.0;
pub(crate) const CHEVRON_W: f32 = 16.0;
pub(crate) const ROW_H: f32 = 20.0;
pub(crate) const ROW_FONT: f32 = crate::theme::CODE_FONT_SIZE;
pub(crate) const GUTTER_FONT: f32 = 11.0;
// Strings longer than COLLAPSE_CHARS get a "show more" toggle in wrap mode.
pub(crate) const COLLAPSE_CHARS: usize = 300;

mod copy_menu;
mod lines;
mod model;
mod row;
mod row_content;
mod select;
mod source;

pub(crate) use copy_menu::{copy_items, with_copy_menu};
#[cfg(test)]
pub(crate) use lines::row_line_text;
pub use model::{JsonRow, PrimVal, RowKind, flatten_json};
pub(crate) use model::{nested_paths, row_count, toggle_fold};
pub(crate) use row::render_json_row;
pub(crate) use select::JsonLines;

type PathAction = Rc<dyn Fn(String, &mut App)>;

/// What a row's clicks change, so each panel keeps its own fold state.
#[derive(Clone)]
pub(crate) struct JsonRowActions {
    /// Folds or unfolds the block at a path.
    pub(crate) fold: PathAction,
    /// Shows or cuts short the long string of the leaf at a path.
    pub(crate) expand: PathAction,
}

/// Whether rows lead with their line number.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Gutter {
    LineNumbers,
    Hidden,
}

/// How a tree lays out every row.
#[derive(Clone, Copy)]
pub(crate) struct RowLayout {
    /// Variable height rows that wrap, rather than one fixed height line each.
    pub(crate) wrap: bool,
    pub(crate) gutter: Gutter,
}
