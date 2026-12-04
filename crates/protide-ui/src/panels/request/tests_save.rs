//! Saving a request loaded from a multi request .http file.

use crate::panels::console::ConsolePanel;
use crate::panels::request::{RequestMode, RequestPanel};
use crate::panels::request_types::{
    ApiKeyLocation, AuthType, BodyType, EditTarget, FormField, FormFieldType, HttpMethod,
    KeyValuePair, PendingEditor,
};
use crate::panels::response::ResponsePanel;
use crate::test_support::{TempDir, init_theme};
use gpui::{AppContext, Entity, TestAppContext, VisualTestContext};
use std::path::Path;

type TestPanel = RequestPanel;

const USERS: &str = "\
### List users
# @name list

GET {{base}}/users?limit=20

### Create user
# @name create-user

POST {{base}}/users
Content-Type: application/json

{\"name\": \"a\"}

# @set id = $.id

# @tests
expect(response.status).toBe(201);

### Login
# @name login

POST {{base}}/login
";

fn panel(cx: &mut TestAppContext) -> (Entity<TestPanel>, &mut VisualTestContext) {
    init_theme(cx);
    cx.add_window_view(|window, cx| {
        let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
        TestPanel::new(window, cx, response_panel)
    })
}

/// Load request `index` of `file` the way the explorer does, then render so
/// the queued editor contents land.
fn load(p: &Entity<TestPanel>, cx: &mut VisualTestContext, file: &Path, index: usize) {
    let content = std::fs::read_to_string(file).unwrap();
    let req = http_parser::parse(&content).unwrap().remove(index);
    p.update(cx, |p, cx| {
        p.load_file_request(file.to_path_buf(), index, req, content, cx)
    });
    cx.run_until_parked();
}

#[gpui::test]
async fn saving_the_middle_request_keeps_the_other_requests(cx: &mut TestAppContext) {
    let tmp = TempDir::new("save-multi");
    let file = tmp.write("users.http", USERS);
    let (p, cx) = panel(cx);
    load(&p, cx, &file, 1);

    p.update(cx, |p, cx| {
        p.url = "{{base}}/people".into();
        p.save_request(cx);
    });

    let saved = std::fs::read_to_string(&file).unwrap();
    let blocks = http_parser::parse_blocks(&saved).unwrap();
    assert_eq!(blocks.len(), 3, "no request may be dropped:\n{saved}");
    assert_eq!(blocks[0].request.url, "{{base}}/users?limit=20");
    assert_eq!(blocks[2].request.meta.name.as_deref(), Some("login"));
    let edited = &blocks[1];
    assert_eq!(edited.title.as_deref(), Some("Create user"));
    assert_eq!(edited.request.url, "{{base}}/people");
    assert_eq!(edited.request.meta.name.as_deref(), Some("create-user"));
    assert_eq!(edited.request.meta.variable_extractions[0].name, "id");
    assert!(edited.request.scripts.tests.is_some());
    assert_eq!(
        saved.replace("{{base}}/people", "{{base}}/users"),
        USERS,
        "only the edited URL may change"
    );
}

#[gpui::test]
async fn disabled_headers_survive_a_load_and_save(cx: &mut TestAppContext) {
    let tmp = TempDir::new("save-disabled");
    let text = "### One\n\nGET https://a.test/x\nAccept: */*\n# X-Debug: 1\nX-On: 2\n";
    let file = tmp.write("one.http", text);
    let (p, cx) = panel(cx);
    load(&p, cx, &file, 0);

    p.read_with(cx, |p, _| {
        let rows: Vec<_> = p
            .headers
            .iter()
            .filter(|h| !h.key.is_empty())
            .map(|h| (h.key.as_str(), h.enabled))
            .collect();
        assert_eq!(
            rows,
            vec![("Accept", true), ("X-Debug", false), ("X-On", true)]
        );
    });
    p.update(cx, |p, cx| p.save_request(cx));

    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}

#[gpui::test]
async fn saving_an_unchanged_single_request_file_rewrites_nothing(cx: &mut TestAppContext) {
    let tmp = TempDir::new("save-single");
    // Has a body: a GET would currently inherit the default body (B5).
    let single = "### One\n# @name one\n\nPUT https://a.test/x\nAccept: */*\n\n{\"a\": 1}\n";
    let file = tmp.write("one.http", single);
    let (p, cx) = panel(cx);
    load(&p, cx, &file, 0);

    p.update(cx, |p, cx| p.save_request(cx));

    assert_eq!(std::fs::read_to_string(&file).unwrap(), single);
}

#[gpui::test]
async fn the_apps_own_save_is_not_an_external_change(cx: &mut TestAppContext) {
    let tmp = TempDir::new("save-watch");
    let file = tmp.write("users.http", USERS);
    let (p, cx) = panel(cx);
    load(&p, cx, &file, 2);

    p.update(cx, |p, cx| {
        p.url = "{{base}}/signin".into();
        p.save_request(cx);
    });
    let on_disk = std::fs::read_to_string(&file).unwrap();
    p.read_with(cx, |p, _| {
        assert!(!p.is_external_change(&file, Some(&on_disk)));
        assert!(p.is_external_change(&file, Some("GET https://other.test\n")));
        assert!(!p.is_external_change(&tmp.join("other.http"), Some("x")));
    });
}

#[gpui::test]
async fn an_edit_marks_the_request_dirty_until_it_is_saved(cx: &mut TestAppContext) {
    let tmp = TempDir::new("save-dirty");
    let file = tmp.write("users.http", USERS);
    let (p, cx) = panel(cx);
    load(&p, cx, &file, 1);
    p.read_with(cx, |p, _| assert_eq!(p.dirty_location(), None));

    p.update(cx, |p, cx| {
        p.url = "{{base}}/people".into();
        cx.notify();
    });
    cx.run_until_parked();
    p.read_with(cx, |p, _| {
        assert_eq!(p.dirty_location(), Some((file.clone(), 1)));
    });

    p.update(cx, |p, cx| assert!(p.save_request(cx)));
    cx.run_until_parked();
    p.read_with(cx, |p, _| assert_eq!(p.dirty_location(), None));
}

#[gpui::test]
async fn a_new_request_saves_no_default_headers(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| assert_eq!(p.build_request(cx).headers, vec![]));
}

#[gpui::test]
async fn a_protocol_switch_that_is_reverted_is_not_dirty(cx: &mut TestAppContext) {
    let tmp = TempDir::new("save-protocol-dirty");
    let file = tmp.write("users.http", USERS);
    let (p, cx) = panel(cx);
    load(&p, cx, &file, 0);

    p.update(cx, |p, cx| p.set_request_mode(RequestMode::WebSocket, cx));
    cx.run_until_parked();
    p.read_with(cx, |p, _| assert!(p.dirty_location().is_some()));

    p.update(cx, |p, cx| p.set_request_mode(RequestMode::Http, cx));
    cx.run_until_parked();
    p.read_with(cx, |p, _| assert_eq!(p.dirty_location(), None));
}

const EMPLOYEE_PROTO: &str = include_str!("../../../../../e2e/grpc/employee.proto");

#[gpui::test]
async fn a_grpc_request_keeps_its_service_and_method_path(cx: &mut TestAppContext) {
    let tmp = TempDir::new("save-grpc");
    let proto = tmp.write("employee.proto", EMPLOYEE_PROTO);
    let without = "### A\n# @protocol grpc\n\nGRPC grpc://{{host}}/e2e.testing.EmployeeService/ListEmployees\n\n{}\n";
    let with = format!(
        "### B\n# @protocol grpc\n# @proto {}\n\nGRPC grpc://{{{{host}}}}/e2e.testing.EmployeeService/CreateEmployee\n\n{{}}\n",
        proto.display()
    );
    let (p, cx) = panel(cx);
    for text in [without.to_string(), with] {
        let file = tmp.write("grpc.http", &text);
        load(&p, cx, &file, 0);
        p.read_with(cx, |p, _| assert_eq!(p.url, "grpc://{{host}}"));
        p.update(cx, |p, cx| p.save_request(cx));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }
}

#[gpui::test]
async fn grpc_and_trpc_requests_without_a_body_save_none(cx: &mut TestAppContext) {
    let tmp = TempDir::new("save-no-body");
    let (p, cx) = panel(cx);
    for text in [
        "### A\n# @protocol grpc\n\nGRPC grpc://{{host}}/e2e.testing.EmployeeService/ListEmployees\n",
        "### B\n# @protocol trpc\n\nPOST http://{{host}}/trpc/user.list\n",
    ] {
        let file = tmp.write("no-body.http", text);
        load(&p, cx, &file, 0);
        p.update(cx, |p, cx| p.save_request(cx));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
    }
}

#[gpui::test]
async fn a_history_load_detaches_the_editor_from_its_file(cx: &mut TestAppContext) {
    let tmp = TempDir::new("save-history");
    let file = tmp.write("users.http", USERS);
    let (p, cx) = panel(cx);
    load(&p, cx, &file, 1);

    p.update(cx, |p, cx| {
        p.load_from_history("GET".into(), "https://h.test".into(), vec![], None, cx)
    });

    // With no loaded location a save asks for a file instead of
    // overwriting request 1.
    p.read_with(cx, |p, _| assert_eq!(p.loaded_location(), None));
}

#[gpui::test]
async fn a_websocket_message_survives_load_and_save(cx: &mut TestAppContext) {
    let tmp = TempDir::new("save-ws-message");
    let text = "### Echo\n# @protocol websocket\n\nWEBSOCKET ws://h.test\n\nHello from Protide!\n";
    let file = tmp.write("ws.http", text);
    let (p, cx) = panel(cx);
    load(&p, cx, &file, 0);

    p.read_with(cx, |p, cx| {
        assert_eq!(p.ws_message_editor.read(cx).value(), "Hello from Protide!")
    });
    p.update(cx, |p, cx| assert!(p.save_request(cx)));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);
}

#[gpui::test]
async fn an_api_key_in_the_query_is_saved_in_the_url(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| {
        p.url = "https://h.test/x".into();
        p.auth_type = AuthType::ApiKey;
        p.api_key_location = ApiKeyLocation::QueryParam;
        p.api_key_name = "api key".into();
        p.api_key_value = "{{key}}".into();
        assert_eq!(p.build_request(cx).url, "https://h.test/x?api+key={{key}}");
    });
}

#[gpui::test]
async fn basic_auth_with_only_a_password_is_sent_as_saved(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| {
        p.auth_type = AuthType::Basic;
        p.basic_password = "pw".into();
        let saved = p.build_request(cx).headers;
        let sent = p.build_auth_headers(&|s: &str| s.to_string());
        assert_eq!(saved.len(), 1);
        assert_eq!(sent, vec![(saved[0].key.clone(), saved[0].value.clone())]);
    });
}

#[gpui::test]
async fn an_import_keeps_a_head_method(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| {
        p.import_text = "curl -X HEAD https://h.test/x".into();
        p.execute_import(cx);
        assert_eq!(p.method, HttpMethod::Custom("HEAD".into()));
    });
}

#[gpui::test]
async fn an_import_detaches_the_editor_from_its_file(cx: &mut TestAppContext) {
    let tmp = TempDir::new("save-import");
    let file = tmp.write("users.http", USERS);
    let (p, cx) = panel(cx);
    load(&p, cx, &file, 1);

    p.update(cx, |p, cx| {
        p.import_text = "curl https://h.test/other".into();
        p.execute_import(cx);
    });

    // A save now asks for a file instead of overwriting request 1.
    p.read_with(cx, |p, _| assert_eq!(p.loaded_location(), None));
}

#[gpui::test]
async fn a_form_with_a_file_saves_only_its_text_fields(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| {
        p.method = HttpMethod::Post;
        p.body_type = BodyType::Form;
        p.form_data = vec![
            FormField {
                key: "a".into(),
                value: "b".into(),
                enabled: true,
                ..FormField::default()
            },
            FormField {
                key: "doc".into(),
                value: "r.pdf".into(),
                field_type: FormFieldType::File,
                file_path: Some("r.pdf".into()),
                enabled: true,
            },
        ];
        assert_eq!(p.build_request(cx).body.as_deref(), Some("a=b"));
    });
}

#[gpui::test]
async fn a_failed_save_reports_why_in_the_console(cx: &mut TestAppContext) {
    let tmp = TempDir::new("save-gone");
    let file = tmp.write("users.http", USERS);
    let (p, cx) = panel(cx);
    let console = cx.new(ConsolePanel::new);
    p.update(cx, |p, cx| p.set_console_panel(console.clone(), cx));
    load(&p, cx, &file, 0);
    std::fs::remove_file(&file).unwrap();

    p.update(cx, |p, cx| assert!(!p.save_request(cx)));
    console.read_with(cx, |c, _| {
        let entry = c.entries.back().expect("the failure is logged");
        assert!(entry.error_details().contains("users.http"));
    });
}

#[gpui::test]
async fn editing_the_url_keeps_disabled_params(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| {
        p.url = "https://h.test/x?a=1".into();
        p.sync_params_from_url(cx);
        p.params.insert(
            1,
            KeyValuePair {
                key: "off".into(),
                value: "2".into(),
                enabled: false,
            },
        );
        p.url = "https://h.test/x?a=1&c=3".into();
        p.sync_params_from_url(cx);
        let keys: Vec<_> = p
            .params
            .iter()
            .map(|k| (k.key.as_str(), k.enabled))
            .collect();
        assert_eq!(
            keys,
            [("a", true), ("c", true), ("off", false), ("", false)]
        );
    });
}

#[gpui::test]
async fn a_session_draft_keeps_the_websocket_message(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| {
        p.queue_editor(PendingEditor::WsMessage, "ping 1".into());
        cx.notify();
    });
    cx.run_until_parked();
    let draft = p.read_with(cx, |p, cx| p.capture_draft(cx));
    p.update(cx, |p, cx| {
        p.queue_editor(PendingEditor::WsMessage, "other".into());
        p.restore_from_draft(&draft, cx);
        cx.notify();
    });
    cx.run_until_parked();
    p.read_with(cx, |p, cx| {
        assert_eq!(p.ws_message_editor.read(cx).value(), "ping 1")
    });
}

#[gpui::test]
async fn the_url_query_fills_the_params_decoded(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| {
        p.url = "https://h.test/users?name=j%20o&age=30".into();
        p.sync_params_from_url(cx);
        let pairs: Vec<_> = p
            .params
            .iter()
            .map(|row| (row.key.as_str(), row.value.as_str(), row.enabled))
            .collect();
        assert_eq!(
            pairs,
            [("name", "j o", true), ("age", "30", true), ("", "", false)]
        );
    });
}

/// Disabled rows stay out of the URL; a key alone and a value alone both
/// stay in it.
#[gpui::test]
async fn the_params_build_the_url_query(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    let row = |key: &str, value: &str, enabled| KeyValuePair {
        key: key.into(),
        value: value.into(),
        enabled,
    };
    p.update(cx, |p, cx| {
        p.url = "https://h.test/s".into();
        p.params = vec![
            row("q", "rust programming", true),
            row("debug", "true", false),
            row("verbose", "", true),
            row("", "value", true),
        ];
        p.sync_url_from_params(cx);
        assert_eq!(p.url, "https://h.test/s?q=rust+programming&verbose&=value");
    });
}

/// The cursor lands after the last char of the next field, not at its byte
/// length, which runs past the end of multibyte text.
#[gpui::test]
async fn tab_puts_the_cursor_at_the_end_of_the_next_field(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| {
        p.headers = vec![KeyValuePair {
            key: "k".into(),
            value: "café".into(),
            enabled: true,
        }];
        p.active_edit = Some(EditTarget::HeaderKey(0));
        p.move_to_next_field(cx);
        assert_eq!(p.edit_selection, 4..4);
    });
}
