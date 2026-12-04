use super::workspace::read_request;
use super::*;
use gpui::{Context, Entity};

/// How often the workspace watcher is drained. A timer, not render: files
/// changed outside the app must be seen (and synced) while nothing redraws.
const WATCH_POLL_INTERVAL: std::time::Duration = std::time::Duration::from_millis(500);

impl ExplorerPanel {
    fn spawn_watch_poll(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(WATCH_POLL_INTERVAL).await;
                if this
                    .update(cx, |panel, cx| panel.poll_workspace_changes(cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn new(cx: &mut Context<Self>, main_window: WeakEntity<MainWindow>) -> Self {
        Self::spawn_watch_poll(cx);
        Self {
            request_panel: None,
            view: SidebarView::default(),
            collections_menu_open: false,
            workspace_path: None,
            workspace_watcher: None,
            collection_items: Vec::new(),
            env_state: EnvironmentState::new(),
            env_dropdown_open: false,
            active_edit: None,
            new_env_name: String::new(),
            show_new_env_input: false,
            cell_inputs: std::collections::HashMap::new(),
            rename_input: None,
            input_subs: Vec::new(),
            selected_item: None,
            selected_request: None,
            context_menu: None,
            renaming_item: None,
            env_col_key_w: 90.0,
            env_col_drag: None,
            env_row_drag: None,
            env_row_drag_over: None,
            main_window,
            panel_bounds: gpui::Bounds::default(),
            history_scroll: gpui::ScrollHandle::new(),
            history_selection: crate::components::selection::TextSelection::new(None, cx),
            sync_skip_paths: std::collections::HashSet::new(),
        }
    }

    /// Set the request panel reference for loading history items
    pub fn set_request_panel(
        &mut self,
        request_panel: Entity<RequestPanel>,
        cx: &mut Context<Self>,
    ) {
        self.request_panel = Some(request_panel);
        cx.notify();
    }

    /// Restore the session entry for a given workspace (call after scanning).
    pub fn restore_workspace_session(
        &mut self,
        entry: &crate::session::WorkspaceEntry,
        cx: &mut Context<Self>,
    ) {
        self.apply_expanded(&entry.expanded_folders);

        if let Some(ref env_name) = entry.active_env
            && let Some(idx) = self
                .env_state
                .environments
                .iter()
                .position(|e| &e.name == env_name)
        {
            self.env_state.set_active(Some(idx));
        }

        if let Some(ref file) = entry.active_file
            && file.exists()
        {
            let index = entry.active_request;
            let multi = read_request(file, 1).is_some();
            self.selected_item = Some(file.clone());
            self.selected_request = multi.then_some(index);
            if let Some(ref draft) = entry.draft
                && let Some(ref rp) = self.request_panel
            {
                let draft = draft.clone();
                let file = file.clone();
                let request = read_request(&file, index);
                rp.update(cx, |panel, cx| {
                    panel.restore_from_draft(&draft, cx);
                    // Without the request on disk a save must not guess
                    // which block to rewrite; it asks for a file instead.
                    if let Some((content, request)) = request {
                        panel.set_loaded_file(file, index, request, content, cx);
                    }
                });
            } else {
                self.load_request_file(file.clone(), index, cx);
            }
        }
    }
}
