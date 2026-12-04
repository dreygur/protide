//! Mock server panel UI

use crate::components::ui_kit::counted;
mod render;
mod render_form;

use crate::components::selection::{Scroller, SelectionHost, TextSelection, site_of};
use crate::main_window::MainWindow;
use crate::theme;
use gpui::{Context, Entity, ScrollHandle, WeakEntity, Window, prelude::*};
use gpui_component::input::InputState;
use protide_core::mock_server::{HttpMethod, MockResponse, MockRoute, MockServer};

const DEFAULT_PORT: u16 = 8080;
const DEFAULT_BODY: &str = r#"{"message":"mock response"}"#;
const CONTENT_TYPE: &str = "Content-Type";
const JSON_TYPE: &str = "application/json";
const HEADERS_HINT: &str = "X-Request-Id: 42";

/// `Name: Value` per line, blank lines skipped. A line without a colon is
/// an error naming it, not a header silently dropped.
fn parse_headers(text: &str) -> Result<Vec<(String, String)>, String> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| match line.split_once(':') {
            Some((name, value)) if !name.trim().is_empty() => {
                Ok((name.trim().to_string(), value.trim().to_string()))
            }
            _ => Err(format!("Not a header (Name: Value): {}", line.trim())),
        })
        .collect()
}

/// Milliseconds to wait before answering; blank means none.
fn parse_delay(text: &str) -> Result<u64, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(0);
    }
    text.parse()
        .map_err(|_| format!("Delay must be whole milliseconds: {text}"))
}

pub struct MockServerPanel {
    pub(super) server: MockServer,
    pub(super) new_route_method: HttpMethod,
    pub(super) port_input: Entity<InputState>,
    pub(super) start_error: Option<String>,
    pub(super) status_input: Entity<InputState>,
    pub(super) mock_path_input: Entity<InputState>,
    pub(super) delay_input: Entity<InputState>,
    pub(super) headers_input: Entity<InputState>,
    pub(super) body_input: Entity<InputState>,
    pub(super) proxy_path_input: Entity<InputState>,
    pub(super) proxy_target_input: Entity<InputState>,
    pub(super) record_target_input: Entity<InputState>,
    /// Recording stopped with captures maybe not imported yet, so Import
    /// Recorded Routes stays offered after REC is off.
    pub(super) recording_unimported: bool,
    pub(super) main_window: WeakEntity<MainWindow>,
    pub(super) routes_scroll: ScrollHandle,
    /// Over the status line and each route's method and path
    pub(super) selection: TextSelection,
}

impl SelectionHost for MockServerPanel {
    fn text_selection(&self) -> &TextSelection {
        &self.selection
    }

    fn text_selection_mut(&mut self) -> &mut TextSelection {
        &mut self.selection
    }

    fn scroller(&self, surface: usize) -> Scroller {
        if site_of(surface) == render::STATUS {
            return Scroller::None;
        }
        Scroller::Div(self.routes_scroll.clone())
    }
}

impl MockServerPanel {
    pub fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        main_window: WeakEntity<MainWindow>,
    ) -> Self {
        let port_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(DEFAULT_PORT.to_string())
                .placeholder(DEFAULT_PORT.to_string())
        });
        let status_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("200")
                .placeholder("200")
        });
        let mock_path_input = cx.new(|cx| InputState::new(window, cx).placeholder("/api/mock"));
        let delay_input = cx.new(|cx| InputState::new(window, cx).placeholder("0"));
        let headers_input = cx.new(|cx| {
            InputState::new(window, cx)
                .multi_line(true)
                .placeholder(HEADERS_HINT)
        });
        let body_input = cx.new(|cx| {
            InputState::new(window, cx)
                .multi_line(true)
                .placeholder(DEFAULT_BODY)
        });
        let proxy_path_input = cx.new(|cx| InputState::new(window, cx).placeholder("/api/*"));
        let proxy_target_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("https://api.example.com"));
        let record_target_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("https://api.example.com"));
        Self {
            server: MockServer::new(DEFAULT_PORT),
            new_route_method: HttpMethod::Get,
            port_input,
            start_error: None,
            status_input,
            mock_path_input,
            delay_input,
            headers_input,
            body_input,
            proxy_path_input,
            proxy_target_input,
            record_target_input,
            recording_unimported: false,
            main_window,
            routes_scroll: ScrollHandle::new(),
            selection: TextSelection::new(None, cx),
        }
    }

    /// Whether the server is serving, for the dock tab's running dot.
    pub fn is_running(&self) -> bool {
        self.server.is_running()
    }

    fn start_server(&mut self, cx: &mut Context<Self>) {
        let raw = self.port_input.read(cx).value().trim().to_string();
        let port = if raw.is_empty() {
            Ok(DEFAULT_PORT)
        } else {
            raw.parse::<u16>()
                .map_err(|_| format!("Invalid port: {raw}"))
        };
        self.start_error = port
            .and_then(|port| {
                self.server.set_port(port);
                self.server.start()
            })
            .err();
    }

    pub(super) fn toggle_server(&mut self, cx: &mut Context<Self>) {
        if self.server.is_running() {
            self.server.stop();
        } else {
            self.start_server(cx);
        }
        cx.notify();
    }

    pub(super) fn add_route(&mut self, cx: &mut Context<Self>) {
        let status = self
            .status_input
            .read(cx)
            .value()
            .to_string()
            .trim()
            .parse::<u16>()
            .unwrap_or(200);
        let raw_path = self.mock_path_input.read(cx).value().to_string();
        let path = if raw_path.trim().is_empty() {
            "/api/mock".to_string()
        } else {
            raw_path.trim().to_string()
        };
        let raw_body = self.body_input.read(cx).value().to_string();
        let body = if raw_body.trim().is_empty() {
            DEFAULT_BODY.to_string()
        } else {
            raw_body
        };
        let headers = parse_headers(&self.headers_input.read(cx).value());
        let delay = parse_delay(&self.delay_input.read(cx).value());
        let (headers, delay) = match headers.and_then(|h| delay.map(|d| (h, d))) {
            Ok(parsed) => parsed,
            Err(message) => {
                self.show_modal("Route Not Added", message, cx);
                return;
            }
        };
        let mut response = MockResponse::new(status, body).with_delay(delay);
        if !headers
            .iter()
            .any(|(k, _)| k.eq_ignore_ascii_case(CONTENT_TYPE))
        {
            response = response.with_header(CONTENT_TYPE, JSON_TYPE);
        }
        for (name, value) in headers {
            response = response.with_header(name, value);
        }
        let route = MockRoute::new(self.new_route_method, path, response);
        self.server.add_route(route);
        cx.notify();
    }

    fn show_modal(&self, title: &'static str, message: String, cx: &mut Context<Self>) {
        if let Some(win) = self.main_window.upgrade() {
            win.update(cx, |win, cx| win.show_modal(title, message, cx));
        }
    }

    /// Whether Import Recorded Routes is offered: while recording, and after
    /// it stops until the captures are imported.
    pub(super) fn import_offered(&self) -> bool {
        self.server.is_recording() || self.recording_unimported
    }

    pub(super) fn add_proxy_route(&mut self, cx: &mut Context<Self>) {
        let raw_path = self.proxy_path_input.read(cx).value().to_string();
        let raw_target = self.proxy_target_input.read(cx).value().to_string();
        let path = if raw_path.trim().is_empty() {
            "/api/*".to_string()
        } else {
            raw_path.trim().to_string()
        };
        let target = if raw_target.trim().is_empty() {
            "https://api.example.com".to_string()
        } else {
            raw_target.trim().to_string()
        };
        let route = MockRoute::proxy(self.new_route_method, &path, &target);
        self.server.add_route(route);
        let msg = format!(
            "Proxy route added: {} {} → {}",
            self.new_route_method.as_str(),
            path,
            target
        );
        self.show_modal("Proxy Route Added", msg, cx);
        cx.notify();
    }

    pub(super) fn remove_route(&mut self, index: usize, cx: &mut Context<Self>) {
        self.server.remove_route(index);
        cx.notify();
    }

    pub(super) fn set_method(&mut self, method: HttpMethod, cx: &mut Context<Self>) {
        self.new_route_method = method;
        cx.notify();
    }

    pub(super) fn toggle_record_mode(&mut self, cx: &mut Context<Self>) {
        let recording = self.server.is_recording();
        if recording {
            self.server.set_record_mode(false, None);
            self.recording_unimported = true;
        } else {
            let target = self
                .record_target_input
                .read(cx)
                .value()
                .to_string()
                .trim()
                .to_string();
            let target = if target.is_empty() {
                None
            } else {
                Some(target)
            };
            self.server.set_record_mode(true, target);
            if !self.server.is_running() {
                self.start_server(cx);
            }
            // Nothing records without a server; REC must not claim otherwise.
            if self.start_error.is_some() {
                self.server.set_record_mode(false, None);
            }
        }
        cx.notify();
    }

    pub(super) fn import_recorded(&mut self, cx: &mut Context<Self>) {
        let captured = self.server.drain_recorded();
        self.recording_unimported = false;
        let count = captured.len();
        for route in captured {
            self.server.add_route(route);
        }
        if count > 0 {
            let msg = format!("Imported {}.", counted(count, "recorded route"));
            self.show_modal("Routes Imported", msg, cx);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::init_theme;
    use gpui::{TestAppContext, VisualTestContext};

    /// The panel with no `MainWindow` behind it: its `upgrade()` fails, so the
    /// modal side-effects are skipped and only the route state is exercised.
    /// Nothing here starts the server, so no port is ever bound.
    fn panel(cx: &mut TestAppContext) -> (Entity<MockServerPanel>, &mut VisualTestContext) {
        init_theme(cx);
        cx.add_window_view(|window, cx| MockServerPanel::new(window, cx, WeakEntity::new_invalid()))
    }

    fn set(cx: &mut VisualTestContext, input: &Entity<InputState>, value: &str) {
        cx.update_window_entity(input, |state, window, cx| {
            state.set_value(value, window, cx)
        });
    }

    #[gpui::test]
    async fn a_new_panel_has_no_routes_and_is_not_running(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        p.read_with(cx, |p, _| {
            assert!(p.server.routes().is_empty());
            assert!(!p.server.is_running());
            assert!(!p.server.is_recording());
            assert_eq!(p.new_route_method, HttpMethod::Get);
        });
    }

    #[gpui::test]
    async fn a_route_uses_the_typed_path_status_and_method(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        let (path_input, status_input) = p.read_with(cx, |p, _| {
            (p.mock_path_input.clone(), p.status_input.clone())
        });
        set(cx, &path_input, "/users/42");
        set(cx, &status_input, "404");
        p.update(cx, |p, cx| {
            p.set_method(HttpMethod::Post, cx);
            p.add_route(cx);
        });
        p.read_with(cx, |p, _| {
            let routes = p.server.routes();
            assert_eq!(routes.len(), 1);
            assert_eq!(routes[0].path, "/users/42");
            assert_eq!(routes[0].response.status, 404);
            assert_eq!(routes[0].method, HttpMethod::Post);
        });
    }

    #[gpui::test]
    async fn a_blank_or_whitespace_path_falls_back_to_the_placeholder(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        let input = p.read_with(cx, |p, _| p.mock_path_input.clone());
        for typed in ["", "   ", "\t"] {
            set(cx, &input, typed);
            p.update(cx, |p, cx| p.add_route(cx));
        }
        p.read_with(cx, |p, _| {
            let routes = p.server.routes();
            assert_eq!(routes.len(), 3);
            for r in &routes {
                assert_eq!(
                    r.path, "/api/mock",
                    "a blank path must not create an empty route"
                );
            }
        });
    }

    #[gpui::test]
    async fn a_typed_path_is_trimmed(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        let input = p.read_with(cx, |p, _| p.mock_path_input.clone());
        set(cx, &input, "  /padded  ");
        p.update(cx, |p, cx| p.add_route(cx));
        p.read_with(cx, |p, _| assert_eq!(p.server.routes()[0].path, "/padded"));
    }

    #[gpui::test]
    async fn an_unparseable_status_falls_back_to_200(cx: &mut TestAppContext) {
        // The status field is free text; "abc", an empty box or an out-of-range
        // number must not take down the panel or persist a nonsense status.
        let (p, cx) = panel(cx);
        let input = p.read_with(cx, |p, _| p.status_input.clone());
        for typed in ["", "abc", "99999", "-1", "2.5", "20 0"] {
            set(cx, &input, typed);
            p.update(cx, |p, cx| p.add_route(cx));
        }
        p.read_with(cx, |p, _| {
            for r in p.server.routes() {
                assert_eq!(
                    r.response.status, 200,
                    "bad status text must default to 200"
                );
            }
        });
    }

    #[gpui::test]
    async fn a_route_uses_the_typed_body_or_the_default_when_blank(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        let input = p.read_with(cx, |p, _| p.body_input.clone());
        set(cx, &input, r#"{"id":7}"#);
        p.update(cx, |p, cx| p.add_route(cx));
        set(cx, &input, "  ");
        p.update(cx, |p, cx| p.add_route(cx));
        p.read_with(cx, |p, _| {
            let routes = p.server.routes();
            assert_eq!(routes[0].response.body, r#"{"id":7}"#.as_bytes());
            assert_eq!(routes[1].response.body, DEFAULT_BODY.as_bytes());
        });
    }

    #[gpui::test]
    async fn a_proxy_route_uses_the_typed_path_and_target(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        let (path, target) = p.read_with(cx, |p, _| {
            (p.proxy_path_input.clone(), p.proxy_target_input.clone())
        });
        set(cx, &path, " /v1/* ");
        set(cx, &target, " https://upstream.test ");
        p.update(cx, |p, cx| p.add_proxy_route(cx));
        p.read_with(cx, |p, _| {
            let r = &p.server.routes()[0];
            assert!(r.is_proxy());
            assert_eq!(r.path, "/v1/*");
        });
    }

    #[gpui::test]
    async fn a_blank_proxy_form_falls_back_to_its_placeholders(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        p.update(cx, |p, cx| p.add_proxy_route(cx));
        p.read_with(cx, |p, _| {
            let r = &p.server.routes()[0];
            assert!(r.is_proxy());
            assert_eq!(r.path, "/api/*");
        });
    }

    #[gpui::test]
    async fn removing_a_route_that_does_not_exist_is_a_no_op(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        p.update(cx, |p, cx| {
            p.add_route(cx);
            p.remove_route(99, cx);
            p.remove_route(usize::MAX, cx);
            assert_eq!(
                p.server.routes().len(),
                1,
                "a bad index must not drop a route"
            );
            p.remove_route(0, cx);
            assert!(p.server.routes().is_empty());
        });
    }

    #[gpui::test]
    async fn importing_with_nothing_recorded_adds_no_routes(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        p.update(cx, |p, cx| {
            p.import_recorded(cx);
            assert!(p.server.routes().is_empty());
        });
    }

    #[gpui::test]
    async fn starting_on_a_busy_port_shows_the_error_in_the_panel(cx: &mut TestAppContext) {
        let busy = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a free port");
        let port = busy.local_addr().expect("local addr").port().to_string();
        let (p, cx) = panel(cx);
        let input = p.read_with(cx, |p, _| p.port_input.clone());
        set(cx, &input, &port);
        p.update(cx, |p, cx| p.toggle_server(cx));
        p.read_with(cx, |p, _| {
            assert!(!p.server.is_running());
            let err = p
                .start_error
                .as_deref()
                .expect("bind error kept for the panel");
            assert!(err.contains(&port), "error must name the port: {err}");
        });
    }

    #[gpui::test]
    async fn an_unparseable_port_is_reported_without_starting(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        let input = p.read_with(cx, |p, _| p.port_input.clone());
        set(cx, &input, "80800");
        p.update(cx, |p, cx| p.toggle_server(cx));
        p.read_with(cx, |p, _| {
            assert!(!p.server.is_running());
            assert!(p.start_error.is_some());
        });
    }

    #[gpui::test]
    async fn turning_record_mode_off_leaves_the_server_alone(cx: &mut TestAppContext) {
        // Only the *enabling* branch may start the server; disabling must not.
        let (p, cx) = panel(cx);
        p.update(cx, |p, cx| {
            p.server
                .set_record_mode(true, Some("https://upstream.test".into()));
            p.toggle_record_mode(cx);
            assert!(!p.server.is_recording());
            assert!(
                !p.server.is_running(),
                "disabling recording must not start a server"
            );
        });
    }

    // FIXED: the button showed only while recording, so captures were
    // unreachable once REC was turned off.
    #[gpui::test]
    async fn import_stays_offered_after_recording_stops(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        p.update(cx, |p, cx| {
            p.server
                .set_record_mode(true, Some("https://upstream.test".into()));
            p.toggle_record_mode(cx);
            assert!(p.import_offered());
            p.import_recorded(cx);
            assert!(!p.import_offered());
        });
    }

    // FIXED: REC stayed on after the server failed to start.
    #[gpui::test]
    async fn a_failed_start_turns_record_mode_back_off(cx: &mut TestAppContext) {
        let busy = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a free port");
        let port = busy.local_addr().expect("local addr").port().to_string();
        let (p, cx) = panel(cx);
        let input = p.read_with(cx, |p, _| p.port_input.clone());
        set(cx, &input, &port);
        p.update(cx, |p, cx| p.toggle_record_mode(cx));
        p.read_with(cx, |p, _| {
            assert!(p.start_error.is_some());
            assert!(!p.server.is_recording());
        });
    }

    // FIXED: the site promised per route headers and delay; the form had
    // neither and forced a JSON Content-Type.
    #[gpui::test]
    async fn a_route_carries_the_typed_headers_and_delay(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        let (headers, delay) =
            p.read_with(cx, |p, _| (p.headers_input.clone(), p.delay_input.clone()));
        set(cx, &headers, "Content-Type: text/plain\nX-Id: 7");
        set(cx, &delay, "250");
        p.update(cx, |p, cx| p.add_route(cx));
        set(cx, &headers, "no colon here");
        p.update(cx, |p, cx| p.add_route(cx));
        p.read_with(cx, |p, _| {
            let routes = p.server.routes();
            assert_eq!(routes.len(), 1, "a bad header line adds no route");
            let response = &routes[0].response;
            assert_eq!(response.delay_ms, 250);
            assert_eq!(
                response.headers.get("Content-Type").map(String::as_str),
                Some("text/plain")
            );
            assert_eq!(response.headers.get("X-Id").map(String::as_str), Some("7"));
        });
    }
}
