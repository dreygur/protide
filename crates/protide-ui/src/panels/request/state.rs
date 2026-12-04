use super::*;
use gpui::{Context, Window};

/// Where a switch to each live or RPC protocol points an empty URL: a public
/// echo server, or the port each stack's examples listen on.
const DEFAULT_WS_URL: &str = "wss://echo.websocket.org";
const DEFAULT_GRPC_URL: &str = "grpc://localhost:50051";
const DEFAULT_TRPC_URL: &str = "http://localhost:3000/trpc";
const DEFAULT_SIO_URL: &str = "http://localhost:3000";

impl RequestPanel {
    /// Connect the explorer, whose active environment fills `{{variables}}`
    /// and whose tree shows this request's dirty marker.
    pub fn set_explorer_panel(
        &mut self,
        explorer_panel: Entity<ExplorerPanel>,
        cx: &mut Context<Self>,
    ) {
        self.explorer_panel = Some(explorer_panel);
        cx.notify();
    }

    /// Connect the shared console panel so every request is logged.
    pub fn set_console_panel(&mut self, console: Entity<ConsolePanel>, cx: &mut Context<Self>) {
        self.console_panel = Some(console);
        cx.notify();
    }

    /// The file and request index the editor was loaded from, if any.
    pub fn loaded_location(&self) -> Option<(std::path::PathBuf, usize)> {
        self.current_file
            .clone()
            .map(|f| (f, self.current_request_index))
    }

    /// Whether the response panel has a place: live connections keep their
    /// own message log instead.
    pub fn shows_response_panel(&self) -> bool {
        !matches!(
            self.request_mode,
            RequestMode::WebSocket | RequestMode::SocketIo
        )
    }

    /// The protocol's name for the status bar.
    pub fn mode_label(&self) -> &'static str {
        self.request_mode.label()
    }

    /// Switch protocol. Reselecting the current one keeps the open tab; a
    /// switch opens the first tab and fills an empty URL with a default.
    pub(super) fn set_request_mode(&mut self, mode: RequestMode, cx: &mut Context<Self>) {
        if self.request_mode == mode {
            return;
        }
        self.request_mode = mode;
        self.active_tab = 0;
        self.active_edit = None;
        self.edit_selection = 0..0;
        if matches!(mode, RequestMode::GraphQL | RequestMode::Trpc) {
            self.method = HttpMethod::Post;
        }
        // The default is only a starting point: a URL the user typed is
        // never replaced.
        let default_url = match mode {
            RequestMode::WebSocket => DEFAULT_WS_URL,
            RequestMode::Grpc => DEFAULT_GRPC_URL,
            RequestMode::Trpc => DEFAULT_TRPC_URL,
            RequestMode::SocketIo => DEFAULT_SIO_URL,
            RequestMode::Http | RequestMode::GraphQL => "",
        };
        if self.url.is_empty() {
            self.set_url(default_url.to_string());
        }
        cx.notify();
    }

    pub(super) fn set_tab(&mut self, index: usize, cx: &mut Context<Self>) {
        self.active_tab = index;
        self.active_edit = None;
        self.edit_selection = 0..0;
        cx.notify();
    }

    /// Close the URL row's menus (mode, method, More).
    pub(super) fn close_url_menus(&mut self) {
        self.mode_dropdown_open = false;
        self.method_dropdown_open = false;
        self.more_menu_open = false;
    }

    pub(super) fn select_method(&mut self, method: HttpMethod, cx: &mut Context<Self>) {
        self.method = method;
        self.method_dropdown_open = false;
        cx.notify();
    }

    pub(super) fn set_auth_type(&mut self, auth_type: AuthType, cx: &mut Context<Self>) {
        self.auth_type = auth_type;
        self.active_edit = None;
        cx.notify();
    }

    pub(super) fn toggle_api_key_location(&mut self, cx: &mut Context<Self>) {
        self.api_key_location = match self.api_key_location {
            ApiKeyLocation::Header => ApiKeyLocation::QueryParam,
            ApiKeyLocation::QueryParam => ApiKeyLocation::Header,
        };
        cx.notify();
    }

    pub(super) fn focus_url(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.url_focus.focus(window, cx);
    }
}
