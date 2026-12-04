use crate::components::selection::TextSelection;
use crate::panels::explorer::{CollectionItem, ExplorerPanel};
use gpui::{Context, Entity, ScrollHandle};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

mod detail;
pub mod render;
mod select;

/// The selected endpoint, parsed once and parsed again only when its file
/// changes on disk, not on every frame.
pub(super) struct Detail {
    pub(super) path: PathBuf,
    /// Which request of the file, 0 for a single request file.
    pub(super) index: usize,
    modified: Option<SystemTime>,
    pub(super) request: Result<http_parser::Request, &'static str>,
}

/// Said for an empty file: not an error, so it is drawn muted.
pub(super) const NO_REQUESTS: &str = "No requests in file";

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// Request `index` of the file at `path`, or what to say instead.
fn load_request(path: &Path, index: usize) -> Result<http_parser::Request, &'static str> {
    let source = std::fs::read_to_string(path).map_err(|_| "Failed to read file")?;
    let requests = http_parser::parse(&source).map_err(|_| "Failed to parse")?;
    requests.into_iter().nth(index).ok_or(NO_REQUESTS)
}

impl Detail {
    fn load(path: PathBuf, index: usize) -> Self {
        Self {
            modified: modified(&path),
            request: load_request(&path, index),
            path,
            index,
        }
    }
}

pub struct DocsPanel {
    pub(super) explorer: Option<Entity<ExplorerPanel>>,
    pub(super) detail: Option<Detail>,
    pub(super) list_scroll: ScrollHandle,
    pub(super) detail_scroll: ScrollHandle,
    /// Over the endpoint names and the detail's texts
    pub(super) selection: TextSelection,
}

impl DocsPanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            explorer: None,
            detail: None,
            list_scroll: ScrollHandle::new(),
            detail_scroll: ScrollHandle::new(),
            selection: TextSelection::new(None, cx),
        }
    }

    pub fn set_explorer(&mut self, explorer: Entity<ExplorerPanel>) {
        self.explorer = Some(explorer);
    }

    /// Show request `index` of the file at `path`.
    pub(super) fn select(&mut self, path: PathBuf, index: usize) {
        self.detail = Some(Detail::load(path, index));
    }

    /// Parse the selected file again if it changed since it was read.
    pub(super) fn refresh_detail(&mut self) {
        if let Some(detail) = &self.detail
            && detail.modified != modified(&detail.path)
        {
            self.select(detail.path.clone(), detail.index);
        }
    }

    /// Every row of the list: folders, files, and the requests of a file
    /// holding several, so each one is reachable.
    pub(super) fn flatten(items: &[CollectionItem], depth: usize) -> Vec<(CollectionItem, usize)> {
        let mut out = Vec::new();
        for item in items {
            out.push((item.clone(), depth));
            out.extend(Self::flatten(&item.children, depth + 1));
        }
        out
    }
}
