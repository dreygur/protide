//! GraphQL, gRPC and tRPC: the fields, counts and results each mode shows.

use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use protide_core::execution::ws::TungsteniteExecutor;
use protide_core::execution::{CANCELLED, ExecutionBody};

use crate::panels::request::{GqlSchemaType, GraphqlSchemaState, RequestPanel};
use crate::panels::request_types::{
    ApiKeyLocation, AuthType, BodyType, FormField, FormFieldType, GrpcMethodInfo,
    GrpcStreamingType, HttpMethod, KeyValuePair, PendingEditor, RequestEvent, RequestMode,
};
use crate::panels::response::ResponsePanel;
use crate::test_support::{TempDir, init_theme};

type TestPanel = RequestPanel<TungsteniteExecutor>;

const SCHEMA_TAB: usize = 4;
const DATA_TAB: usize = 5;
const STREAM_HINT: &str = "grpc-stream-hint";

fn panel(cx: &mut TestAppContext) -> (Entity<TestPanel>, &mut VisualTestContext) {
    init_theme(cx);
    cx.add_window_view(|window, cx| {
        let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
        TestPanel::new(window, cx, response_panel)
    })
}

fn key(keys: &str) -> gpui::KeyDownEvent {
    gpui::KeyDownEvent {
        keystroke: gpui::Keystroke::parse(keys).unwrap(),
        is_held: false,
        prefer_character_input: false,
    }
}

fn pair(key: &str) -> KeyValuePair {
    KeyValuePair {
        key: key.into(),
        value: "v".into(),
        enabled: true,
    }
}

/// Click the field drawn under `selector`, then type `text` into it.
fn type_into(
    p: &Entity<TestPanel>,
    cx: &mut VisualTestContext,
    selector: &'static str,
    text: &str,
) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"));
    cx.simulate_click(bounds.center(), gpui::Modifiers::none());
    p.update(cx, |p, cx| {
        for ch in text.chars() {
            p.handle_edit_key(&key(&format!("{ch}->{ch}")), cx);
        }
    });
}

fn method(streaming_type: GrpcStreamingType) -> GrpcMethodInfo {
    GrpcMethodInfo {
        full_name: "chat.Greeter/Chat".into(),
        streaming_type,
    }
}

/// REGRESSION: the Metadata tab counted HTTP headers.
#[gpui::test]
async fn the_metadata_tab_counts_metadata_not_headers(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| {
        p.set_request_mode(RequestMode::Grpc, cx);
        p.headers = vec![pair("x-http")];
        p.grpc_metadata = vec![pair("a"), pair("b"), KeyValuePair::default()];
    });
    p.read_with(cx, |p, _| assert_eq!(p.tab_count("Metadata"), 2));
}

/// REGRESSION: "Filter types…" was drawn but nothing could type into it.
#[gpui::test]
async fn typing_in_the_schema_filter_narrows_the_types(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| {
        p.set_request_mode(RequestMode::GraphQL, cx);
        p.active_tab = SCHEMA_TAB;
        p.graphql_schema = GraphqlSchemaState::Loaded(
            ["Country", "Continent", "ID"]
                .map(|name| GqlSchemaType {
                    name: name.into(),
                    kind: "OBJECT".into(),
                })
                .to_vec(),
        );
    });
    cx.run_until_parked();

    type_into(&p, cx, "field-GqlSchemaSearch", "count");
    cx.run_until_parked();

    p.read_with(cx, |p, _| assert_eq!(p.graphql_schema_search, "count"));
    assert!(cx.debug_bounds("gql-type-0").is_some());
    assert!(cx.debug_bounds("gql-type-1").is_none());
}

/// REGRESSION: the operation name was saved and sent but had no field.
#[gpui::test]
async fn the_operation_name_has_a_field(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| p.set_request_mode(RequestMode::GraphQL, cx));
    cx.run_until_parked();

    type_into(&p, cx, "field-GqlOperation", "Lookup");

    p.read_with(cx, |p, _| assert_eq!(p.graphql_operation_name, "Lookup"));
}

/// REGRESSION: nothing told the user that `---` splits stream messages.
#[gpui::test]
async fn only_streaming_input_shows_the_separator_hint(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    let cases = [
        (GrpcStreamingType::Unary, false),
        (GrpcStreamingType::ServerStreaming, false),
        (GrpcStreamingType::ClientStreaming, true),
        (GrpcStreamingType::BidiStreaming, true),
    ];
    for (streaming_type, shown) in cases {
        p.update(cx, |p, cx| {
            p.set_request_mode(RequestMode::Grpc, cx);
            p.grpc_method = Some(method(streaming_type));
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(
            cx.debug_bounds(STREAM_HINT).is_some(),
            shown,
            "{streaming_type:?}"
        );
    }
}

/// REGRESSION: Send filled the response panel and Run filled the
/// playground, so each left the other stale.
#[gpui::test]
async fn a_trpc_result_lands_in_the_playground_and_the_response_panel(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| {
        p.set_request_mode(RequestMode::Trpc, cx);
        p.apply_trpc_result(
            Ok((
                r#"{"id":42}"#.into(),
                std::time::Duration::from_millis(38),
                200,
            )),
            cx,
        );
    });
    cx.run_until_parked();

    p.read_with(cx, |p, cx| {
        assert_eq!(p.trpc_pg_status, Some(200));
        assert_eq!(p.trpc_pg_response.as_deref(), Some(r#"{"id":42}"#));
        let summary = p.response_panel.read(cx).last_response_summary();
        assert_eq!(summary.map(|(status, ..)| status), Some(200));
        assert!(!p.is_loading() && !p.trpc_pg_loading);
    });
}

/// Cancel puts the panel back to idle at once, and the cancelled request's
/// result, arriving late, never reaches the response panel.
#[gpui::test]
async fn a_result_arriving_after_cancel_is_dropped(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| {
        p.set_request_mode(RequestMode::Trpc, cx);
        p.trpc_pg_loading = true;
        let token = p.begin_request(cx);
        assert!(p.is_loading());
        p.cancel(cx);
        let late = Ok(("{}".into(), std::time::Duration::ZERO, 200));
        p.finish_request(&token, late, TestPanel::apply_trpc_result, cx);
    });
    cx.run_until_parked();

    p.read_with(cx, |p, cx| {
        assert!(!p.is_loading() && !p.trpc_pg_loading);
        assert_eq!(p.trpc_pg_status, None);
        let response = p.response_panel.read(cx);
        assert!(response.last_response_summary().is_none());
        assert_eq!(response.last_error(), Some(CANCELLED));
        assert!(!response.is_loading());
    });
}

/// How long a test waits on the mock server.
const MOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// A one shot HTTP server on a free local port. It answers `200 {}` and
/// hands back the raw request it read.
fn mock_server() -> (String, std::sync::mpsc::Receiver<String>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let deadline = std::time::Instant::now() + MOCK_WAIT;
        let mut stream = loop {
            match listener.accept() {
                Ok((stream, _)) => break stream,
                Err(_) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(5))
                }
                Err(_) => return,
            }
        };
        stream.set_nonblocking(false).ok();
        stream.set_read_timeout(Some(MOCK_WAIT)).ok();
        let mut buf = [0u8; 16 * 1024];
        let read = stream.read(&mut buf).unwrap_or(0);
        tx.send(String::from_utf8_lossy(&buf[..read]).into_owned())
            .ok();
        let reply = "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}";
        stream.write_all(reply.as_bytes()).ok();
    });
    (url, rx)
}

/// Requests here run on real threads, so the scheduler must allow the
/// wakes they cause and the waits on the mock server.
fn real_threads(cx: &mut VisualTestContext) {
    cx.executor().allow_parking();
}

fn with_console(
    p: &Entity<TestPanel>,
    cx: &mut VisualTestContext,
) -> Entity<crate::panels::console::ConsolePanel> {
    cx.set_global(crate::panels::history::RequestHistory::new());
    let console = cx.new(crate::panels::console::ConsolePanel::new);
    p.update(cx, |p, cx| p.set_console_panel(console.clone(), cx));
    console
}

fn query_key(p: &mut TestPanel) {
    p.auth_type = AuthType::ApiKey;
    p.api_key_location = ApiKeyLocation::QueryParam;
    p.api_key_name = "key".into();
    p.api_key_value = "s3cret".into();
}

#[gpui::test]
async fn the_console_logs_the_url_as_written(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    let console = with_console(&p, cx);
    let (url, rx) = mock_server();
    real_threads(cx);
    p.update(cx, |p, cx| {
        p.url = format!("{url}/x");
        query_key(p);
        p.send_request(cx);
    });
    cx.run_until_parked();
    rx.recv_timeout(MOCK_WAIT).expect("the request arrived");

    console.read_with(cx, |c, _| {
        let entry = c.entries.back().expect("the response is logged");
        assert_eq!(entry.url, format!("{url}/x"));
    });
}

#[gpui::test]
async fn a_trpc_call_sends_the_api_key_query(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    let (url, rx) = mock_server();
    real_threads(cx);
    p.update(cx, |p, cx| {
        p.set_request_mode(RequestMode::Trpc, cx);
        p.url = format!("{url}/trpc/");
        p.trpc_procedure = "user.list".into();
        query_key(p);
        p.send_trpc(cx);
    });
    cx.run_until_parked();
    let request = rx.recv_timeout(MOCK_WAIT).expect("the request arrived");
    assert!(request.contains("key=s3cret"), "{request}");
}

#[gpui::test]
async fn a_data_run_sends_the_auth_tab(cx: &mut TestAppContext) {
    let tmp = TempDir::new("data-run-auth");
    let csv = tmp.write("rows.csv", "id\n1\n");
    let (p, cx) = panel(cx);
    let (url, rx) = mock_server();
    real_threads(cx);
    p.update(cx, |p, cx| {
        p.url = format!("{url}/x");
        p.auth_type = AuthType::Bearer;
        p.bearer_token = "t0k".into();
        p.data.csv_path = Some(csv);
        p.run_with_csv(cx);
    });
    cx.run_until_parked();
    let request = rx.recv_timeout(MOCK_WAIT).expect("the request arrived");
    assert!(
        request.to_lowercase().contains("authorization: bearer t0k"),
        "{request}"
    );
}

#[gpui::test]
async fn a_malformed_csv_shows_its_error_and_stops_running(cx: &mut TestAppContext) {
    let tmp = TempDir::new("data-run-bad");
    let csv = tmp.write("rows.csv", "a,b\n1,2,3\n");
    let (p, cx) = panel(cx);
    real_threads(cx);
    p.update(cx, |p, cx| {
        p.url = "http://h.test".into();
        p.data.csv_path = Some(csv);
        p.run_with_csv(cx);
    });
    cx.run_until_parked();
    p.read_with(cx, |p, _| {
        assert!(!p.data.running);
        assert!(p.data.error.as_deref().is_some_and(|e| e.contains("CSV")));
    });
}

#[gpui::test]
async fn graphql_code_is_built_from_the_query(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| {
        p.set_request_mode(RequestMode::GraphQL, cx);
        p.url = "https://h.test/graphql".into();
        p.queue_editor(PendingEditor::GraphqlQuery, "{ countries { code } }".into());
        cx.notify();
    });
    cx.run_until_parked();
    p.update_in(cx, |p, window, cx| {
        p.generate_code(protide_core::codegen::Language::Curl, window, cx)
    });
    let code = p.read_with(cx, |p, _| p.codegen_content.clone().unwrap());
    assert!(code.contains("'POST'"), "{code}");
    assert!(code.contains("countries"), "{code}");
}

#[gpui::test]
async fn code_is_not_offered_for_live_connections_or_grpc(cx: &mut TestAppContext) {
    let (p, cx) = crate::panels::request::tests_url_row::with_url_row(cx);
    for mode in [
        RequestMode::WebSocket,
        RequestMode::SocketIo,
        RequestMode::Grpc,
    ] {
        p.update(cx, |p, cx| {
            p.set_request_mode(mode, cx);
            p.more_menu_open = true;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("more-code").is_none(), "{mode:?}");
        assert!(cx.debug_bounds("more-import").is_some(), "{mode:?}");
    }
}

#[gpui::test]
async fn the_schema_fetch_sends_the_headers_and_auth(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    let (url, rx) = mock_server();
    real_threads(cx);
    p.update(cx, |p, cx| {
        p.set_request_mode(RequestMode::GraphQL, cx);
        p.url = url;
        p.headers = vec![pair("x-team")];
        p.auth_type = AuthType::Bearer;
        p.bearer_token = "t0k".into();
        p.fetch_graphql_schema(cx);
    });
    cx.run_until_parked();
    let request = rx.recv_timeout(MOCK_WAIT).expect("the request arrived");
    let request = request.to_lowercase();
    assert!(request.contains("authorization: bearer t0k"), "{request}");
    assert!(request.contains("x-team: v"), "{request}");
}

#[gpui::test]
async fn an_unpicked_file_row_is_left_out_of_a_multipart_body(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, _| {
        p.body_type = BodyType::Form;
        let file = |key: &str, path: Option<&str>| FormField {
            key: key.into(),
            field_type: FormFieldType::File,
            file_path: path.map(Into::into),
            enabled: true,
            ..FormField::default()
        };
        p.form_data = vec![file("picked", Some("a.bin")), file("empty", None)];
        let body = p.build_execution_body(false, &HttpMethod::Post, "", &|s: &str| s.to_string());
        let ExecutionBody::Multipart(parts) = body else {
            panic!("expected multipart");
        };
        let names: Vec<_> = parts.iter().map(|part| part.name.as_str()).collect();
        assert_eq!(names, ["picked"]);
    });
}

#[gpui::test]
async fn an_unreadable_binary_body_fails_the_send(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    with_console(&p, cx);
    p.update(cx, |p, cx| {
        p.url = "http://127.0.0.1:9/x".into();
        p.method = HttpMethod::Post;
        p.body_type = BodyType::Binary;
        p.binary_file_path = Some("no/such/body.bin".into());
        p.send_request(cx);
    });
    cx.run_until_parked();
    p.read_with(cx, |p, cx| {
        let error = p.response_panel.read(cx).last_error().unwrap_or_default();
        assert!(error.contains("body.bin"), "{error}");
    });
}

#[gpui::test]
async fn a_proto_that_does_not_compile_is_reported(cx: &mut TestAppContext) {
    let tmp = TempDir::new("proto-bad");
    let proto = tmp.write(
        "bad.proto",
        "syntax = \"proto3\";\nimport \"missing.proto\";\nservice S {\n  rpc Go (A) returns (B);\n}\n",
    );
    let (p, cx) = panel(cx);
    let console = with_console(&p, cx);
    p.update(cx, |p, cx| p.load_grpc_proto_from_path(proto, cx));
    p.read_with(cx, |p, _| {
        assert_eq!(p.grpc_methods.len(), 1, "the text parse still runs")
    });
    console.read_with(cx, |c, _| {
        let entry = c.entries.back().expect("the parse error is logged");
        assert!(entry.error_details().contains("bad.proto"));
    });
}

#[gpui::test]
async fn run_settings_reads_the_settings_tab(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update_in(cx, |p, window, cx| {
        p.timeout_input
            .update(cx, |input, cx| input.set_value("7", window, cx));
        p.verify_ssl = false;
    });
    p.read_with(cx, |p, cx| {
        let settings = p.run_settings(cx);
        assert_eq!((settings.timeout_secs, settings.verify_ssl), (7, false));
    });
    p.update_in(cx, |p, window, cx| {
        p.timeout_input
            .update(cx, |input, cx| input.set_value("soon", window, cx));
    });
    p.read_with(cx, |p, cx| {
        let default = protide_core::collection_runner::RunSettings::default();
        assert_eq!(p.run_settings(cx).timeout_secs, default.timeout_secs);
    });
}

#[gpui::test]
async fn a_finished_response_emits_one_event(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    with_console(&p, cx);
    let (url, rx) = mock_server();
    real_threads(cx);
    let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let seen = events.clone();
    cx.update(|_, cx| {
        cx.subscribe(&p, move |_, event: &RequestEvent, _| {
            seen.borrow_mut().push(event.clone())
        })
        .detach()
    });
    p.update(cx, |p, cx| {
        p.url = format!("{url}/x");
        p.send_request(cx);
    });
    cx.run_until_parked();
    rx.recv_timeout(MOCK_WAIT).expect("the request arrived");
    cx.run_until_parked();

    let events = events.borrow();
    assert_eq!(events.len(), 1);
    let RequestEvent::HttpFinished {
        status,
        url: sent,
        method,
        ..
    } = &events[0];
    assert_eq!((*status, method.as_str()), (200, "GET"));
    assert_eq!(sent, &format!("{url}/x"));
}

#[gpui::test]
async fn a_data_run_uses_the_settings_timeout(cx: &mut TestAppContext) {
    const HOLD: std::time::Duration = std::time::Duration::from_secs(4);
    let tmp = TempDir::new("data-run-timeout");
    let csv = tmp.write("rows.csv", "id\n1\n");
    // Accepts the request and never answers it.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        if let Ok((stream, _)) = listener.accept() {
            std::thread::sleep(HOLD);
            drop(stream);
        }
    });
    let (p, cx) = panel(cx);
    real_threads(cx);
    p.update_in(cx, |p, window, cx| {
        p.timeout_input
            .update(cx, |input, cx| input.set_value("1", window, cx));
        p.url = format!("{url}/x");
        p.data.csv_path = Some(csv);
        p.run_with_csv(cx);
    });
    let started = std::time::Instant::now();
    cx.run_until_parked();
    assert!(started.elapsed() < HOLD, "the run waited past the timeout");
    p.read_with(cx, |p, _| {
        assert!(
            p.data
                .results
                .first()
                .is_some_and(|row| row.error.is_some())
        )
    });
}

#[gpui::test]
async fn a_data_run_asks_before_running_a_loaded_script(cx: &mut TestAppContext) {
    let tmp = TempDir::new("data-run-trust");
    let csv = tmp.write("rows.csv", "id\n1\n");
    let (p, cx) = panel(cx);
    let req = http_parser::parse("GET http://h.test/\n\n# @pre-script\nenv.set('a', '1');\n")
        .unwrap()
        .remove(0);
    p.update(cx, |p, cx| {
        p.load_from_parsed_request(&req, cx);
        p.data.csv_path = Some(csv);
        p.active_tab = DATA_TAB;
        cx.notify();
    });
    cx.run_until_parked();
    let run = cx
        .debug_bounds("data-run-btn")
        .expect("the run button is drawn");
    cx.simulate_click(run.center(), gpui::Modifiers::none());
    p.read_with(cx, |p, _| {
        assert!(p.pending_trust.is_some() && !p.data.running)
    });
}

// FIXED: the running button set a second hover style on the Primary button,
// which gpui rejects with a panic on the first frame of every data run.
#[gpui::test]
async fn a_running_data_run_draws_its_button(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| {
        p.active_tab = DATA_TAB;
        p.data.running = true;
        cx.notify();
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("data-run-btn").is_some());
}

#[gpui::test]
async fn the_trpc_schema_fetch_sends_the_headers_and_auth(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    let (url, rx) = mock_server();
    real_threads(cx);
    p.update(cx, |p, cx| {
        p.set_request_mode(RequestMode::Trpc, cx);
        p.url = url;
        p.headers = vec![pair("x-team")];
        p.auth_type = AuthType::Bearer;
        p.bearer_token = "t0k".into();
        p.fetch_trpc_schema(cx);
    });
    cx.run_until_parked();
    let request = rx.recv_timeout(MOCK_WAIT).expect("the request arrived");
    let request = request.to_lowercase();
    assert!(request.contains("authorization: bearer t0k"), "{request}");
    assert!(request.contains("x-team: v"), "{request}");
}

#[gpui::test]
async fn the_trpc_schema_fetch_sends_the_api_key_query(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    let (url, rx) = mock_server();
    real_threads(cx);
    p.update(cx, |p, cx| {
        p.set_request_mode(RequestMode::Trpc, cx);
        p.url = format!("{url}/trpc/");
        query_key(p);
        p.fetch_trpc_schema(cx);
    });
    cx.run_until_parked();
    let request = rx.recv_timeout(MOCK_WAIT).expect("the request arrived");
    assert!(request.starts_with("GET /trpc?key=s3cret "), "{request}");
}
