//! The sidebar views: the workspace file tree, request history and
//! environments, one at a time, plus the title bar environment picker.

use log::{error, info, warn};

use crate::main_window::{MainWindow, SidebarView};
use gpui::{
    Context, Entity, EventEmitter, FocusHandle, Pixels, Point, Subscription, WeakEntity, prelude::*,
};
use std::fs;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;

use super::file_dialog::{self, Pick};
use super::history::{HistoryEntry, RequestHistory};
use super::request::RequestPanel;
use crate::components::icons::{
    ICON_ARROW_DOWN, ICON_BRACES, ICON_CHEVRON_DOWN, ICON_CHEVRON_RIGHT, ICON_CHEVRON_UP,
    ICON_CLOSE, ICON_COPY, ICON_EDIT, ICON_ELLIPSIS, ICON_EXPORT, ICON_FILE, ICON_FOLDER,
    ICON_FOLDER_OPEN, ICON_INFO, ICON_LG, ICON_LINK, ICON_MD, ICON_PLAY, ICON_PLUS, ICON_REFRESH,
    ICON_SETTINGS, ICON_SM, ICON_TIMER, ICON_TRASH, icon,
};
use crate::components::tooltip_text;
use crate::components::{ActionRow, icon_btn, render_text_view_with_max_scrolled};
use crate::last_paths;
use crate::theme;
use http_parser::Protocol;
use protide_core::models::{Environment, EnvironmentState};

pub mod env;
pub mod env_input;
mod file_create;
pub mod history;
mod import_write;
pub mod init;
mod input_mouse;
pub mod render;
mod render_context_menu;
pub mod render_env;
pub mod render_env_editor;
mod render_env_hints;
mod render_env_picker;
mod render_header;
pub mod render_history;
pub mod render_inputs;
mod render_new_env;
pub mod render_tree;
pub mod render_tree_row;
#[cfg(test)]
mod tests_gpui;
pub mod tree_nav;
pub mod tree_ops;
pub mod tree_scan;
pub mod util;
pub mod workspace;
pub mod workspace_io;

/// Represents an item in the collection tree (either a folder or a .http file)
#[derive(Clone, Debug)]
pub struct CollectionItem {
    /// Display name
    pub name: String,
    /// Full path to the item
    pub path: PathBuf,
    /// Whether this is a folder
    pub is_folder: bool,
    /// Children (for folders)
    pub children: Vec<CollectionItem>,
    /// HTTP method (for .http files, parsed from first line)
    pub method: Option<String>,
    /// Whether this folder (or multi request file) is expanded
    pub expanded: bool,
    /// Which request of the file this row loads, for the rows listed under a
    /// multi request file
    pub request_index: Option<usize>,
}

impl CollectionItem {
    pub fn is_expandable(&self) -> bool {
        self.is_folder || !self.children.is_empty()
    }
}

/// A deferred change to the explorer, such as a load waiting on the unsaved
/// edits prompt.
pub type ExplorerAction = Box<dyn FnOnce(&mut ExplorerPanel, &mut Context<ExplorerPanel>)>;

/// Edit target for environment variable editor
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EnvEditTarget {
    VarKey(usize),
    VarValue(usize),
    NewEnvName,
}

/// What the explorer asks of the window around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExplorerEvent {
    /// Switch the aside (and the rail) to this view.
    ShowView(SidebarView),
}

/// The sidebar views and the environment picker.
pub struct ExplorerPanel {
    pub(super) request_panel: Option<Entity<RequestPanel>>,
    /// The view this panel draws. `ApiExplorer` belongs to `DocsPanel`, which
    /// the window shows instead.
    pub(super) view: SidebarView,
    /// The Collections header "..." menu.
    pub(super) collections_menu_open: bool,
    pub(super) workspace_path: Option<PathBuf>,
    pub(super) workspace_watcher: Option<Rc<protide_core::workspace::Workspace>>,
    pub(super) collection_items: Vec<CollectionItem>,
    pub(super) env_state: EnvironmentState,
    pub(super) env_dropdown_open: bool,
    pub(super) active_edit: Option<EnvEditTarget>,
    pub(super) edit_selection: Range<usize>,
    pub(super) edit_focus: FocusHandle,
    pub(super) new_env_name: String,
    pub(super) show_new_env_input: bool,
    pub(super) edit_undo_stack: std::collections::VecDeque<(EnvEditTarget, String, Range<usize>)>,
    pub(super) edit_redo_stack: std::collections::VecDeque<(EnvEditTarget, String, Range<usize>)>,
    pub(super) edit_is_selecting: bool,
    pub(super) edit_input_origins: std::collections::HashMap<EnvEditTarget, f32>,
    pub(super) edit_scroll_offsets: std::collections::HashMap<EnvEditTarget, f32>,
    pub(super) edit_input_widths: std::collections::HashMap<EnvEditTarget, f32>,
    pub(super) _edit_blur_sub: Option<Subscription>,
    pub(super) selected_item: Option<PathBuf>,
    /// Request row selected under `selected_item` when that file lists several
    pub(super) selected_request: Option<usize>,
    pub(super) context_menu: Option<(PathBuf, Point<Pixels>)>,
    pub(super) renaming_item: Option<PathBuf>,
    pub(super) rename_text: String,
    pub(super) rename_selection: std::ops::Range<usize>,
    pub(super) rename_is_selecting: bool,
    pub(super) rename_input_origin: f32,
    pub(super) env_col_key_w: f32,
    pub(super) env_col_drag: Option<(f32, f32)>,
    pub(super) env_row_drag: Option<(usize, f32)>,
    pub(super) env_row_drag_over: Option<usize>,
    pub(super) main_window: WeakEntity<MainWindow>,
    pub(super) panel_bounds: gpui::Bounds<Pixels>,
    pub(super) history_scroll: gpui::ScrollHandle,
    /// Over each history row's URL and status
    pub(super) history_selection: crate::components::selection::TextSelection,
    /// Paths written by incoming P2P sync - skip broadcasting back to avoid echo
    pub sync_skip_paths: std::collections::HashSet<PathBuf>,
}

impl EventEmitter<ExplorerEvent> for ExplorerPanel {}

impl ExplorerPanel {
    /// Get the current environment state for variable substitution
    pub fn env_state(&self) -> &EnvironmentState {
        &self.env_state
    }

    /// The view this panel draws.
    pub fn view(&self) -> SidebarView {
        self.view
    }

    /// Draw `view`. The window calls this when the rail switches.
    pub fn set_view(&mut self, view: SidebarView, cx: &mut Context<Self>) {
        self.view = view;
        self.env_dropdown_open = false;
        self.collections_menu_open = false;
        cx.notify();
    }

    /// Switch to `view` and ask the window to show it on the rail too.
    pub(super) fn show_view(&mut self, view: SidebarView, cx: &mut Context<Self>) {
        self.set_view(view, cx);
        cx.emit(ExplorerEvent::ShowView(view));
    }

    /// Return the open workspace path (if any).
    pub fn workspace_path(&self) -> Option<&PathBuf> {
        self.workspace_path.as_ref()
    }

    /// Collect all expanded folder paths from the collection tree.
    pub fn collect_expanded(&self) -> Vec<PathBuf> {
        fn gather(items: &[CollectionItem], out: &mut Vec<PathBuf>) {
            for item in items {
                if item.is_expandable() && item.expanded {
                    out.push(item.path.clone());
                    gather(&item.children, out);
                }
            }
        }
        let mut result = Vec::new();
        gather(&self.collection_items, &mut result);
        result
    }

    /// Mark the given folder paths as expanded (call after rescanning the tree).
    pub(super) fn apply_expanded(&mut self, paths: &[PathBuf]) {
        fn mark(items: &mut [CollectionItem], paths: &[PathBuf]) {
            for item in items.iter_mut() {
                if item.is_expandable() {
                    if paths.contains(&item.path) {
                        item.expanded = true;
                    }
                    mark(&mut item.children, paths);
                }
            }
        }
        mark(&mut self.collection_items, paths);
    }

    pub fn collection_items(&self) -> &[CollectionItem] {
        &self.collection_items
    }

    /// Set a variable in the active environment (for @set extraction)
    pub fn set_env_variable(&mut self, name: &str, value: &str, cx: &mut Context<Self>) {
        if let Some(env) = self.env_state.active_mut() {
            env.set(name, value);
            self.persist_envs();
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_env_edit_target_var_key() {
        let target = EnvEditTarget::VarKey(0);
        assert_eq!(target, EnvEditTarget::VarKey(0));
        assert_ne!(target, EnvEditTarget::VarKey(1));
        assert_ne!(target, EnvEditTarget::VarValue(0));
    }

    #[test]
    fn test_env_edit_target_var_value() {
        let target = EnvEditTarget::VarValue(5);
        assert_eq!(target, EnvEditTarget::VarValue(5));
        assert_ne!(target, EnvEditTarget::VarValue(0));
        assert_ne!(target, EnvEditTarget::VarKey(5));
    }

    #[test]
    fn test_env_edit_target_new_env_name() {
        let target = EnvEditTarget::NewEnvName;
        assert_eq!(target, EnvEditTarget::NewEnvName);
        assert_ne!(target, EnvEditTarget::VarKey(0));
        assert_ne!(target, EnvEditTarget::VarValue(0));
    }

    #[test]
    fn test_env_edit_target_clone() {
        let target = EnvEditTarget::VarKey(3);
        let cloned = target;
        assert_eq!(target, cloned);
    }
}
