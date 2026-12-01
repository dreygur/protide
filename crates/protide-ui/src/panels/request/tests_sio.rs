//! Socket.IO panel commands: what join, leave and emit put on the channel.

use std::sync::mpsc;

use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use protide_core::execution::sio::SioCommand;
use protide_core::execution::ws::TungsteniteExecutor;

use crate::panels::request::RequestPanel;
use crate::panels::request_types::SioConnectionState;
use crate::panels::response::ResponsePanel;
use crate::test_support::init_theme;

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
