//! The one text selection engine every read only surface uses: click,
//! drag, shift+click, double click word, triple click line, autoscroll past
//! the edge, Cmd+A, Cmd+C, Escape. A surface supplies its lines through
//! `SelectableLines` and renders each through a `LinePaint`.

mod engine;
mod host;
mod label;
mod layouts;
mod model;
mod text;

pub(crate) use engine::TextSelection;
pub(crate) use host::{Scroller, SelectionHost, on_press, selection_root, selection_text};
pub(crate) use label::{
    copy_menu, line_rows, plain_click, selectable, selectable_code, selectable_text, selected_on,
    site_of, surface_of,
};
pub(crate) use layouts::LinePaint;
pub(crate) use model::{Pos, SelectableLines};
pub(crate) use text::TextLines;

#[cfg(test)]
mod tests;
