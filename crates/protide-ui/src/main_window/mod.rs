//! Main application window

mod codegen;
mod dock;
mod drag;
mod help;
mod layout;
mod overlays;
mod panel_events;
mod rail;
mod render;
mod select;
pub(crate) mod shortcuts;
mod statusbar;
mod sync;
mod sync_file;
mod sync_folder;
mod sync_group;
mod titlebar;
mod trust_dialog;
mod visibility;

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{Context, Entity, FocusHandle, Subscription, WeakEntity, Window, prelude::*};
pub use layout::{DockTab, SidebarView};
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
use crate::components::icons::{ICON_CLOSE, ICON_COPY, ICON_SM, icon};
use crate::theme;
use gpui_component::input::InputState;
use protide_core::sync::{SyncEngine, SyncEvent};

/// Builds a started sync engine, syncing through the folder given if any.
/// Called only once the user has opted in to collaboration, because starting
/// it listens on the network.
pub type StartSync = Rc<dyn Fn(Option<std::path::PathBuf>) -> SyncEngine>;

/// Pref key of the request share of the request and response row.
const REQUEST_RATIO_PREF: &str = "main.request_ratio";

/// Pref key of the code generation panel width.
const CODEGEN_WIDTH_PREF: &str = "main.codegen_panel_width";

/// Pref key of the aside width for `view`.
fn aside_pref(view: SidebarView) -> String {
    format!("main.aside_width.{}", view as usize)
}

/// Pref key of the dock height for `tab`.
fn dock_pref(tab: DockTab) -> String {
    format!("main.dock_height.{}", tab as usize)
}

/// Main window containing the application layout
pub struct MainWindow {
    pub(super) explorer: Entity<ExplorerPanel>,
    pub(super) runner_panel: Entity<RunnerPanel>,
    pub(super) request_panel: Entity<RequestPanel>,
    pub(super) response_panel: Entity<ResponsePanel>,
    pub(super) mock_server_panel: Entity<MockServerPanel>,
    pub(super) console_panel: Entity<ConsolePanel>,
    pub(super) docs_panel: Entity<DocsPanel>,
    /// Cmd+B hides the aside; the rail stays.
    pub(super) sidebar_collapsed: bool,
    /// What the rail puts in the aside.
    pub(super) sidebar_view: SidebarView,
    /// Aside width per `SidebarView`, in its declaration order.
    pub(super) aside_widths: [f32; 4],
    pub(super) drag_sidebar: Option<(f32, f32)>,
    pub(super) response_collapsed: bool,
    /// Share of the request and response row the request takes.
    pub(super) request_ratio: f32,
    /// Width of that row in the last frame, for dragging the split.
    pub(super) split_width: f32,
    pub(super) drag_response: Option<(f32, f32)>,
    /// Request mode the layout last saw; tRPC folds the response on entry.
    pub(super) shown_mode: &'static str,
    pub(super) dock_open: bool,
    pub(super) dock_tab: DockTab,
    /// Dock height per `DockTab`, in its declaration order.
    pub(super) dock_heights: [f32; 3],
    pub(super) drag_dock: Option<(f32, f32)>,
    pub(super) codegen_panel_width: f32,
    pub(super) drag_codegen: Option<(f32, f32)>,
    pub(super) pending_alert: Option<(String, String, bool)>,
    pub(super) pending_delete: Option<PathBuf>,
    /// Load waiting on the unsaved changes prompt
    pub(super) pending_switch: Option<crate::panels::ExplorerAction>,
    pub(super) show_help: bool,
    pub(super) show_about: bool,
    pub(super) focus: FocusHandle,
    selection: crate::components::selection::TextSelection,
    /// Which title bar menu is open (0=Protide, 1=Request, 2=View, 3=Help)
    pub(super) open_menu: Option<u8>,
    /// Keeps the on_app_quit subscription alive for the lifetime of the window.
    pub(super) _quit_sub: gpui::Subscription,
    /// Keeps the appearance-change subscription alive so the theme keeps
    /// tracking the OS light/dark setting for the lifetime of the window.
    pub(super) _appearance_sub: gpui::Subscription,
    /// The explorer's view requests, the response panel's collapse button
    /// and the request panel's finished requests.
    _panel_subs: [Subscription; 3],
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
        // Shortcuts answer from the first keystroke, before any click.
        let focus = cx.focus_handle();
        window.focus(&focus, cx);

        let panel_subs = Self::subscribe_panels(&explorer, &response_panel, &request_panel, cx);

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
            request_panel,
            response_panel,
            mock_server_panel,
            console_panel,
            docs_panel,
            sidebar_collapsed: false,
            sidebar_view: SidebarView::default(),
            aside_widths: SidebarView::ALL
                .map(|v| crate::prefs::get_f32(&aside_pref(v), v.width())),
            drag_sidebar: None,
            response_collapsed: false,
            request_ratio: crate::prefs::get_f32(REQUEST_RATIO_PREF, 0.5),
            split_width: 0.0,
            drag_response: None,
            shown_mode: "",
            dock_open: false,
            dock_tab: DockTab::default(),
            dock_heights: DockTab::ALL.map(|t| crate::prefs::get_f32(&dock_pref(t), t.height())),
            drag_dock: None,
            codegen_panel_width: crate::prefs::get_f32(CODEGEN_WIDTH_PREF, 400.0),
            drag_codegen: None,
            pending_alert: None,
            pending_delete: None,
            pending_switch: None,
            show_help: false,
            show_about: false,
            focus,
            selection: crate::components::selection::TextSelection::new(None, cx),
            open_menu: None,
            _quit_sub: quit_sub,
            _appearance_sub: appearance_sub,
            _panel_subs: panel_subs,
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
        self.show_dock(DockTab::Runner, cx);
        let settings = self.request_panel.read(cx).run_settings(cx);
        self.runner_panel.update(cx, |panel, cx| {
            panel.start(collection_path, env_vars, settings, cx);
        });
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
    use super::{
        DockTab, MainWindow, ShowHelp, SidebarView, SyncEngine, ToggleConsole, ToggleMockServer,
    };
    use gpui::{AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext};

    /// A main window with the global keys bound and its root focused, as the
    /// real app has on activation (a headless window never focuses itself).
    fn open_window(cx: &mut TestAppContext) -> (Entity<MainWindow>, &mut VisualTestContext) {
        crate::test_support::init_theme(cx);
        cx.update(|cx| {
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
        (window, cx)
    }

    // FIXED: nothing held focus at launch, so Cmd+Enter and every other
    // shortcut did nothing until the first click in the window.
    #[gpui::test]
    fn the_window_takes_focus_when_it_opens(cx: &mut TestAppContext) {
        crate::test_support::init_theme(cx);
        cx.update(|cx| cx.set_global(crate::panels::RequestHistory::new()));
        let (window, cx) = cx.add_window_view(|window, cx| {
            MainWindow::build(
                window,
                cx,
                std::rc::Rc::new(|_| SyncEngine::new(Default::default())),
            )
        });
        cx.run_until_parked();
        let focused = cx.update(|w, app| window.read(app).focus.is_focused(w));
        assert!(focused, "the main window holds focus");
    }

    fn click(cx: &mut VisualTestContext, selector: &str) {
        let at = crate::test_support::painted(cx, selector.to_string()).center();
        cx.simulate_click(at, Modifiers::none());
        cx.run_until_parked();
    }

    /// A rail button switches the aside to its view; the lit one hides the
    /// aside and shows it again.
    #[gpui::test]
    fn the_rail_switches_the_aside_and_the_lit_button_hides_it(cx: &mut TestAppContext) {
        let (window, cx) = open_window(cx);
        let aside = |cx: &mut VisualTestContext| {
            window.read_with(cx, |mw, cx| {
                (
                    mw.sidebar_collapsed,
                    mw.sidebar_view,
                    mw.explorer.read(cx).view(),
                )
            })
        };

        click(cx, "rail-History");
        let history = SidebarView::History;
        assert_eq!(aside(cx), (false, history, history));
        click(cx, "rail-History");
        assert_eq!(aside(cx), (true, history, history), "the lit button hides");
        click(cx, "rail-History");
        assert_eq!(aside(cx), (false, history, history), "and shows again");
    }

    /// The console and mock server toggles open the dock on their tab and
    /// close it when it already shows that tab.
    #[gpui::test]
    fn the_dock_toggles_open_and_close_it_on_their_tab(cx: &mut TestAppContext) {
        let (window, cx) = open_window(cx);
        let dock = |cx: &mut VisualTestContext| {
            window.read_with(cx, |mw, _| mw.dock_open.then_some(mw.dock_tab))
        };

        cx.dispatch_action(ToggleConsole);
        cx.run_until_parked();
        assert_eq!(dock(cx), Some(DockTab::Console));
        cx.dispatch_action(ToggleMockServer);
        cx.run_until_parked();
        assert_eq!(dock(cx), Some(DockTab::MockServer), "switches the tab");
        click(cx, "dock-tab-Runner");
        assert_eq!(dock(cx), Some(DockTab::Runner));
        click(cx, "toggle-console-btn");
        assert_eq!(dock(cx), Some(DockTab::Console));
        cx.dispatch_action(ToggleConsole);
        cx.run_until_parked();
        assert_eq!(dock(cx), None, "closes on its own tab");
    }

    /// Counter entity used as a lightweight stand in; it needs no Render.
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

        // Weak update must now return Err: the poll loop's exit relies on this.
        assert!(weak.update(cx, |c, _| c.0).is_err());
    }

    /// Drives the real `ShowHelp` action through GPUI's action-dispatch
    /// system (in-process, no OS input) to prove `close_all_overlays()` is
    /// actually wired into the on_action handler registered in render() -
    /// opening Help while a top menu is open must close the menu, not
    /// stack both overlays as it used to.
    #[gpui::test]
    fn test_show_help_action_closes_other_open_overlays(cx: &mut TestAppContext) {
        let (window, cx) = open_window(cx);
        window.update(cx, |mw, _| {
            assert!(!mw.show_help);
            mw.open_menu = Some(2);
        });
        cx.run_until_parked();

        cx.dispatch_action(ShowHelp);
        cx.run_until_parked();

        window.read_with(cx, |mw, _| {
            assert!(mw.show_help, "ShowHelp action should open the Help overlay");
            assert!(
                mw.open_menu.is_none(),
                "opening Help must close the already open top menu"
            );
        });
    }

    /// REGRESSION: global shortcuts were bound to ctrl on every platform, so
    /// cmd shortcuts did nothing on macOS. They must follow the platform
    /// modifier: cmd on macOS, ctrl elsewhere.
    #[gpui::test]
    fn global_shortcuts_use_the_platform_modifier(cx: &mut TestAppContext) {
        let (window, cx) = open_window(cx);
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

    // FIXED: Save in the unsaved changes alert closed it even when the save
    // failed, so the edits stayed unsaved and the choice was gone.
    #[gpui::test]
    fn a_failed_save_keeps_the_discard_alert_open(cx: &mut TestAppContext) {
        // Alerts trap focus through gpui-component.
        cx.update(gpui_component::init);
        let (window, cx) = open_window(cx);
        let tmp = crate::test_support::TempDir::new("discard-save");
        let file = tmp.write("a.http", "GET http://localhost/a\n");
        let explorer = window.read_with(cx, |mw, _| mw.explorer.clone());
        explorer.update(cx, |e, cx| e.load_request_file(file.clone(), 0, cx));
        // Gone from disk: rewriting its request fails.
        std::fs::remove_file(&file).unwrap();

        window.update(cx, |mw, cx| mw.confirm_discard(Box::new(|_, _| {}), cx));
        cx.run_until_parked();
        click(cx, "alert-ok");
        assert!(cx.debug_bounds("alert").is_some(), "the alert stays open");
    }

    // FIXED: a dragged dock height was never saved, so every launch reset it.
    #[gpui::test]
    fn a_dragged_dock_height_is_saved(cx: &mut TestAppContext) {
        let (window, cx) = open_window(cx);
        let height = 333.0;
        window.update(cx, |mw, cx| {
            mw.dock_open = true;
            mw.drag_dock = Some((0.0, height));
            mw.dock_heights[DockTab::Console as usize] = height;
            cx.notify();
        });
        cx.run_until_parked();
        let at = crate::test_support::painted(cx, "dock-tab-Console".to_string()).center();
        cx.simulate_mouse_up(at, gpui::MouseButton::Left, Modifiers::none());
        cx.run_until_parked();
        let saved = crate::prefs::get_f32(&super::dock_pref(DockTab::Console), 0.0);
        assert_eq!(saved, height);
    }

    // FIXED: a peer's older version, replayed at startup, overwrote a local
    // edit made while this node was closed. Now the newer local edit is kept,
    // and a newer peer version is still written.
    #[gpui::test]
    fn a_synced_file_overwrites_only_an_older_local_one(cx: &mut TestAppContext) {
        let (window, cx) = open_window(cx);
        let tmp = crate::test_support::TempDir::new("synced-mtime");
        let file = tmp.write("req.http", "GET /local");
        let explorer = window.read_with(cx, |mw, _| mw.explorer.clone());
        let root = tmp.path().to_path_buf();
        explorer.update(cx, |e, cx| e.init_workspace(root, None, cx));
        let hour_ago_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64
            - 3_600_000;
        let receive = |at_ms: u64, cx: &mut VisualTestContext| {
            window.update(cx, |mw, cx| {
                mw.receive_file("req.http", "GET /peer", false, at_ms, cx);
            });
            std::fs::read_to_string(&file).unwrap()
        };

        assert_eq!(
            receive(hour_ago_ms, cx),
            "GET /local",
            "the newer local edit stays"
        );
        assert_eq!(
            receive(u64::MAX, cx),
            "GET /peer",
            "a newer peer version is written"
        );
    }

    // FIXED: the collection runner ran every request with the default
    // timeout and TLS checks, whatever the request panel's settings said.
    #[gpui::test]
    fn the_runner_uses_the_request_panel_settings(cx: &mut TestAppContext) {
        let (window, cx) = open_window(cx);
        click(cx, "tab-Settings");
        click(cx, "ssl-toggle");
        let tmp = crate::test_support::TempDir::new("runner-settings");
        let collection = tmp.path().to_path_buf();
        window.update(cx, |mw, cx| {
            mw.open_runner(collection, Default::default(), cx);
        });
        let verify_ssl =
            window.read_with(cx, |mw, cx| mw.runner_panel.read(cx).settings.verify_ssl);
        assert!(!verify_ssl, "the runner checks TLS as the panel says");
    }
}
