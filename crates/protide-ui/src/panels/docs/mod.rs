use crate::components::selection::TextSelection;
use crate::panels::explorer::{CollectionItem, ExplorerPanel};
use gpui::{Context, Entity, ScrollHandle};
use std::path::PathBuf;

mod detail;
pub mod render;
mod select;

pub struct DocsPanel {
    pub(super) explorer: Option<Entity<ExplorerPanel>>,
    pub(super) selected_path: Option<PathBuf>,
    pub(super) list_scroll: ScrollHandle,
    pub(super) detail_scroll: ScrollHandle,
    /// Over the endpoint names and the detail's texts
    pub(super) selection: TextSelection,
}

impl DocsPanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            explorer: None,
            selected_path: None,
            list_scroll: ScrollHandle::new(),
            detail_scroll: ScrollHandle::new(),
            selection: TextSelection::new(None, cx),
        }
    }

    pub fn set_explorer(&mut self, explorer: Entity<ExplorerPanel>) {
        self.explorer = Some(explorer);
    }

    pub(super) fn flatten(items: &[CollectionItem], depth: usize) -> Vec<(CollectionItem, usize)> {
        let mut out = Vec::new();
        for item in items {
            out.push((item.clone(), depth));
            if item.is_folder {
                out.extend(Self::flatten(&item.children, depth + 1));
            }
        }
        out
    }
}
