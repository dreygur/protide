//! GraphQL, gRPC and tRPC: the fields, counts and results each mode shows.

use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};
use protide_core::execution::CANCELLED;
use protide_core::execution::ws::TungsteniteExecutor;

use crate::panels::request::{GqlSchemaType, GraphqlSchemaState, RequestPanel};
use crate::panels::request_types::{GrpcMethodInfo, GrpcStreamingType, KeyValuePair, RequestMode};
use crate::panels::response::ResponsePanel;
use crate::test_support::init_theme;

type TestPanel = RequestPanel<TungsteniteExecutor>;

const SCHEMA_TAB: usize = 4;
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
