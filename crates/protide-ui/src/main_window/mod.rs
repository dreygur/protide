//! Main application window

mod codegen;
mod drag;
mod help;
mod overlays;
mod render;
mod render_response_strip;
mod render_sidebar;
mod select;
pub(crate) mod shortcuts;
mod statusbar;
mod sync;
mod sync_folder;
mod sync_group;
mod titlebar;
mod trust_dialog;
mod visibility;

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{Context, Entity, FocusHandle, WeakEntity, Window, prelude::*};
pub use shortcuts::register_keybindings;

gpui::actions!(
    main_window,
    [
        SendRequest,
        SaveRequest,
        ToggleSidebar,
        ToggleMockServer,
        ToggleConsole,
        ToggleDocs,
        ShowHelp,
        ShowAbout,
        DismissOverlay,
        Quit
    ]
);

use super::panels::presence::{ConnectionStatus, PeerSource, PresenceManager};
use super::panels::{
    ConsoleEntry, ConsolePanel, DocsPanel, ExplorerPanel, MockServerPanel, RequestPanel,
    ResponsePanel, RunnerPanel,
};
use crate::components::icons::{
    ICON_CLOSE, ICON_COPY, ICON_FOLDER, ICON_MAXIMIZE, ICON_MD, ICON_MENU, ICON_MINIMIZE,
    ICON_MOON, ICON_REFRESH, ICON_SETTINGS, ICON_SM, ICON_SUN, ICON_WINDOW_CLOSE, icon,
};
use crate::theme;
use gpui_component::input::{Input, InputState};
use protide_core::sync::{SyncEngine, SyncEvent};

/// Builds a started sync engine, syncing through the folder given if any.
/// Called only once the user has opted in to collaboration, because starting
/// it listens on the network.
pub type StartSync = Rc<dyn Fn(Option<std::path::PathBuf>) -> SyncEngine>;

/// Main window containing the application layout
pub struct MainWindow {
    pub(super) explorer: Entity<ExplorerPanel>,
    pub(super) runner_panel: Entity<RunnerPanel>,
    pub(super) show_runner: bool,
    pub(super) request_panel: Entity<RequestPanel>,
    pub(super) response_panel: Entity<ResponsePanel>,
    pub(super) mock_server_panel: Entity<MockServerPanel>,
    pub(super) console_panel: Entity<ConsolePanel>,
    pub(super) docs_panel: Entity<DocsPanel>,
    pub(super) show_console: bool,
    pub(super) console_height: f32,
    pub(super) drag_console: Option<(f32, f32)>,
    pub(super) show_mock_server: bool,
    pub(super) show_docs: bool,
    pub(super) docs_width: f32,
    pub(super) drag_docs: Option<(f32, f32)>,
    pub(super) sidebar_collapsed: bool,
    pub(super) response_collapsed: bool,
    pub(super) sidebar_width: f32,
    pub(super) request_height: f32,
    pub(super) mock_server_width: f32,
    pub(super) codegen_panel_width: f32,
    pub(super) drag_sidebar: Option<(f32, f32)>,
    pub(super) drag_response: Option<(f32, f32)>,
    pub(super) drag_mock_server: Option<(f32, f32)>,
    pub(super) drag_codegen: Option<(f32, f32)>,
    pub(super) pending_alert: Option<(String, String, bool)>,
    pub(super) pending_delete: Option<PathBuf>,
    /// Load waiting on the unsaved changes prompt
    pub(super) pending_switch: Option<crate::panels::ExplorerAction>,
    pub(super) show_help: bool,
    pub(super) show_about: bool,
    pub(super) focus: FocusHandle,
    selection: crate::components::selection::TextSelection,
    /// Which title-bar menu is open (0=Protide, 1=Request, 2=View, 3=Help)
    pub(super) open_menu: Option<u8>,
    /// Keeps the on_app_quit subscription alive for the lifetime of the window.
    pub(super) _quit_sub: gpui::Subscription,
    /// Keeps the appearance-change subscription alive so the theme keeps
    /// tracking the OS light/dark setting for the lifetime of the window.
    pub(super) _appearance_sub: gpui::Subscription,
    /// Collaboration presence manager
    pub(super) presence: PresenceManager,
    /// Sync engine for peer discovery and CRDT sync, present only while
    /// collaboration is on
    pub(super) sync_engine: Option<SyncEngine>,
    pub(super) start_sync: StartSync,
    /// Shared folder the engine also syncs through (Dropbox, Drive, git).
    pub(super) sync_folder: Option<std::path::PathBuf>,
    /// Text input for the "Join Peer" pairing code field
    pub(super) join_input: Entity<InputState>,
    /// When the current PAKE handshake was initiated (for 10-second timeout)
    pub(super) handshake_started: Option<std::time::Instant>,
    /// Last time cx.notify() was called from the P2P sync poller
    pub(super) last_p2p_notify: std::time::Instant,
}

impl MainWindow {
    pub fn build(window: &mut Window, cx: &mut Context<Self>, start_sync: StartSync) -> Self {
        let main_window_weak: WeakEntity<MainWindow> = cx.entity().downgrade();
        let explorer = cx.new(|cx| ExplorerPanel::new(cx, main_window_weak.clone()));
        let runner_panel = cx.new(RunnerPanel::new);
        let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
        let response_panel_clone = response_panel.clone();
        let request_panel = cx.new(|cx| RequestPanel::new(window, cx, response_panel_clone));
        let mock_server_panel = cx.new(|cx| MockServerPanel::new(window, cx, main_window_weak));
        let console_panel = cx.new(ConsolePanel::new);
        let docs_panel = cx.new(DocsPanel::new);

        let request_panel_clone = request_panel.clone();
        explorer.update(cx, |explorer, cx| {
            explorer.set_request_panel(request_panel_clone, cx);
        });

        let explorer_clone = explorer.clone();
        request_panel.update(cx, |panel, cx| {
            panel.set_explorer_panel(explorer_clone, cx);
        });

        let explorer_clone = explorer.clone();
        docs_panel.update(cx, |panel, _| {
            panel.set_explorer(explorer_clone);
        });

        let console_clone = console_panel.clone();
        request_panel.update(cx, |panel, cx| {
            panel.set_console_panel(console_clone, cx);
        });

        let session = crate::session::load();
        if let Some(workspace) = session.current_workspace.clone().filter(|p| p.is_dir()) {
            let ws_key = workspace.to_string_lossy().to_string();
            let saved_entry = session.workspaces.get(&ws_key).cloned();
            explorer.update(cx, |exp, cx| {
                exp.init_workspace(workspace.clone(), saved_entry, cx);
            });
        }

        let quit_sub = cx.on_app_quit(|this: &mut Self, cx| {
            let state = this.capture_session(cx);
            async move {
                crate::session::save_sync(&state);
            }
        });

        // `theme::init` runs before any window exists, so on Linux it can read a
        // stale appearance while the xdg-desktop-portal query is still in flight.
        // Sync immediately now that a real window is available, and keep syncing
        // whenever the OS theme changes at runtime.
        theme::sync_with_window(window, cx);
        let appearance_sub = cx.observe_window_appearance(window, |_this, window, cx| {
            theme::sync_with_window(window, cx);
            cx.notify();
        });

        let join_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("amber otter river tiger 482"));

        let sync_folder = crate::prefs::sync_folder();
        let sync_engine =
            crate::prefs::collaboration_enabled().then(|| start_sync(sync_folder.clone()));
        let presence = PresenceManager::for_engine(sync_engine.as_ref());

        let poll_weak = cx.entity().downgrade();
        cx.spawn(async move |_, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(1000))
                    .await;
                if poll_weak
                    .update(cx, |this, cx| this.poll_sync_events(cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        Self {
            explorer,
            runner_panel,
            show_runner: false,
            request_panel,
            response_panel,
            mock_server_panel,
            console_panel,
            docs_panel,
            show_console: false,
            console_height: 160.0,
            drag_console: None,
            show_mock_server: false,
            show_docs: false,
            docs_width: crate::prefs::get_f32("main.docs_width", 420.0),
            drag_docs: None,
            sidebar_collapsed: false,
            response_collapsed: false,
            sidebar_width: crate::prefs::get_f32("main.sidebar_width", 250.0),
            request_height: crate::prefs::get_f32("main.request_height", 320.0),
            mock_server_width: crate::prefs::get_f32("main.mock_server_width", 320.0),
            codegen_panel_width: crate::prefs::get_f32("main.codegen_panel_width", 400.0),
            drag_sidebar: None,
            drag_response: None,
            drag_mock_server: None,
            drag_codegen: None,
            pending_alert: None,
            pending_delete: None,
            pending_switch: None,
            show_help: false,
            show_about: false,
            focus: cx.focus_handle(),
            selection: crate::components::selection::TextSelection::new(None, cx),
            open_menu: None,
            _quit_sub: quit_sub,
            _appearance_sub: appearance_sub,
            presence,
            sync_engine,
            start_sync,
            sync_folder,
            join_input,
            handshake_started: None,
            last_p2p_notify: std::time::Instant::now(),
        }
    }

    pub fn open_runner(
        &mut self,
        collection_path: PathBuf,
        env_vars: std::collections::HashMap<String, String>,
        cx: &mut Context<Self>,
    ) {
        self.close_all_overlays();
        self.show_runner = true;
        self.runner_panel.update(cx, |panel, cx| {
            panel.start(collection_path, env_vars, cx);
        });
        cx.notify();
    }

    pub fn close_runner(&mut self, cx: &mut Context<Self>) {
        self.show_runner = false;
        cx.notify();
    }

    /// Forward a local workspace file change to the sync engine for P2P broadcast.
    pub fn broadcast_workspace_file(
        &mut self,
        workspace_root: &std::path::Path,
        file_path: &std::path::Path,
        content: String,
        deleted: bool,
    ) {
        if let Some(ref mut engine) = self.sync_engine {
            engine.broadcast_workspace_file(workspace_root, file_path, content, deleted);
        }
    }

    pub(super) fn capture_session(&self, cx: &Context<Self>) -> crate::session::SessionState {
        let mut session = crate::session::load();
        let explorer = self.explorer.read(cx);

        if let Some(workspace) = explorer.workspace_path().cloned() {
            let request_panel = self.request_panel.read(cx);
            let draft = request_panel.capture_draft(cx);
            let location = request_panel.loaded_location();
            let key = workspace.to_string_lossy().to_string();
            let entry = session.workspaces.entry(key).or_default();
            entry.active_request = location.as_ref().map_or(0, |l| l.1);
            entry.active_file = location.map(|l| l.0);
            entry.draft = Some(draft);
            entry.expanded_folders = explorer.collect_expanded();
            entry.active_env = explorer.env_state().active().map(|e| e.name.clone());
            session.current_workspace = Some(workspace);
        }

        session
    }
}

#[cfg(test)]
mod tests {
    use super::{MainWindow, ShowHelp, SyncEngine};
    use gpui::{AppContext as _, TestAppContext};

    /// Counter entity used as a lightweight stand-in — does not need Render.
    struct Counter(u32);

    /// Validates the C1 invariant: `WeakEntity::update` returns `Err` after all
    /// strong refs drop. The MainWindow poll loop uses this as its exit condition:
    ///   `if poll_weak.update(cx, ...).is_err() { break; }`
    #[gpui::test]
    fn test_weak_entity_errors_after_drop(cx: &mut TestAppContext) {
        let entity = cx.new(|_cx| Counter(0));
        let weak = entity.downgrade();

        // Update succeeds while the entity is alive.
        assert!(weak.update(cx, |c, _| c.0 += 1).is_ok());

        // Drop the only strong reference.
        drop(entity);

        // Weak update must now return Err — the C1 loop-break relies on this.
        assert!(weak.update(cx, |c, _| c.0).is_err());
    }

    /// Drives the real `ShowHelp` action through GPUI's action-dispatch
    /// system (in-process, no OS input) to prove `close_all_overlays()` is
    /// actually wired into the on_action handler registered in render() -
    /// opening Help while the Test Runner is up must close the Runner, not
    /// stack both overlays as it used to.
    #[gpui::test]
    fn test_show_help_action_closes_other_open_overlays(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(gpui_component::Theme::default());
            crate::theme::init(cx);
            cx.set_global(crate::panels::RequestHistory::new());
        });
        let (window, cx) = cx.add_window_view(|window, cx| {
            MainWindow::build(
                window,
                cx,
                std::rc::Rc::new(|_| SyncEngine::new(Default::default())),
            )
        });

        window.update(cx, |mw, _| {
            assert!(!mw.show_help);
            mw.show_runner = true;
        });
        cx.run_until_parked();

        // Actions dispatch from the currently focused node; the real app
        // focuses the root on window activation, which a headless test
        // window never does automatically.
        let focus_handle = window.read_with(cx, |mw, _| mw.focus.clone());
        cx.update(|window, app| window.focus(&focus_handle, app));
        cx.run_until_parked();

        cx.dispatch_action(ShowHelp);
        cx.run_until_parked();

        window.read_with(cx, |mw, _| {
            assert!(mw.show_help, "ShowHelp action should open the Help overlay");
            assert!(
                !mw.show_runner,
                "opening Help must close the already-open Test Runner overlay"
            );
        });
    }

    #[gpui::test]
    fn the_response_strip_error_selects_without_folding(cx: &mut TestAppContext) {
        crate::test_support::init_theme(cx);
        cx.update(|cx| {
            gpui_component::init(cx);
            cx.set_global(crate::panels::RequestHistory::new());
        });
        crate::test_support::bind_text_keys(cx);
        let (window, cx) = cx.add_window_view(|window, cx| {
            MainWindow::build(
                window,
                cx,
                std::rc::Rc::new(|_| SyncEngine::new(Default::default())),
            )
        });
        // Folded, so the response panel's own copy of the error stays away.
        window.update(cx, |mw, cx| {
            mw.response_collapsed = true;
            let error = "connection refused".to_string();
            mw.response_panel.update(cx, |p, cx| p.set_error(error, cx));
        });
        cx.run_until_parked();

        let (keyed, menu) = crate::test_support::copy_selectable(cx, super::select::RESPONSE_ERROR);
        assert_eq!(keyed.as_deref(), Some("connection refused"));
        assert_eq!(menu, keyed);
        window.read_with(cx, |mw, _| {
            assert!(mw.response_collapsed, "the strip stays folded")
        });
    }

    /// REGRESSION: global shortcuts were bound to ctrl on every platform, so
    /// cmd shortcuts did nothing on macOS. They must follow the platform
    /// modifier: cmd on macOS, ctrl elsewhere.
    #[gpui::test]
    fn global_shortcuts_use_the_platform_modifier(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_global(gpui_component::Theme::default());
            crate::theme::init(cx);
            cx.set_global(crate::panels::RequestHistory::new());
            super::register_keybindings(cx);
        });
        let (window, cx) = cx.add_window_view(|window, cx| {
            MainWindow::build(
                window,
                cx,
                std::rc::Rc::new(|_| SyncEngine::new(Default::default())),
            )
        });
        let focus_handle = window.read_with(cx, |mw, _| mw.focus.clone());
        cx.update(|window, app| window.focus(&focus_handle, app));
        cx.run_until_parked();

        let about = if cfg!(target_os = "macos") {
            "cmd-shift-a"
        } else {
            "ctrl-shift-a"
        };
        cx.simulate_keystrokes(about);
        cx.run_until_parked();

        window.read_with(cx, |mw, _| {
            assert!(mw.show_about, "{about} should open the About overlay");
        });
    }
}
