//! Interaction tests that drive real render()-registered on_click/dropdown
//! wiring via GPUI's in-process input simulation (`simulate_click`), not just
//! direct state mutation. This is the pattern GPUI's own maintainers (Zed)
//! use for their own component tests - see `debug_selector`/`debug_bounds`
//! in the vendored `gpui` crate. It requires no OS input injection and no
//! display server, unlike the xdotool/ydotool approach that doesn't work in
//! this sandbox.

#[cfg(test)]
mod tests {
    use crate::panels::explorer::ExplorerPanel;
    use crate::panels::request::RequestPanel;
    use crate::panels::request_types::{
        ApiKeyLocation, AuthType, BodyType, FormField, FormFieldType, GrpcMethodInfo,
        GrpcStreamingType, HttpMethod, RequestMode,
    };
    use crate::panels::response::ResponsePanel;
    use crate::test_support::init_theme;
    use gpui::{AppContext, Modifiers, TestAppContext, WeakEntity};
    use protide_core::codegen::Language as CodegenLanguage;
    use protide_core::execution::ws::TungsteniteExecutor;

    type TestPanel = RequestPanel<TungsteniteExecutor>;

    #[gpui::test]
    async fn test_mode_dropdown_click_opens_and_selects(cx: &mut TestAppContext) {
        init_theme(cx);
        let (panel, cx) = cx.add_window_view(|window, cx| {
            let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
            TestPanel::new(window, cx, response_panel)
        });
        cx.run_until_parked();

        panel.read_with(cx, |p, _| assert_eq!(p.request_mode, RequestMode::Http));
        panel.read_with(cx, |p, _| assert!(!p.mode_dropdown_open));

        let selector_bounds = cx
            .debug_bounds("mode-selector")
            .expect("mode-selector should be rendered in the URL bar");
        cx.simulate_click(selector_bounds.center(), Modifiers::none());
        cx.run_until_parked();

        panel.read_with(cx, |p, _| {
            assert!(
                p.mode_dropdown_open,
                "clicking the mode selector should open the dropdown"
            );
        });

        let ws_row_bounds = cx
            .debug_bounds("mode-WebSocket")
            .expect("WebSocket row should be rendered while the dropdown is open");
        cx.simulate_click(ws_row_bounds.center(), Modifiers::none());
        cx.run_until_parked();

        panel.read_with(cx, |p, _| {
            assert_eq!(
                p.request_mode,
                RequestMode::WebSocket,
                "clicking the WebSocket row should switch modes"
            );
            assert!(
                !p.mode_dropdown_open,
                "selecting a mode should close the dropdown"
            );
        });
    }

    #[gpui::test]
    async fn test_grpc_service_and_method_picker_click_flow(cx: &mut TestAppContext) {
        init_theme(cx);
        let (panel, cx) = cx.add_window_view(|window, cx| {
            let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
            TestPanel::new(window, cx, response_panel)
        });
        cx.run_until_parked();

        // Arrange: seed parsed proto data directly (bypassing real file I/O,
        // which isn't the concern of this test) and switch into gRPC mode so
        // the picker actually renders.
        panel.update(cx, |p, cx| {
            p.grpc_services = vec![
                "greeter.Greeter".to_string(),
                "employee.EmployeeService".to_string(),
            ];
            p.grpc_methods = vec![
                GrpcMethodInfo {
                    full_name: "greeter.Greeter/SayHello".to_string(),
                    streaming_type: GrpcStreamingType::Unary,
                },
                GrpcMethodInfo {
                    full_name: "greeter.Greeter/SayHellos".to_string(),
                    streaming_type: GrpcStreamingType::ServerStreaming,
                },
                GrpcMethodInfo {
                    full_name: "employee.EmployeeService/GetEmployee".to_string(),
                    streaming_type: GrpcStreamingType::Unary,
                },
            ];
            p.grpc_service = Some("greeter.Greeter".to_string());
            p.grpc_method = Some(GrpcMethodInfo {
                full_name: "greeter.Greeter/SayHello".to_string(),
                streaming_type: GrpcStreamingType::Unary,
            });
            p.set_request_mode(RequestMode::Grpc, cx);
        });
        cx.run_until_parked();

        // Act: open the service picker and switch to the second service -
        // this exercises the exact on_click wiring that was previously
        // missing entirely (the picker existed in state but nothing in
        // render() ever called toggle_grpc_service_picker/select_grpc_service).
        let svc_bounds = cx
            .debug_bounds("grpc-service-selector")
            .expect("service selector should render in gRPC mode");
        cx.simulate_click(svc_bounds.center(), Modifiers::none());
        cx.run_until_parked();
        panel.read_with(cx, |p, _| assert!(p.grpc_service_picker_open));

        let row_bounds = cx
            .debug_bounds("grpc-service-employee.EmployeeService")
            .expect("employee.EmployeeService row should render in the open picker");
        cx.simulate_click(row_bounds.center(), Modifiers::none());
        cx.run_until_parked();

        panel.read_with(cx, |p, _| {
            assert_eq!(p.grpc_service.as_deref(), Some("employee.EmployeeService"));
            assert!(
                !p.grpc_service_picker_open,
                "selecting a service should close its picker"
            );
            // select_grpc_service auto-picks the first method under the new service's prefix.
            assert_eq!(
                p.grpc_method.as_ref().map(|m| m.full_name.as_str()),
                Some("employee.EmployeeService/GetEmployee"),
            );
        });

        // Switch back to greeter.Greeter (directly - only the picker click
        // wiring is under test here, not this particular transition) and
        // exercise the method picker.
        panel.update(cx, |p, cx| {
            p.select_grpc_service("greeter.Greeter".to_string(), cx)
        });
        cx.run_until_parked();

        let method_bounds = cx
            .debug_bounds("grpc-method-selector")
            .expect("method selector should render");
        cx.simulate_click(method_bounds.center(), Modifiers::none());
        cx.run_until_parked();
        panel.read_with(cx, |p, _| assert!(p.grpc_method_picker_open));

        let hellos_bounds = cx
            .debug_bounds("grpc-method-greeter.Greeter/SayHellos")
            .expect("SayHellos row should render for the greeter.Greeter service");
        cx.simulate_click(hellos_bounds.center(), Modifiers::none());
        cx.run_until_parked();

        panel.read_with(cx, |p, _| {
            assert_eq!(
                p.grpc_method.as_ref().map(|m| m.full_name.as_str()),
                Some("greeter.Greeter/SayHellos")
            );
            assert_eq!(
                p.grpc_method.as_ref().map(|m| m.streaming_type),
                Some(GrpcStreamingType::ServerStreaming)
            );
            assert!(
                !p.grpc_method_picker_open,
                "selecting a method should close its picker"
            );
        });
    }

    #[gpui::test]
    async fn test_generate_code_includes_form_body_instead_of_dropping_it(cx: &mut TestAppContext) {
        init_theme(cx);
        let (panel, cx) = cx.add_window_view(|window, cx| {
            let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
            TestPanel::new(window, cx, response_panel)
        });
        cx.run_until_parked();

        panel.update(cx, |p, _cx| {
            p.url = "https://api.example.com/login".to_string();
            p.method = HttpMethod::Post;
            p.body_type = BodyType::Form;
            p.form_data = vec![
                FormField {
                    key: "username".to_string(),
                    value: "bob".to_string(),
                    field_type: FormFieldType::Text,
                    file_path: None,
                    enabled: true,
                },
                FormField {
                    key: "password".to_string(),
                    value: "secret".to_string(),
                    field_type: FormFieldType::Text,
                    file_path: None,
                    enabled: true,
                },
            ];
        });

        panel.update_in(cx, |p, window, cx| {
            p.generate_code(CodegenLanguage::Curl, window, cx);
        });
        cx.run_until_parked();

        panel.read_with(cx, |p, cx| {
            let generated = p.codegen_editor.read(cx).value().to_string();
            assert!(
                generated.contains("username=bob") && generated.contains("password=secret"),
                "generated code should contain the url-encoded form fields, got: {generated}",
            );
        });
    }

    #[gpui::test]
    async fn test_generate_code_flags_file_upload_instead_of_silently_dropping_it(
        cx: &mut TestAppContext,
    ) {
        init_theme(cx);
        let (panel, cx) = cx.add_window_view(|window, cx| {
            let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
            TestPanel::new(window, cx, response_panel)
        });
        cx.run_until_parked();

        panel.update(cx, |p, _cx| {
            p.url = "https://api.example.com/upload".to_string();
            p.method = HttpMethod::Post;
            p.body_type = BodyType::Form;
            p.form_data = vec![FormField {
                key: "file".to_string(),
                value: "report.pdf".to_string(),
                field_type: FormFieldType::File,
                file_path: Some("/tmp/report.pdf".into()),
                enabled: true,
            }];
        });

        panel.update_in(cx, |p, window, cx| {
            p.generate_code(CodegenLanguage::Python, window, cx);
        });
        cx.run_until_parked();

        panel.read_with(cx, |p, cx| {
            let generated = p.codegen_editor.read(cx).value().to_string();
            assert!(
                !generated.is_empty(),
                "a file-upload body should not silently produce an empty generated body",
            );
        });
    }

    /// Generated code must be the request the app sends: variables resolved
    /// from the active environment, auth applied the same way, and the
    /// body type's Content-Type present.
    #[gpui::test]
    async fn test_generate_code_reproduces_the_sent_request(cx: &mut TestAppContext) {
        init_theme(cx);
        let (panel, cx) = cx.add_window_view(|window, cx| {
            let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
            TestPanel::new(window, cx, response_panel)
        });
        let explorer = cx.new(|cx| ExplorerPanel::new(cx, WeakEntity::new_invalid()));
        explorer.update(cx, |e, cx| {
            e.set_env_variable("base_url", "http://localhost:3000", cx);
            e.set_env_variable("api_key", "k1", cx);
        });
        cx.run_until_parked();

        let generate = |cx: &mut gpui::VisualTestContext| {
            panel.update_in(cx, |p, window, cx| {
                p.generate_code(CodegenLanguage::Curl, window, cx);
            });
            cx.run_until_parked();
            panel.read_with(cx, |p, cx| p.codegen_editor.read(cx).value().to_string())
        };

        panel.update(cx, |p, cx| {
            p.set_explorer_panel(explorer.clone(), cx);
            p.url = "{{base_url}}/echo/env?key={{api_key}}".to_string();
            p.headers.clear();
            p.auth_type = AuthType::ApiKey;
            p.api_key_name = "token".to_string();
            p.api_key_value = "{{api_key}}".to_string();
            p.api_key_location = ApiKeyLocation::QueryParam;
        });
        let code = generate(cx);
        assert!(
            code.contains("'http://localhost:3000/echo/env?key=k1&token=k1'"),
            "variables or query api key not applied: {code}"
        );

        panel.update(cx, |p, _| {
            p.auth_type = AuthType::Bearer;
            p.bearer_token = "{{api_key}}".to_string();
            p.method = HttpMethod::Post;
        });
        panel.update_in(cx, |p, window, cx| {
            p.body_editor
                .update(cx, |s, cx| s.set_value("{\"a\": 1}", window, cx));
        });
        let code = generate(cx);
        assert!(
            code.contains("-H 'Authorization: Bearer k1'"),
            "bearer token not resolved: {code}"
        );
        assert!(
            code.contains("-H 'Content-Type: application/json'"),
            "JSON body without Content-Type: {code}"
        );
        assert!(!code.contains("{{"), "unresolved variable left: {code}");
    }
}

#[cfg(test)]
mod mode_and_tab_tests {
    use crate::panels::request::RequestPanel;
    use crate::panels::request_types::{AuthType, BodyType, RequestMode};
    use crate::panels::response::ResponsePanel;
    use crate::session::RequestDraft;
    use crate::test_support::init_theme;
    use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext};
    use protide_core::execution::ws::TungsteniteExecutor;

    type TestPanel = RequestPanel<TungsteniteExecutor>;

    const ALL_MODES: [RequestMode; 6] = [
        RequestMode::Http,
        RequestMode::GraphQL,
        RequestMode::WebSocket,
        RequestMode::SocketIo,
        RequestMode::Grpc,
        RequestMode::Trpc,
    ];

    fn panel(cx: &mut TestAppContext) -> (Entity<TestPanel>, &mut VisualTestContext) {
        init_theme(cx);
        cx.add_window_view(|window, cx| {
            let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
            TestPanel::new(window, cx, response_panel)
        })
    }

    #[test]
    fn every_mode_declares_at_least_one_tab() {
        for mode in ALL_MODES {
            assert!(
                !mode.tab_labels().is_empty(),
                "{mode:?} has no tabs, so no tab content could ever render"
            );
        }
    }

    #[gpui::test]
    async fn switching_protocol_resets_the_active_tab_into_range(cx: &mut TestAppContext) {
        // HTTP has the most tabs; every other mode has fewer, so a stale index
        // would point past the end of the new tab bar and blank the editor.
        let (p, cx) = panel(cx);
        for mode in ALL_MODES {
            p.update(cx, |p, cx| {
                p.set_request_mode(RequestMode::Http, cx);
                p.active_tab = RequestMode::Http.tab_labels().len() - 1;
                p.set_request_mode(mode, cx);
            });
            p.read_with(cx, |p, _| {
                assert_eq!(p.request_mode, mode);
                assert!(
                    p.active_tab < mode.tab_labels().len(),
                    "{mode:?}: active_tab {} is outside its {} tabs",
                    p.active_tab,
                    mode.tab_labels().len()
                );
            });
        }
    }

    #[gpui::test]
    async fn switching_protocol_never_overwrites_the_users_url(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        let url = "https://api.example.com/things";
        p.update(cx, |p, cx| {
            p.url = url.to_string();
            for mode in ALL_MODES {
                p.set_request_mode(mode, cx);
                assert_eq!(p.url, url, "{mode:?} replaced the user's URL");
            }
            p.set_request_mode(RequestMode::Http, cx);
            p.url.clear();
            p.set_request_mode(RequestMode::WebSocket, cx);
            assert_eq!(
                p.url, "wss://echo.websocket.org",
                "an empty URL gets the default"
            );
        });
    }

    #[gpui::test]
    async fn re_selecting_the_current_protocol_keeps_the_open_tab(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        p.update(cx, |p, cx| {
            p.set_request_mode(RequestMode::Http, cx);
            p.active_tab = 3;
            p.set_request_mode(RequestMode::Http, cx);
            assert_eq!(p.active_tab, 3, "a no-op mode change must not lose the tab");
        });
    }

    #[gpui::test]
    async fn loading_a_request_without_a_body_clears_the_previous_body(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        cx.run_until_parked();
        let req = http_parser::parse("GET https://example.com/users\n")
            .expect("valid request")
            .remove(0);
        p.update(cx, |p, cx| {
            p.body_type = BodyType::Raw;
            p.auth_type = AuthType::Bearer;
            p.bearer_token = "stale".to_string();
            p.load_from_parsed_request(&req, cx);
        });
        cx.run_until_parked();
        p.read_with(cx, |p, cx| {
            assert_eq!(p.body_editor.read(cx).value().to_string(), "");
            assert_eq!(p.body, "");
            assert_eq!(p.body_type, BodyType::Json);
            assert_eq!(p.auth_type, AuthType::None);
            assert_eq!(p.bearer_token, "");
        });
    }

    #[gpui::test]
    async fn a_typed_text_body_gets_a_content_type_unless_the_user_set_one(
        cx: &mut TestAppContext,
    ) {
        use protide_core::execution::ExecutionBody;
        let (p, cx) = panel(cx);
        let text = ExecutionBody::Text("{}".to_string());
        let user_ct = vec![("content-type".to_string(), "text/x-custom".to_string())];
        p.update(cx, |p, _| {
            for (body_type, expected) in [
                (BodyType::Json, "application/json"),
                (BodyType::Xml, "application/xml"),
                (BodyType::Form, "application/x-www-form-urlencoded"),
            ] {
                p.body_type = body_type;
                let mut headers = Vec::new();
                p.add_body_content_type(&mut headers, &text);
                assert_eq!(
                    headers,
                    vec![("Content-Type".to_string(), expected.to_string())]
                );
            }
            let mut headers = user_ct.clone();
            p.add_body_content_type(&mut headers, &text);
            assert_eq!(headers, user_ct, "a user Content-Type must win");
            let mut headers = Vec::new();
            p.add_body_content_type(&mut headers, &ExecutionBody::None);
            assert!(headers.is_empty(), "no body means no Content-Type");
        });
    }

    #[gpui::test]
    async fn switching_protocol_drops_any_in_progress_field_edit(cx: &mut TestAppContext) {
        // `active_edit` names a field of the *old* tab set; leaving it set would
        // route keystrokes into a field the new mode no longer shows.
        let (p, cx) = panel(cx);
        p.update(cx, |p, cx| {
            p.set_request_mode(RequestMode::Http, cx);
            p.edit_selection = 2..5;
            p.set_request_mode(RequestMode::GraphQL, cx);
            assert!(p.active_edit.is_none());
            assert_eq!(p.edit_selection, 0..0);
        });
    }

    #[gpui::test]
    async fn protocol_switches_fill_an_empty_url_with_a_usable_default(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        p.update(cx, |p, cx| {
            p.url.clear();
            p.set_request_mode(RequestMode::WebSocket, cx);
            assert!(
                p.url.starts_with("ws://") || p.url.starts_with("wss://"),
                "WebSocket mode left a non-ws URL: {}",
                p.url
            );
            p.url.clear();
            p.set_request_mode(RequestMode::Grpc, cx);
            assert!(p.url.contains("grpc"), "gRPC mode left {}", p.url);
        });
    }

    /// REGRESSION: the send shortcut ran the HTTP sender in every mode, so
    /// a connected WebSocket never got its message.
    #[gpui::test]
    async fn the_send_shortcut_sends_the_message_on_a_live_websocket(cx: &mut TestAppContext) {
        use crate::panels::request_types::WsConnectionState;
        use protide_core::execution::ws::WsCommand;

        let (p, cx) = panel(cx);
        let (tx, rx) = std::sync::mpsc::channel();
        p.update_in(cx, |p, window, cx| {
            p.set_request_mode(RequestMode::WebSocket, cx);
            p.ws_state = WsConnectionState::Connected;
            p.ws_send_tx = Some(tx);
            p.ws_message_editor
                .update(cx, |s, cx| s.set_value("ping", window, cx));
            p.send_or_connect(cx);
        });

        assert!(matches!(rx.try_recv(), Ok(WsCommand::Send(m)) if m == "ping"));
    }

    #[gpui::test]
    async fn the_url_cursor_stays_inside_a_replaced_url(cx: &mut TestAppContext) {
        // The default URLs are installed with the caret at the end; a caret left
        // beyond the new text would index past it on the next keystroke.
        let (p, cx) = panel(cx);
        p.update(cx, |p, cx| {
            for mode in ALL_MODES {
                p.set_request_mode(mode, cx);
                let n = p.url.chars().count();
                assert!(
                    p.url_selection.start <= n && p.url_selection.end <= n,
                    "{mode:?}: selection {:?} outside a {n}-char url",
                    p.url_selection
                );
            }
        });
    }

    // FIXED: `restore_from_draft` copied `draft.active_tab` verbatim. A session
    // file whose tab index does not exist in the restored protocol - hand
    // edited, truncated mid-write, or written by a build with a different tab
    // set - left `active_tab` past the end of the tab bar, and
    // `render_tab_content` fell through to a blank `div()`: an empty request
    // editor with no tab highlighted and no indication why.
    #[gpui::test]
    async fn restoring_a_draft_clamps_a_tab_index_the_protocol_does_not_have(
        cx: &mut TestAppContext,
    ) {
        let (p, cx) = panel(cx);
        for (protocol, mode) in [
            ("websocket", RequestMode::WebSocket),
            ("socketio", RequestMode::SocketIo),
            ("grpc", RequestMode::Grpc),
            ("trpc", RequestMode::Trpc),
            ("graphql", RequestMode::GraphQL),
            ("http", RequestMode::Http),
        ] {
            let draft = RequestDraft {
                protocol: protocol.to_string(),
                active_tab: 999,
                url: "https://x.test".to_string(),
                method: "GET".to_string(),
                ..Default::default()
            };
            p.update(cx, |p, cx| p.restore_from_draft(&draft, cx));
            p.read_with(cx, |p, _| {
                assert_eq!(p.request_mode, mode);
                assert!(
                    p.active_tab < mode.tab_labels().len(),
                    "{protocol}: restored active_tab {} is outside its {} tabs",
                    p.active_tab,
                    mode.tab_labels().len()
                );
            });
        }
    }

    #[gpui::test]
    async fn an_unknown_protocol_in_a_draft_falls_back_to_http(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        for protocol in ["", "quic", "HTTP", "graphQL"] {
            let draft = RequestDraft {
                protocol: protocol.to_string(),
                ..Default::default()
            };
            p.update(cx, |p, cx| p.restore_from_draft(&draft, cx));
            p.read_with(cx, |p, _| {
                assert_eq!(p.request_mode, RequestMode::Http, "protocol {protocol:?}");
            });
        }
    }

    #[gpui::test]
    async fn a_restored_draft_leaves_the_url_caret_inside_the_url(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        let draft = RequestDraft {
            protocol: "http".to_string(),
            // Multi-byte: a byte-based caret would land past the character count.
            url: "https://x.test/日本語?q=🎉".to_string(),
            method: "POST".to_string(),
            ..Default::default()
        };
        p.update(cx, |p, cx| p.restore_from_draft(&draft, cx));
        p.read_with(cx, |p, _| {
            let n = p.url.chars().count();
            assert_eq!(p.url_selection, n..n, "caret must sit at the end in chars");
        });
    }

    #[gpui::test]
    async fn a_draft_round_trips_through_capture_and_restore(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        p.update(cx, |p, cx| {
            p.set_request_mode(RequestMode::GraphQL, cx);
            p.url = "https://api.test/graphql".to_string();
            p.active_tab = 2;
            p.graphql_operation_name = "Me".to_string();
        });
        let draft = p.read_with(cx, |p, cx| p.capture_draft(cx));
        p.update(cx, |p, cx| {
            p.set_request_mode(RequestMode::Http, cx);
            p.url = "https://elsewhere.test".to_string();
            p.graphql_operation_name = String::new();
            p.restore_from_draft(&draft, cx);
        });
        p.read_with(cx, |p, _| {
            assert_eq!(p.request_mode, RequestMode::GraphQL);
            assert_eq!(p.url, "https://api.test/graphql");
            assert_eq!(p.active_tab, 2);
            assert_eq!(p.graphql_operation_name, "Me");
        });
    }

    /// Params padded to three blank rows while Headers kept one; every
    /// key value table now ends in exactly one blank row.
    #[gpui::test]
    async fn params_and_headers_end_in_one_blank_row(cx: &mut TestAppContext) {
        let (p, cx) = panel(cx);
        let trailing_blanks = |rows: &[crate::panels::request_types::KeyValuePair]| {
            rows.iter()
                .rev()
                .take_while(|r| r.key.is_empty() && r.value.is_empty())
                .count()
        };
        p.read_with(cx, |p, _| {
            assert_eq!(trailing_blanks(&p.params), 1);
            assert_eq!(trailing_blanks(&p.headers), 1);
        });
        p.update(cx, |p, cx| {
            p.url = "http://h.test/x".into();
            p.sync_params_from_url(cx);
            assert_eq!(p.params.len(), 1);
            p.url = "http://h.test/x?a=1".into();
            p.sync_params_from_url(cx);
            assert_eq!(p.params.len(), 2);
        });
    }

    fn key(keys: &str) -> gpui::KeyDownEvent {
        gpui::KeyDownEvent {
            keystroke: gpui::Keystroke::parse(keys).unwrap(),
            is_held: false,
            prefer_character_input: false,
        }
    }

    /// REGRESSION: the hand rolled inputs only honoured ctrl, so on macOS
    /// cmd-a selected nothing and typing "50" over "20" gave "2050".
    #[gpui::test]
    async fn select_all_with_the_platform_modifier_then_typing_replaces_a_param_value(
        cx: &mut TestAppContext,
    ) {
        use crate::panels::request_types::{EditTarget, KeyValuePair};
        let (p, cx) = panel(cx);
        p.update_in(cx, |p, window, cx| {
            p.params = vec![KeyValuePair {
                key: "limit".into(),
                value: "20".into(),
                enabled: true,
            }];
            p.start_editing(EditTarget::ParamValue(0), window, cx);
            for keys in ["secondary-a", "5->5", "0->0"] {
                p.handle_edit_key(&key(keys), cx);
            }
            assert_eq!(p.params[0].value, "50");
        });
    }

    #[gpui::test]
    async fn select_all_with_the_platform_modifier_then_typing_replaces_the_url(
        cx: &mut TestAppContext,
    ) {
        let (p, cx) = panel(cx);
        p.update(cx, |p, cx| {
            p.url = "http://old".into();
            for keys in ["secondary-a", "x->x"] {
                p.handle_url_key(&key(keys), cx);
            }
            assert_eq!(p.url, "x");
        });
    }
}

#[cfg(test)]
mod url_double_click_tests {
    use crate::panels::request::RequestPanel;
    use crate::panels::request::url_metrics::URL_CHAR_WIDTH;
    use crate::panels::response::ResponsePanel;
    use crate::test_support::init_theme;
    use gpui::{
        AppContext as _, Modifiers, MouseButton, MouseDownEvent, TestAppContext, point, px,
    };
    use protide_core::execution::ws::TungsteniteExecutor;
    use std::ops::Range;

    type TestPanel = RequestPanel<TungsteniteExecutor>;

    /// Double-click the URL bar at `char_index` and return the resulting
    /// selection, driving the real `render()`-registered `on_mouse_down` rather
    /// than calling `find_word_start` / `find_word_end` directly.
    ///
    /// `cx.simulate_click` hardcodes `click_count: 1`, so the double-click goes
    /// in as a raw `MouseDownEvent` - that count is exactly what
    /// `handle_url_mouse_down` branches on.
    async fn double_click_at(
        cx: &mut TestAppContext,
        url: &str,
        char_index: usize,
    ) -> Range<usize> {
        init_theme(cx);
        let (panel, cx) = cx.add_window_view(|window, cx| {
            let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
            TestPanel::new(window, cx, response_panel)
        });
        panel.update(cx, |p, cx| {
            p.url = url.to_string();
            cx.notify();
        });
        cx.run_until_parked();

        let bounds = cx
            .debug_bounds("url-input")
            .expect("url-input should be rendered in the URL bar");
        // `url_input_left` is captured during render by the canvas child, and
        // `index_for_x` divides by a fixed cell width - so aim at the middle
        // of the target character's cell.
        let left = panel.read_with(cx, |p, _| p.url_input_left);
        let x = left + char_index as f32 * URL_CHAR_WIDTH + URL_CHAR_WIDTH / 2.0;

        cx.simulate_event(MouseDownEvent {
            position: point(px(x), bounds.center().y),
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count: 2,
            first_mouse: false,
        });
        cx.run_until_parked();

        panel.read_with(cx, |p, _| p.url_selection.clone())
    }

    const URL: &str = "https://api.example.com";

    #[gpui::test]
    async fn a_double_click_inside_a_word_selects_that_word(cx: &mut TestAppContext) {
        assert_eq!(
            double_click_at(cx, URL, 0).await,
            0..5,
            "expected \"https\""
        );
    }

    #[gpui::test]
    async fn a_double_click_on_a_separator_selects_the_separator_run(cx: &mut TestAppContext) {
        // The behaviour the word_select fix chose, asserted end-to-end through
        // real mouse wiring: "://" rather than the old "https://api".
        assert_eq!(double_click_at(cx, URL, 5).await, 5..8, "expected \"://\"");
    }

    /// REGRESSION: click mapping subtracted only `url_input_left`, ignoring the
    /// horizontal scroll `render_url_text` had actually painted with. Once a URL
    /// was long enough to scroll, every click landed `url_scroll_offset /
    /// URL_CHAR_WIDTH` characters early - on a 264-char URL scrolled to the end,
    /// clicking the leftmost visible character gave index 0 instead of ~91.
    ///
    /// FIXED: the painted scroll is recorded as `url_render_scroll` and added
    /// back when mapping x to an index.
    #[gpui::test]
    async fn a_click_on_a_scrolled_url_hits_the_character_under_the_cursor(
        cx: &mut TestAppContext,
    ) {
        init_theme(cx);
        let (panel, cx) = cx.add_window_view(|window, cx| {
            let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
            TestPanel::new(window, cx, response_panel)
        });
        panel.update(cx, |p, cx| {
            p.url = format!("https://api.example.com/{}", "segment/".repeat(30));
            cx.notify();
        });
        cx.run_until_parked();

        let bounds = cx.debug_bounds("url-input").expect("url-input");
        // Focus, then park the caret at the end so the text scrolls.
        cx.simulate_click(bounds.center(), Modifiers::none());
        cx.run_until_parked();
        panel.update(cx, |p, cx| {
            let n = p.url.chars().count();
            p.url_selection = n..n;
            p.update_url_scroll();
            cx.notify();
        });
        cx.run_until_parked();

        let (left, scroll) = panel.read_with(cx, |p, _| (p.url_input_left, p.url_render_scroll));
        assert!(
            scroll > 0.0,
            "URL must actually be scrolled for this to test anything"
        );

        // The click lands half a cell into the visible text, so it hits the
        // character painted at `scroll + width / 2`. The leftmost cell can be
        // partly scrolled out, which is why this is not `scroll / width`.
        let expected = ((scroll + URL_CHAR_WIDTH / 2.0) / URL_CHAR_WIDTH) as usize;
        cx.simulate_event(MouseDownEvent {
            position: point(px(left + URL_CHAR_WIDTH / 2.0), bounds.center().y),
            modifiers: Modifiers::none(),
            button: MouseButton::Left,
            click_count: 1,
            first_mouse: false,
        });
        cx.run_until_parked();

        panel.read_with(cx, |p, _| {
            assert_eq!(
                p.url_selection.start, expected,
                "clicking the leftmost visible cell must select the character painted there"
            );
        });
    }

    /// Holds the panel in a narrow column, as side panels leave it.
    struct Narrow(gpui::Entity<TestPanel>);

    impl gpui::Render for Narrow {
        fn render(
            &mut self,
            _window: &mut gpui::Window,
            _cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            use gpui::{ParentElement, Styled};
            gpui::div()
                .flex()
                .size_full()
                .child(gpui::div().w(gpui::px(600.0)).child(self.0.clone()))
        }
    }

    #[gpui::test]
    async fn url_bar_buttons_collapse_when_side_panels_take_the_width(cx: &mut TestAppContext) {
        init_theme(cx);
        let (narrow, cx) = cx.add_window_view(|window, cx| {
            let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
            Narrow(cx.new(|cx| TestPanel::new(window, cx, response_panel)))
        });
        cx.simulate_resize(gpui::size(gpui::px(1600.0), gpui::px(900.0)));
        cx.run_until_parked();

        let panel = narrow.read_with(cx, |n, _| n.0.clone());
        panel.read_with(cx, |p, _| assert!(p.url_bar_compact));
    }

    #[gpui::test]
    async fn header_text_selects_and_only_the_chevron_folds(cx: &mut TestAppContext) {
        use protide_core::execution::ws::{WsDirection, WsMessage};

        init_theme(cx);
        cx.update(gpui_component::init);
        crate::test_support::bind_text_keys(cx);
        let (panel, cx) = cx.add_window_view(|window, cx| {
            let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
            TestPanel::new(window, cx, response_panel)
        });
        let msg = |direction, content: &str| WsMessage {
            direction,
            content: content.to_string(),
            timestamp: chrono::Local::now(),
        };
        panel.update(cx, |p, cx| {
            p.request_mode = crate::panels::request_types::RequestMode::WebSocket;
            p.active_tab = 0;
            let msgs = vec![
                msg(WsDirection::Sent, r#"{"id":1,"method":"ping"}"#),
                msg(WsDirection::Received, "``` not a fence ```"),
            ];
            p.ws_log.update(cx, |log, cx| log.push(msgs, cx));
            cx.notify();
        });
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("ws-messages").is_some(),
            "the message list should render with messages in it"
        );

        // Past the chevron and the arrow icon, on the lead text "Sent".
        let head = cx
            .debug_bounds("ws-msg-head-0")
            .expect("each message has a header");
        let on_text = gpui::point(head.left() + gpui::px(42.0), head.center().y);
        for click_count in 1..=2 {
            cx.simulate_event(gpui::MouseDownEvent {
                position: on_text,
                button: gpui::MouseButton::Left,
                modifiers: Modifiers::none(),
                click_count,
                first_mouse: false,
            });
            cx.simulate_event(gpui::MouseUpEvent {
                position: on_text,
                button: gpui::MouseButton::Left,
                modifiers: Modifiers::none(),
                click_count,
            });
        }
        cx.run_until_parked();
        cx.simulate_keystrokes("secondary-c");
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("Sent"));
        panel.read_with(cx, |p, cx| {
            assert!(
                p.ws_log.read(cx).folded.is_empty(),
                "text clicks never fold"
            );
        });

        let chevron = cx.debug_bounds("ws-msg-fold-0").expect("the fold chevron");
        cx.simulate_click(chevron.center(), Modifiers::none());
        cx.run_until_parked();
        panel.read_with(cx, |p, cx| {
            let folded = &p.ws_log.read(cx).folded;
            assert!(folded.contains(&0), "the chevron folds the card");
            assert!(!folded.contains(&1), "other messages stay open");
        });
        let chevron = cx
            .debug_bounds("ws-msg-fold-0")
            .expect("a folded card keeps it");
        cx.simulate_click(chevron.center(), Modifiers::none());
        cx.run_until_parked();
        panel.read_with(cx, |p, cx| assert!(p.ws_log.read(cx).folded.is_empty()));
    }

    #[gpui::test]
    async fn a_procedure_name_selects_and_a_plain_click_opens_it(cx: &mut TestAppContext) {
        use crate::components::selection::surface_of;
        use crate::panels::request::select::PG_LEAF;
        use crate::panels::request_types::{RequestMode, TrpcPlaygroundProc, TrpcProcKind};

        init_theme(cx);
        cx.update(gpui_component::init);
        crate::test_support::bind_text_keys(cx);
        let (panel, cx) = cx.add_window_view(|window, cx| {
            let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
            TestPanel::new(window, cx, response_panel)
        });
        panel.update(cx, |p, cx| {
            p.request_mode = RequestMode::Trpc;
            p.active_tab = 0;
            p.trpc_pg_procedures = vec![TrpcPlaygroundProc {
                kind: TrpcProcKind::Query,
                name: "user.get".to_string(),
            }];
            cx.notify();
        });
        cx.run_until_parked();

        let surface = surface_of(PG_LEAF, 0);
        let (keyed, menu) = crate::test_support::copy_selectable(cx, surface);
        assert_eq!(
            (keyed.as_deref(), menu.as_deref()),
            (Some("get"), Some("get"))
        );
        panel.read_with(cx, |p, _| {
            assert_eq!(p.trpc_pg_selected, None, "a drag selects text, not the row")
        });

        let leaf = crate::test_support::painted(cx, format!("selectable-{surface}"));
        cx.simulate_click(leaf.center(), Modifiers::none());
        cx.run_until_parked();
        panel.read_with(cx, |p, _| assert_eq!(p.trpc_pg_selected, Some(0)));
    }

    fn ws_messages(count: usize) -> Vec<protide_core::execution::ws::WsMessage> {
        use protide_core::execution::ws::{WsDirection, WsMessage};

        (0..count)
            .map(|i| WsMessage {
                direction: WsDirection::Received,
                content: format!("message {i}"),
                timestamp: chrono::Local::now(),
            })
            .collect()
    }

    #[gpui::test]
    async fn websocket_messages_lay_out_only_the_visible_rows(cx: &mut TestAppContext) {
        init_theme(cx);
        cx.update(gpui_component::init);
        let (panel, cx) = cx.add_window_view(|window, cx| {
            let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
            TestPanel::new(window, cx, response_panel)
        });
        panel.update(cx, |p, cx| {
            p.request_mode = crate::panels::request_types::RequestMode::WebSocket;
            p.active_tab = 0;
            p.ws_log
                .update(cx, |log, cx| log.push(ws_messages(200), cx));
            cx.notify();
        });
        cx.run_until_parked();

        assert!(
            cx.debug_bounds("ws-msg-head-199").is_some(),
            "the newest message should be in view"
        );
        assert!(
            cx.debug_bounds("ws-msg-head-0").is_none(),
            "a message far above the viewport should not be laid out"
        );
    }

    #[gpui::test]
    async fn websocket_list_tracks_the_ring_buffer_past_its_cap(cx: &mut TestAppContext) {
        init_theme(cx);
        let (panel, cx) = cx.add_window_view(|window, cx| {
            let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
            TestPanel::new(window, cx, response_panel)
        });
        panel.update(cx, |p, cx| {
            p.ws_log.update(cx, |log, cx| {
                let cap = log.entries.capacity();
                log.push(ws_messages(30), cx);
                log.push(ws_messages(cap + 50), cx);
                log.push(ws_messages(1), cx);
                assert_eq!(log.entries.len(), cap);
                assert_eq!(log.list.item_count(), log.entries.len());
            });
        });
    }

    /// A WebSocket panel showing one received message with `body`.
    fn ws_panel_with<'a>(
        cx: &'a mut TestAppContext,
        body: &str,
    ) -> (gpui::Entity<TestPanel>, &'a mut gpui::VisualTestContext) {
        use protide_core::execution::ws::{WsDirection, WsMessage};

        init_theme(cx);
        cx.update(gpui_component::init);
        crate::test_support::bind_text_keys(cx);
        let (panel, cx) = cx.add_window_view(|window, cx| {
            let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
            TestPanel::new(window, cx, response_panel)
        });
        panel.update(cx, |p, cx| {
            p.request_mode = crate::panels::request_types::RequestMode::WebSocket;
            p.active_tab = 0;
            let msg = WsMessage {
                direction: WsDirection::Received,
                content: body.to_string(),
                timestamp: chrono::Local::now(),
            };
            p.ws_log.update(cx, |log, cx| log.push(vec![msg], cx));
            cx.notify();
        });
        cx.run_until_parked();
        (panel, cx)
    }

    #[gpui::test]
    async fn a_json_websocket_message_folds_a_block_on_click(cx: &mut TestAppContext) {
        // Rows: { / "user": { / "id" / "name" / } / "ok" / }
        let (_panel, cx) = ws_panel_with(cx, r#"{"user":{"id":1,"name":"a"},"ok":true}"#);
        assert!(cx.debug_bounds("ws-json-0-7").is_some(), "starts unfolded");

        let user = cx.debug_bounds("ws-json-0-2").expect("the user block row");
        cx.simulate_click(user.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("ws-json-0-4").is_some());
        assert!(
            cx.debug_bounds("ws-json-0-5").is_none(),
            "the user block's rows should fold away"
        );

        let user = cx
            .debug_bounds("ws-json-0-2")
            .expect("the folded row stays");
        cx.simulate_click(user.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("ws-json-0-7").is_some(), "unfolds again");
    }

    #[gpui::test]
    async fn a_right_click_on_a_websocket_json_row_copies_its_value(cx: &mut TestAppContext) {
        // Rows: { / "id" / "name" / }
        let (_panel, cx) = ws_panel_with(cx, r#"{"id":1,"name":"ada"}"#);
        let name = cx.debug_bounds("ws-json-0-3").expect("the name row");
        cx.simulate_event(gpui::MouseDownEvent {
            position: name.center(),
            button: gpui::MouseButton::Right,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        });
        cx.run_until_parked();
        // The first item is Copy Value.
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("ada"));
    }

    #[gpui::test]
    async fn a_drag_across_websocket_json_rows_copies_their_text(cx: &mut TestAppContext) {
        // Rows: { / "id" / "name" / }
        let (_panel, cx) = ws_panel_with(cx, r#"{"id":1,"name":"ada"}"#);
        let id = cx.debug_bounds("ws-json-0-2").expect("the id row");
        let name = cx.debug_bounds("ws-json-0-3").expect("the name row");
        crate::test_support::drag(
            cx,
            gpui::point(id.left() + gpui::px(1.0), id.center().y),
            gpui::point(name.right() - gpui::px(1.0), name.center().y),
        );
        cx.simulate_keystrokes("secondary-c");
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("\"id\": 1,\n  \"name\": \"ada\""));
    }

    #[gpui::test]
    async fn a_plain_websocket_body_and_its_header_select_and_copy(cx: &mut TestAppContext) {
        let (_panel, cx) = ws_panel_with(cx, "hello `world`\nsecond line");
        let first = cx.debug_bounds("ws-text-0-0").expect("the first line");
        let last = cx.debug_bounds("ws-text-0-1").expect("the second line");
        crate::test_support::drag(
            cx,
            gpui::point(first.left() + gpui::px(1.0), first.center().y),
            gpui::point(last.right() - gpui::px(1.0), last.center().y),
        );
        cx.simulate_keystrokes("secondary-c");
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("hello `world`\nsecond line"));

        let head = cx.debug_bounds("ws-msg-head-0").expect("the header");
        cx.simulate_event(gpui::MouseDownEvent {
            position: gpui::point(head.left() + gpui::px(30.0), head.center().y),
            button: gpui::MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count: 3,
            first_mouse: false,
        });
        cx.simulate_mouse_up(head.center(), gpui::MouseButton::Left, Modifiers::none());
        cx.simulate_keystrokes("secondary-c");
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert!(
            copied
                .as_deref()
                .is_some_and(|text| text.starts_with("Received ")),
            "{copied:?}"
        );
        assert!(
            cx.debug_bounds("ws-text-0-0").is_some(),
            "selecting the header leaves the card open"
        );
    }

    #[gpui::test]
    async fn a_websocket_selection_survives_a_new_message(cx: &mut TestAppContext) {
        // Rows: { / "id" / "name" / }
        let (panel, cx) = ws_panel_with(cx, r#"{"id":1,"name":"ada"}"#);
        let id = cx.debug_bounds("ws-json-0-2").expect("the id row");
        let name = cx.debug_bounds("ws-json-0-3").expect("the name row");
        crate::test_support::drag(
            cx,
            gpui::point(id.left() + gpui::px(1.0), id.center().y),
            gpui::point(name.right() - gpui::px(1.0), name.center().y),
        );
        panel.update(cx, |p, cx| {
            p.ws_log.update(cx, |log, cx| log.push(ws_messages(1), cx));
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("secondary-c");
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("\"id\": 1,\n  \"name\": \"ada\""));
    }

    #[gpui::test]
    async fn a_big_json_websocket_message_starts_with_its_blocks_folded(cx: &mut TestAppContext) {
        let items: Vec<usize> = (0..300).collect();
        let body = serde_json::json!({ "items": items, "meta": { "a": 1 } }).to_string();
        let (_panel, cx) = ws_panel_with(cx, &body);

        // Rows: { / "items": [300 items] / "meta": {1 keys} / }
        assert!(cx.debug_bounds("ws-json-0-4").is_some());
        assert!(cx.debug_bounds("ws-json-0-5").is_none());
    }

    #[gpui::test]
    async fn a_json_websocket_message_is_parsed_once_across_frames(cx: &mut TestAppContext) {
        use crate::components::message_log::Body;

        let (panel, cx) = ws_panel_with(cx, r#"{"a":1,"b":2}"#);
        assert!(cx.debug_bounds("ws-json-0-4").is_some());

        // Cutting the cached rows shows whether later frames reparse the body.
        panel.update(cx, |p, cx| {
            p.ws_log.update(cx, |log, cx| {
                if let Some(Body::Tree(json)) = log.json.get_mut(&0) {
                    json.rows.truncate(1);
                }
                log.push(ws_messages(3), cx);
            });
            cx.notify();
        });
        cx.run_until_parked();
        panel.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();

        assert!(cx.debug_bounds("ws-json-0-1").is_some());
        assert!(
            cx.debug_bounds("ws-json-0-2").is_none(),
            "a later frame should draw the cached rows, not parse again"
        );
    }

    #[gpui::test]
    async fn a_body_too_big_for_the_ui_thread_becomes_a_tree_parsed_once(cx: &mut TestAppContext) {
        use crate::components::message_log::Body;

        let body = serde_json::json!({ "pad": "x".repeat(70_000), "a": 1 }).to_string();
        let (panel, cx) = ws_panel_with(cx, &body);
        // Rows: { / "pad" / "a" / }
        assert!(cx.debug_bounds("ws-json-0-4").is_some(), "the parse landed");

        panel.update(cx, |p, cx| {
            p.ws_log.update(cx, |log, _| {
                if let Some(Body::Tree(json)) = log.json.get_mut(&0) {
                    json.rows.truncate(1);
                }
            });
            cx.notify();
        });
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("ws-json-0-2").is_none(),
            "a later frame should draw the cached rows, not parse again"
        );
    }

    #[gpui::test]
    async fn a_long_tree_lays_out_a_page_of_rows_then_more_on_click(cx: &mut TestAppContext) {
        let items: Vec<usize> = (0..300).collect();
        let (_panel, cx) = ws_panel_with(cx, &serde_json::json!(items).to_string());
        // The root starts folded; open it to 302 rows.
        let root = cx.debug_bounds("ws-json-0-1").expect("the root row");
        cx.simulate_click(root.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("ws-json-0-200").is_some());
        assert!(cx.debug_bounds("ws-json-0-201").is_none(), "one page only");

        let more = cx.debug_bounds("ws-json-0-more").expect("a show more row");
        cx.simulate_click(more.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("ws-json-0-302").is_some(), "the next page");
        assert!(cx.debug_bounds("ws-json-0-more").is_none());
    }
}
