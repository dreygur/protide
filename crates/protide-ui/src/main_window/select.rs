//! The main window as a selection host: the texts it draws itself, outside
//! any panel, are its surfaces.

use gpui::{Context, IntoElement, SharedString};

use super::MainWindow;
use crate::components::selection::{Scroller, SelectionHost, TextSelection, selectable};

/// Text surfaces, none of which scrolls.
pub(super) const PAIRING_CODE: usize = 0;
pub(super) const SYNC_ERROR: usize = 1;
pub(super) const RESPONSE_ERROR: usize = 2;
pub(super) const SYNC_FOLDER: usize = 3;

impl MainWindow {
    /// `value` as text surface `surface`, selectable.
    pub(super) fn text<T: Into<SharedString>>(
        &self,
        surface: usize,
        value: T,
        cx: &Context<Self>,
    ) -> impl IntoElement + use<T> {
        selectable(&self.selection, surface, value, cx)
    }
}

impl SelectionHost for MainWindow {
    fn text_selection(&self) -> &TextSelection {
        &self.selection
    }

    fn text_selection_mut(&mut self) -> &mut TextSelection {
        &mut self.selection
    }

    fn scroller(&self, _surface: usize) -> Scroller {
        Scroller::None
    }
}
