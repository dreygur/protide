//! The docs panel as a selection host: each endpoint name in the list and
//! each text of the detail is a surface.

use super::DocsPanel;
use crate::components::selection::{Scroller, SelectionHost, TextSelection, site_of};

/// Text sites, each keyed by row through `surface_of`.
pub(super) const LIST_NAME: u8 = 0;
pub(super) const NAME: u8 = 1;
pub(super) const DESCRIPTION: u8 = 2;
pub(super) const URL: u8 = 3;
pub(super) const HEADER_KEY: u8 = 4;
pub(super) const HEADER_VALUE: u8 = 5;
pub(super) const BODY: u8 = 6;

impl SelectionHost for DocsPanel {
    fn text_selection(&self) -> &TextSelection {
        &self.selection
    }

    fn text_selection_mut(&mut self) -> &mut TextSelection {
        &mut self.selection
    }

    fn scroller(&self, surface: usize) -> Scroller {
        if site_of(surface) == LIST_NAME {
            return Scroller::Div(self.list_scroll.clone());
        }
        Scroller::Div(self.detail_scroll.clone())
    }
}
