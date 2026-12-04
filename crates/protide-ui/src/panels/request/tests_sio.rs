//! Socket.IO and WebSocket panels: what join, leave and emit put on the
//! channel, settings that persist, errors, and the message logs.

use std::sync::mpsc;

use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use protide_core::execution::sio::{SioCommand, SioDirection, SioEvent, SioUiEvent};
use protide_core::execution::ws::{TungsteniteExecutor, WsDirection, WsMessage};

use crate::panels::request::RequestPanel;
use crate::panels::request_types::{EditTarget, PendingEditor, RequestMode, SioConnectionState};
use crate::panels::response::ResponsePanel;
use crate::test_support::{bind_text_keys, drag, init_theme};

type TestPanel = RequestPanel<TungsteniteExecutor>;

/// A panel that believes it is connected, with its command channel exposed.
fn connected_panel(
    cx: &mut TestAppContext,
) -> (
    Entity<TestPanel>,
    &mut VisualTestContext,
    mpsc::Receiver<SioCommand>,
) {
    init_theme(cx);
    let (tx, rx) = mpsc::channel();
    let (panel, cx) = cx.add_window_view(|window, cx| {
        let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
        TestPanel::new(window, cx, response_panel)
    });
    panel.update(cx, |p, _| {
        p.sio_state = SioConnectionState::Connected;
        p.sio_send_tx = Some(tx);
        p.sio.namespace_connected("/".into());
    });
    (panel, cx, rx)
}

fn emitted(rx: &mpsc::Receiver<SioCommand>) -> (String, String, String) {
    match rx.try_recv().expect("a command was sent") {
        SioCommand::Emit {
            namespace,
            event_name,
            payload,
            ..
        } => (namespace, event_name, payload),
        _ => panic!("expected an Emit"),
    }
}

#[gpui::test]
async fn join_and_leave_use_the_configured_event_names(cx: &mut TestAppContext) {
    let (p, cx, rx) = connected_panel(cx);
    p.update(cx, |p, cx| {
        p.sio.join_event = "subscribe".into();
        p.sio.leave_event = "unsubscribe".into();
        p.sio_room_name = "lobby".into();
        p.join_socketio_room(cx);
        p.leave_socketio_room("lobby".into(), cx);
    });

    let lobby = r#""lobby""#.to_string();
    assert_eq!(
        emitted(&rx),
        ("/".into(), "subscribe".into(), lobby.clone())
    );
    assert_eq!(emitted(&rx), ("/".into(), "unsubscribe".into(), lobby));
}

const SIO_FILE: &str = "\
# @protocol socketio
# @namespace /admin
# @namespace /chat
# @event chat
# @ack
# @room lobby
# @join-event subscribe
# @leave-event unsubscribe
# @auth {\"token\":\"{{token}}\"}

POST {{sio_host}}

{\"text\": \"hi\"}
";

/// Requests from the old e2e/socketio/socketio-echo.http, which described
/// the emit in the body.
const LEGACY_FILE: &str = "\
### Emit with acknowledgement
# @name sio-emit-ack
# @protocol socketio

POST {{sio_host}}

{\"event\": \"ping\", \"payload\": {\"seq\": 1}, \"ack\": true}

### Probe
# @name sio-probe
# @protocol socketio

POST {{sio_host}}

{\"event\": \"probe\", \"payload\": {\"source\": \"protide-e2e\"}}
";

/// A disconnected panel with `request` loaded and its editors filled.
fn loaded_panel<'a>(
    cx: &'a mut TestAppContext,
    request: &http_parser::Request,
) -> (Entity<TestPanel>, &'a mut VisualTestContext) {
    init_theme(cx);
    let (panel, cx) = cx.add_window_view(|window, cx| {
        let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
        TestPanel::new(window, cx, response_panel)
    });
    panel.update(cx, |p, cx| p.load_from_parsed_request(request, cx));
    cx.run_until_parked();
    (panel, cx)
}

fn parse_first(content: &str) -> http_parser::Request {
    http_parser::parse(content).unwrap().remove(0)
}

#[gpui::test]
async fn every_saved_setting_is_restored_on_load(cx: &mut TestAppContext) {
    let (p, cx) = loaded_panel(cx, &parse_first(SIO_FILE));
    p.update(cx, |p, cx| {
        assert_eq!(p.sio_namespace, "/admin");
        assert_eq!(p.sio.pending_namespaces, ["/chat"]);
        assert_eq!(p.sio_event_name, "chat");
        assert!(p.sio_want_ack);
        assert_eq!(p.sio.pending_rooms, ["lobby"]);
        assert_eq!(p.sio.join_event, "subscribe");
        assert_eq!(p.sio.leave_event, "unsubscribe");
        assert_eq!(p.sio.auth, r#"{"token":"{{token}}"}"#);
        assert_eq!(p.sio_payload_editor.read(cx).value(), "{\"text\": \"hi\"}");
    });
}

#[gpui::test]
async fn a_legacy_body_loads_as_event_and_payload(cx: &mut TestAppContext) {
    let requests = http_parser::parse(LEGACY_FILE).unwrap();
    let (p, cx) = loaded_panel(cx, &requests[0]);
    p.update(cx, |p, cx| {
        assert_eq!(p.sio_event_name, "ping");
        assert!(p.sio_want_ack);
        assert_eq!(p.sio_payload_editor.read(cx).value(), "{\n  \"seq\": 1\n}");
    });

    p.update(cx, |p, cx| p.load_from_parsed_request(&requests[1], cx));
    cx.run_until_parked();
    p.update(cx, |p, cx| {
        assert_eq!(p.sio_event_name, "probe");
        assert!(!p.sio_want_ack, "a load starts from the defaults");
        let saved = p.build_request(cx);
        assert_eq!(saved.meta.sio.event.as_deref(), Some("probe"));
        assert_eq!(
            saved.body.as_deref(),
            Some("{\n  \"source\": \"protide-e2e\"\n}"),
            "a save rewrites the legacy body to the payload alone"
        );
    });
}

#[gpui::test]
async fn saved_namespaces_and_rooms_open_after_the_main_connect(cx: &mut TestAppContext) {
    let (p, cx) = loaded_panel(cx, &parse_first(SIO_FILE));
    let (tx, rx) = mpsc::channel();
    p.update(cx, |p, _| {
        p.sio_send_tx = Some(tx);
        p.sio_state = SioConnectionState::Connecting;
        p.sio_connected("/admin".into());
    });
    assert!(matches!(rx.try_recv(), Ok(SioCommand::ConnectNamespace(ns)) if ns == "/chat"));
    assert_eq!(
        emitted(&rx),
        ("/admin".into(), "subscribe".into(), r#""lobby""#.into())
    );

    p.update(cx, |p, _| {
        assert_eq!(p.sio_active_rooms, ["lobby"]);
        p.sio_connected("/chat".into());
    });
    assert!(
        rx.try_recv().is_err(),
        "an extra namespace restores nothing"
    );
}

fn event(name: &str, payload: &str) -> SioEvent {
    SioEvent {
        direction: SioDirection::Received,
        namespace: "/".into(),
        event_name: name.into(),
        payload: payload.into(),
        ack_id: None,
        is_ack: false,
        timestamp: chrono::Local::now(),
    }
}

fn push_events(p: &Entity<TestPanel>, cx: &mut VisualTestContext, events: Vec<SioEvent>) {
    p.update(cx, |p, cx| {
        p.sio_log.update(cx, |log, cx| log.push(events, cx));
        cx.notify();
    });
    cx.run_until_parked();
}

/// A panel on the Socket.IO events tab.
fn events_panel(cx: &mut TestAppContext) -> (Entity<TestPanel>, &mut VisualTestContext) {
    init_theme(cx);
    cx.update(gpui_component::init);
    bind_text_keys(cx);
    let (panel, cx) = cx.add_window_view(|window, cx| {
        let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
        TestPanel::new(window, cx, response_panel)
    });
    panel.update(cx, |p, _| {
        p.request_mode = RequestMode::SocketIo;
        p.active_tab = 0;
    });
    (panel, cx)
}

#[gpui::test]
async fn socketio_events_lay_out_only_the_visible_rows(cx: &mut TestAppContext) {
    let (p, cx) = events_panel(cx);
    push_events(&p, cx, (0..200).map(|_| event("tick", "1")).collect());
    assert!(
        cx.debug_bounds("sio-msg-head-199").is_some(),
        "newest in view"
    );
    assert!(
        cx.debug_bounds("sio-msg-head-0").is_none(),
        "an event far above the viewport should not be laid out"
    );
}

#[gpui::test]
async fn the_filter_shows_only_matches_and_holds_for_new_events(cx: &mut TestAppContext) {
    let (p, cx) = events_panel(cx);
    push_events(&p, cx, vec![event("chat", "1"), event("ping", "2")]);
    p.update(cx, |p, cx| {
        p.sio.filter = "chat".into();
        p.sync_after_edit(EditTarget::SioFilter, cx);
    });
    push_events(&p, cx, vec![event("ping", "3"), event("chat", "4")]);

    assert!(cx.debug_bounds("sio-msg-head-0").is_some());
    assert!(cx.debug_bounds("sio-msg-head-3").is_some());
    assert!(cx.debug_bounds("sio-msg-head-1").is_none());
    assert!(cx.debug_bounds("sio-msg-head-2").is_none());
    p.read_with(cx, |p, cx| {
        assert_eq!(p.sio_log.read(cx).list.item_count(), 2)
    });
}

#[gpui::test]
async fn a_json_payload_renders_a_tree_that_folds(cx: &mut TestAppContext) {
    let (p, cx) = events_panel(cx);
    push_events(
        &p,
        cx,
        vec![event("user", r#"{"user":{"id":1},"ok":true}"#)],
    );
    // Rows: { / "user": { / "id" / } / "ok" / }
    assert!(cx.debug_bounds("sio-json-0-6").is_some(), "starts unfolded");

    let user = cx.debug_bounds("sio-json-0-2").expect("the user block row");
    cx.simulate_click(user.center(), gpui::Modifiers::none());
    cx.run_until_parked();
    assert!(cx.debug_bounds("sio-json-0-4").is_some());
    assert!(
        cx.debug_bounds("sio-json-0-5").is_none(),
        "the user block's rows fold away"
    );
}

#[gpui::test]
async fn a_drag_across_json_payload_rows_copies_their_text(cx: &mut TestAppContext) {
    let (p, cx) = events_panel(cx);
    push_events(&p, cx, vec![event("user", r#"{"id":1,"name":"ada"}"#)]);
    // Rows: { / "id" / "name" / }
    let id = cx.debug_bounds("sio-json-0-2").expect("the id row");
    let name = cx.debug_bounds("sio-json-0-3").expect("the name row");
    drag(
        cx,
        gpui::point(id.left() + gpui::px(1.0), id.center().y),
        gpui::point(name.right() - gpui::px(1.0), name.center().y),
    );
    cx.simulate_keystrokes("secondary-c");
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("\"id\": 1,\n  \"name\": \"ada\""));
}

#[gpui::test]
async fn a_plain_payload_selects_and_copies_as_received(cx: &mut TestAppContext) {
    let (p, cx) = events_panel(cx);
    push_events(&p, cx, vec![event("chat", "hi there\n  indented")]);
    let first = cx.debug_bounds("sio-text-0-0").expect("the first line");
    let last = cx.debug_bounds("sio-text-0-1").expect("the second line");
    drag(
        cx,
        gpui::point(first.left() + gpui::px(1.0), first.center().y),
        gpui::point(last.right() - gpui::px(1.0), last.center().y),
    );
    cx.simulate_keystrokes("secondary-c");
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("hi there\n  indented"));
}

#[gpui::test]
async fn a_draft_carries_every_persisted_setting(cx: &mut TestAppContext) {
    let (p, cx) = loaded_panel(cx, &parse_first(SIO_FILE));
    let draft = p.update(cx, |p, cx| p.capture_draft(cx));
    assert_eq!(draft.sio_namespaces, ["/chat"]);
    assert_eq!(draft.sio_rooms, ["lobby"]);

    p.update(cx, |p, cx| {
        p.load_from_parsed_request(&parse_first("# @protocol socketio\nPOST {{h}}\n"), cx);
        p.restore_from_draft(&draft, cx);
    });
    cx.run_until_parked();
    let saved = p.update(cx, |p, cx| p.build_request(cx));
    assert_eq!(saved.meta.sio, parse_first(SIO_FILE).meta.sio);
}

#[gpui::test]
async fn a_connection_error_is_a_text_card_even_when_it_reads_as_json(cx: &mut TestAppContext) {
    let (p, cx) = events_panel(cx);
    p.update(cx, |p, cx| {
        p.sio_log.update(cx, |log, cx| {
            log.push_error(event("error", r#"{"code":1}"#), cx)
        });
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("sio-text-0-0").is_some(), "drawn as text");
    assert!(cx.debug_bounds("sio-json-0-1").is_none(), "never parsed");
}

#[gpui::test]
async fn dragging_the_divider_resizes_the_emit_area(cx: &mut TestAppContext) {
    let (p, cx) = events_panel(cx);
    p.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    let start = p.read_with(cx, |p, _| p.sio_compose_h);
    let divider = cx
        .debug_bounds("sio-events-main-divider")
        .expect("the divider above the emit area");
    drag(
        cx,
        divider.center(),
        divider.center() - gpui::point(gpui::px(0.0), gpui::px(40.0)),
    );
    p.read_with(cx, |p, _| assert_eq!(p.sio_compose_h, start + 40.0));
}

#[gpui::test]
async fn closing_every_namespace_then_adding_one_restores_nothing(cx: &mut TestAppContext) {
    let (p, cx, rx) = connected_panel(cx);
    p.update(cx, |p, _| {
        p.sio.pending_rooms = vec!["lobby".into()];
        p.sio.namespace_disconnected("/");
        p.sio_connected("/extra".into());
    });
    assert!(rx.try_recv().is_err(), "the saved rooms were joined again");
}

#[gpui::test]
async fn a_socketio_error_reaches_the_console_with_a_hint(cx: &mut TestAppContext) {
    let (p, cx, _rx) = connected_panel(cx);
    let console = cx.new(crate::panels::console::ConsolePanel::new);
    p.update(cx, |p, cx| {
        p.set_console_panel(console.clone(), cx);
        p.url = "http://nowhere.test".into();
        p.apply_sio_events(
            vec![SioUiEvent::Error("dns error: failed to lookup".into())],
            cx,
        );
    });
    console.read_with(cx, |c, _| {
        let entry = c.entries.back().expect("the error is logged");
        assert_eq!(entry.protocol, "Socket.IO");
        assert!(entry.troubleshoot_hint.is_some());
    });
    p.read_with(cx, |p, _| {
        assert_eq!(p.sio_state, SioConnectionState::Error)
    });
}

fn ws_message(content: &str) -> WsMessage {
    WsMessage {
        direction: WsDirection::Received,
        content: content.into(),
        timestamp: chrono::Local::now(),
    }
}

#[gpui::test]
async fn the_websocket_filter_shows_only_matching_messages(cx: &mut TestAppContext) {
    let (p, cx) = events_panel(cx);
    p.update(cx, |p, cx| {
        p.request_mode = RequestMode::WebSocket;
        let messages = vec![ws_message("chat hi"), ws_message("ping")];
        p.ws_log.update(cx, |log, cx| log.push(messages, cx));
        cx.notify();
    });
    cx.run_until_parked();
    assert!(
        cx.debug_bounds("field-WsFilter").is_some(),
        "the filter is drawn"
    );

    p.update(cx, |p, cx| {
        p.ws_filter = "CHAT".into();
        p.sync_after_edit(EditTarget::WsFilter, cx);
    });
    cx.run_until_parked();
    p.read_with(cx, |p, cx| {
        assert_eq!(p.ws_log.read(cx).list.item_count(), 1)
    });
}

#[gpui::test]
async fn a_leftover_http_pre_script_does_not_run_on_websocket(cx: &mut TestAppContext) {
    let (p, cx) = events_panel(cx);
    p.update(cx, |p, cx| {
        p.queue_editor(PendingEditor::PreScript, "env.set('x', '1')".into());
        cx.notify();
    });
    cx.run_until_parked();
    p.read_with(cx, |p, cx| assert_eq!(p.ws_on_message_script(cx), ""));
}
