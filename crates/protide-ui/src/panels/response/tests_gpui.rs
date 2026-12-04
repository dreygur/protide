#[cfg(test)]
mod tests {
    use crate::panels::response::{ResponseData, ResponsePanel, Tab};
    use crate::test_support::{init_theme, menu_has};
    use gpui::TestAppContext;

    #[gpui::test]
    async fn test_response_panel_initial_state(cx: &mut TestAppContext) {
        init_theme(cx);
        let (panel, _cx) = cx.add_window_view(ResponsePanel::new);
        cx.run_until_parked();
        panel.read_with(cx, |p, _cx| {
            assert!(p.response.is_none());
            assert!(!p.loading);
            assert!(p.error.is_none());
            assert_eq!(p.active_tab, Tab::Body);
        });
    }

    #[gpui::test]
    async fn test_response_panel_set_loading(cx: &mut TestAppContext) {
        init_theme(cx);
        let (panel, _cx) = cx.add_window_view(ResponsePanel::new);
        panel.update(cx, |p, cx| p.set_loading(cx));
        cx.run_until_parked();
        panel.read_with(cx, |p, _cx| {
            assert!(p.loading);
            assert!(p.response.is_none());
        });
    }

    #[gpui::test]
    async fn test_response_panel_set_error_clears_loading(cx: &mut TestAppContext) {
        init_theme(cx);
        let (panel, _cx) = cx.add_window_view(ResponsePanel::new);
        panel.update(cx, |p, cx| p.set_loading(cx));
        panel.update(cx, |p, cx| {
            p.set_error("connection refused".to_string(), cx)
        });
        cx.run_until_parked();
        panel.read_with(cx, |p, _cx| {
            assert!(!p.loading);
            assert_eq!(p.error.as_deref(), Some("connection refused"));
        });
    }

    #[gpui::test]
    async fn invalid_json_with_a_json_content_type_is_flagged(cx: &mut TestAppContext) {
        init_theme(cx);
        let (panel, _cx) = cx.add_window_view(ResponsePanel::new);
        let data = |body: &str| ResponseData {
            status: 200,
            status_text: "OK".to_string(),
            headers: vec![("Content-Type".to_string(), "application/json".to_string())],
            body: body.to_string(),
            time: std::time::Duration::from_millis(1),
            size: body.len(),
        };
        panel.update(cx, |p, cx| p.set_response(data("{not json"), cx));
        panel.read_with(cx, |p, _| assert!(p.json_invalid));
        panel.update(cx, |p, cx| p.set_response(data("{}"), cx));
        panel.read_with(cx, |p, _| assert!(!p.json_invalid));
    }

    #[gpui::test]
    async fn test_response_panel_set_response(cx: &mut TestAppContext) {
        init_theme(cx);
        let (panel, _cx) = cx.add_window_view(ResponsePanel::new);
        let data = ResponseData {
            status: 200,
            status_text: "OK".to_string(),
            headers: vec![("content-type".to_string(), "application/json".to_string())],
            body: r#"{"ok":true}"#.to_string(),
            time: std::time::Duration::from_millis(42),
            size: 11,
        };
        panel.update(cx, |p, cx| p.set_response(data, cx));
        cx.run_until_parked();
        panel.read_with(cx, |p, _cx| {
            let resp = p.response.as_ref().unwrap();
            assert_eq!(resp.status, 200);
            assert!(!p.loading);
            assert!(p.error.is_none());
        });
    }

    #[gpui::test]
    async fn test_response_panel_set_response_clears_error(cx: &mut TestAppContext) {
        init_theme(cx);
        let (panel, _cx) = cx.add_window_view(ResponsePanel::new);
        panel.update(cx, |p, cx| p.set_error("old error".to_string(), cx));
        let data = ResponseData {
            status: 201,
            status_text: "Created".to_string(),
            headers: vec![],
            body: "{}".to_string(),
            time: std::time::Duration::ZERO,
            size: 2,
        };
        panel.update(cx, |p, cx| p.set_response(data, cx));
        cx.run_until_parked();
        panel.read_with(cx, |p, _cx| {
            assert!(p.error.is_none());
            assert!(p.response.is_some());
        });
    }

    #[gpui::test]
    async fn test_json_tree_collapse_reduces_rows(cx: &mut TestAppContext) {
        init_theme(cx);
        let (panel, _cx) = cx.add_window_view(ResponsePanel::new);
        panel.update(cx, |p, cx| {
            p.set_response(
                ResponseData {
                    status: 200,
                    status_text: "OK".to_string(),
                    headers: vec![("content-type".to_string(), "application/json".to_string())],
                    body: r#"{"a":{"b":1,"c":2},"d":3}"#.to_string(),
                    time: std::time::Duration::ZERO,
                    size: 25,
                },
                cx,
            );
        });
        cx.run_until_parked();
        let rows_before = panel.read_with(cx, |p, _| p.json_rows.len());
        assert!(rows_before > 0, "expected JSON rows after set_response");
        panel.update(cx, |p, cx| p.toggle_json_collapse("/a".to_string(), cx));
        cx.run_until_parked();
        let rows_after = panel.read_with(cx, |p, _| p.json_rows.len());
        assert!(
            rows_after < rows_before,
            "collapse must reduce row count: before={}, after={}",
            rows_before,
            rows_after
        );
    }

    // FIXED: "show more" was keyed by row index, so folding a block above an
    // expanded string moved the expansion onto whatever row took its index.
    #[gpui::test]
    async fn a_shown_string_stays_shown_after_a_fold_above_it(cx: &mut TestAppContext) {
        init_theme(cx);
        let (panel, cx) = cx.add_window_view(ResponsePanel::new);
        let body = format!(r#"{{"a":{{"b":1}},"c":"{}"}}"#, "x".repeat(3000));
        panel.update(cx, |p, cx| {
            p.set_response(
                ResponseData {
                    status: 200,
                    status_text: "OK".to_string(),
                    headers: vec![("content-type".to_string(), "application/json".to_string())],
                    size: body.len(),
                    body,
                    time: std::time::Duration::ZERO,
                },
                cx,
            )
        });
        cx.run_until_parked();
        // Rows: { / "a": { / "b" / } / "c" / }
        let cut_short = cx
            .debug_bounds("json-row-5")
            .expect("the c row")
            .size
            .height;

        let actions = panel.update(cx, |_, cx| ResponsePanel::json_row_actions(cx));
        cx.update(|_, cx| (actions.expand)("/c".to_string(), cx));
        panel.update(cx, |p, cx| p.toggle_json_collapse("/a".to_string(), cx));
        cx.run_until_parked();
        // Rows: { / "a": {1 keys} / "c" / }
        let shown = cx
            .debug_bounds("json-row-3")
            .expect("the c row")
            .size
            .height;
        assert!(shown > cut_short * 2.0, "{shown:?} vs {cut_short:?}");
    }

    // FIXED: the row's right click bubbled to the body, so both the row's
    // copy menu and the body's Copy Response / Clear menu opened.
    #[gpui::test]
    async fn a_right_click_on_a_json_row_opens_only_the_row_menu(cx: &mut TestAppContext) {
        init_theme(cx);
        let (panel, cx) = cx.add_window_view(ResponsePanel::new);
        let body = r#"{"a":1}"#.to_string();
        panel.update(cx, |p, cx| {
            p.set_response(
                ResponseData {
                    status: 200,
                    status_text: "OK".to_string(),
                    headers: vec![("content-type".to_string(), "application/json".to_string())],
                    size: body.len(),
                    body,
                    time: std::time::Duration::ZERO,
                },
                cx,
            )
        });
        cx.run_until_parked();
        let row = cx.debug_bounds("json-row-2").expect("the a row");
        cx.simulate_event(gpui::MouseDownEvent {
            position: row.center(),
            button: gpui::MouseButton::Right,
            modifiers: gpui::Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        });
        cx.run_until_parked();
        assert!(menu_has(cx, "Copy Path"), "the row menu opens");
        assert!(!menu_has(cx, "Copy Response"), "the body menu stays shut");
    }

    // FIXED: the viewer's right click bubbled to the body, so the input's
    // own menu and the body's Copy Response / Clear menu both opened. The
    // read only wrapper stops it (pinned in `code_editor`); a real Input
    // cannot open its native menu in a test window, so this pins the body
    // viewer to that wrapper.
    #[gpui::test]
    async fn the_body_viewer_is_the_read_only_code_viewer(cx: &mut TestAppContext) {
        init_theme(cx);
        cx.update(gpui_component::init);
        let (panel, cx) = cx.add_window_view(ResponsePanel::new);
        let body = "plain text body".to_string();
        panel.update(cx, |p, cx| {
            p.set_response(
                ResponseData {
                    status: 200,
                    status_text: "OK".to_string(),
                    headers: vec![("content-type".to_string(), "text/plain".to_string())],
                    size: body.len(),
                    body,
                    time: std::time::Duration::ZERO,
                },
                cx,
            )
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("read-only-input").is_some());
    }

    #[gpui::test]
    async fn a_drag_over_multibyte_text_copies_whole_characters(cx: &mut TestAppContext) {
        init_theme(cx);
        let (panel, cx) = cx.add_window_view(ResponsePanel::new);
        let body = r#"{"日本":"é🎉語"}"#.to_string();
        panel.update(cx, |p, cx| {
            p.set_response(
                ResponseData {
                    status: 200,
                    status_text: "OK".to_string(),
                    headers: vec![("content-type".to_string(), "application/json".to_string())],
                    size: body.len(),
                    body,
                    time: std::time::Duration::ZERO,
                },
                cx,
            );
        });
        cx.run_until_parked();
        // Rows: { / "日本": "é🎉語" / }
        let row = cx.debug_bounds("json-row-2").expect("the leaf row");
        crate::test_support::drag(
            cx,
            gpui::point(row.left() + gpui::px(1.0), row.center().y),
            gpui::point(row.right() - gpui::px(1.0), row.center().y),
        );
        let clip = cx.read_from_clipboard().and_then(|c| c.text());
        assert_eq!(clip.as_deref(), Some("\"日本\": \"é🎉語\""));
    }
}

#[cfg(test)]
mod header_selection_tests {
    use crate::panels::response::{ResponseData, ResponsePanel, Tab};
    use crate::test_support::{
        bind_text_keys, copy_from_menu, drag, init_theme, menu_has, painted,
    };
    use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, px};

    fn response(headers: Vec<(&str, &str)>) -> ResponseData {
        ResponseData {
            status: 200,
            status_text: "OK".to_string(),
            headers: headers
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            body: String::new(),
            time: std::time::Duration::ZERO,
            size: 0,
        }
    }

    /// A panel on the Headers tab of a response carrying `headers`.
    fn headers_panel<'a>(
        cx: &'a mut TestAppContext,
        headers: Vec<(&str, &str)>,
    ) -> (Entity<ResponsePanel>, &'a mut VisualTestContext) {
        init_theme(cx);
        bind_text_keys(cx);
        let (panel, cx) = cx.add_window_view(ResponsePanel::new);
        panel.update(cx, |p, cx| {
            p.set_response(response(headers), cx);
            p.set_tab(Tab::Headers, cx);
        });
        cx.run_until_parked();
        (panel, cx)
    }

    /// Drags across the whole value cell of shown header `row`.
    fn drag_value(cx: &mut VisualTestContext, row: usize) {
        let value = painted(cx, format!("hdr-value-{row}"));
        drag(
            cx,
            gpui::point(value.left() + px(1.0), value.top() + px(1.0)),
            gpui::point(value.right() - px(1.0), value.bottom() - px(1.0)),
        );
    }

    fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
        cx.read_from_clipboard().and_then(|item| item.text())
    }

    // FIXED: the table hides set-cookie, but hit testing and copy indexed
    // every header, so the row above the drag was copied.
    #[gpui::test]
    async fn a_drag_copies_the_header_shown_not_a_hidden_one(cx: &mut TestAppContext) {
        let (_panel, cx) = headers_panel(cx, vec![("set-cookie", "a=1"), ("x-one", "alpha")]);
        drag_value(cx, 0);
        assert_eq!(clipboard(cx).as_deref(), Some("alpha"));
    }

    // FIXED: rows were hit tested at a fixed height, so every row under a
    // wrapped value was missed.
    #[gpui::test]
    async fn a_drag_below_a_wrapped_value_copies_its_own_row(cx: &mut TestAppContext) {
        let long = "w".repeat(2000);
        let (_panel, cx) = headers_panel(cx, vec![("x-long", &long), ("x-two", "beta")]);
        drag_value(cx, 1);
        assert_eq!(clipboard(cx).as_deref(), Some("beta"));
    }

    #[gpui::test]
    async fn rows_copy_as_name_value_lines_by_key_and_by_menu(cx: &mut TestAppContext) {
        let (_panel, cx) = headers_panel(cx, vec![("a", "1"), ("b", "2")]);
        let first = painted(cx, "hdr-row-0".to_string());
        let last = painted(cx, "hdr-value-1".to_string());
        drag(
            cx,
            gpui::point(first.left() + px(1.0), first.center().y),
            gpui::point(last.right() - px(1.0), last.center().y),
        );
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
        cx.simulate_keystrokes("secondary-c");
        assert_eq!(clipboard(cx).as_deref(), Some("a: 1\nb: 2"));

        cx.simulate_mouse_down(first.center(), MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        assert!(!menu_has(cx, "Copy Response"), "the body menu stays shut");
        assert_eq!(copy_from_menu(cx, "Copy").as_deref(), Some("a: 1\nb: 2"));
    }

    #[gpui::test]
    async fn a_request_error_selects_and_copies(cx: &mut TestAppContext) {
        let (panel, cx) = headers_panel(cx, vec![]);
        panel.update(cx, |p, cx| {
            p.set_error("connection refused".to_string(), cx)
        });
        cx.run_until_parked();
        let surface = crate::panels::response::json_select::Site::Error.key(0);
        let text = painted(cx, format!("selectable-{surface}"));
        drag(
            cx,
            gpui::point(text.left() + px(1.0), text.center().y),
            gpui::point(text.right() - px(1.0), text.center().y),
        );
        cx.simulate_keystrokes("secondary-c");
        assert_eq!(clipboard(cx).as_deref(), Some("connection refused"));

        cx.simulate_mouse_down(text.center(), MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(
            copy_from_menu(cx, "Copy").as_deref(),
            Some("connection refused")
        );
    }

    // FIXED: the extracted value sat in a disabled input, drawn at half
    // strength; it is selectable text at full colour now.
    #[gpui::test]
    async fn an_extracted_value_selects_and_copies(cx: &mut TestAppContext) {
        let (panel, cx) = headers_panel(cx, vec![]);
        panel.update(cx, |p, cx| {
            let mut json = response(vec![]);
            json.body = r#"{"user":{"id":7}}"#.to_string();
            p.set_response(json, cx);
            p.set_tab(Tab::Extract, cx);
            p.extraction_result = Some(Ok(r#"{"id":7}"#.to_string()));
            p.extraction_text = "{\n  \"id\": 7\n}".into();
        });
        cx.run_until_parked();
        let surface = crate::panels::response::json_select::Site::ExtractValue.key(0);
        let text = painted(cx, format!("selectable-{surface}"));
        cx.simulate_click(text.center(), Modifiers::none());
        cx.simulate_keystrokes("secondary-a secondary-c");
        assert_eq!(clipboard(cx).as_deref(), Some("{\n  \"id\": 7\n}"));

        cx.simulate_mouse_down(text.center(), MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(
            copy_from_menu(cx, "Copy").as_deref(),
            Some("{\n  \"id\": 7\n}")
        );
    }

    // FIXED: a header selection outlived its tab, so Cmd+C on the Body tab
    // copied text the user could not see.
    #[gpui::test]
    async fn a_selection_on_a_hidden_tab_neither_copies_nor_stays(cx: &mut TestAppContext) {
        let (panel, cx) = headers_panel(cx, vec![("x-one", "alpha")]);
        panel.update(cx, |p, cx| {
            let mut json = response(vec![("x-one", "alpha")]);
            json.body = r#"{"a":1}"#.to_string();
            p.set_response(json, cx);
        });
        cx.run_until_parked();
        drag_value(cx, 0);
        panel.update(cx, |p, cx| p.set_tab(Tab::Body, cx));
        cx.run_until_parked();

        cx.write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
        cx.simulate_keystrokes("secondary-c");
        assert_eq!(clipboard(cx).unwrap_or_default(), "");
        let row = painted(cx, "json-row-1".to_string());
        cx.simulate_mouse_down(row.center(), MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        panel.read_with(cx, |p, _| {
            assert_eq!(crate::components::selection::selection_text(p), None);
        });
        assert!(menu_has(cx, "Copy Path"), "the row menu opens");
        assert!(!menu_has(cx, "Copy"));
    }

    // FIXED: the Extract tab kept the last response's result after a new one.
    #[gpui::test]
    async fn a_new_response_clears_the_extracted_value(cx: &mut TestAppContext) {
        let (panel, _cx) = headers_panel(cx, vec![]);
        panel.update(_cx, |p, cx| {
            p.extraction_result = Some(Ok("7".to_string()));
            p.extraction_text = "7".into();
            p.set_response(response(vec![]), cx);
            assert!(p.extraction_result.is_none());
            assert!(p.extraction_text.is_empty());
        });
    }

    // FIXED: Clear dropped only `response`, so the JSON rows, bodies and
    // selection stayed copyable with nothing on screen.
    #[gpui::test]
    async fn clearing_a_response_leaves_nothing_to_copy(cx: &mut TestAppContext) {
        let (panel, _cx) = headers_panel(cx, vec![]);
        panel.update(_cx, |p, cx| {
            let mut json = response(vec![]);
            json.body = r#"{"a":1}"#.to_string();
            p.set_response(json, cx);
            p.extraction_result = Some(Ok("1".to_string()));
            p.clear_response(cx);
            assert!(p.response.is_none());
            assert!(p.json_value.is_none() && p.json_rows.is_empty());
            assert!(p.raw_body().is_empty() && p.formatted_body().is_empty());
            assert!(p.extraction_result.is_none());
        });
    }
}

#[cfg(test)]
mod json_selection_tests {
    use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, px};

    use crate::components::selection::selection_text;
    use crate::panels::response::{ResponseData, ResponsePanel};
    use crate::test_support::{
        bind_text_keys, copy_from_menu, drag, init_theme, menu_has, painted,
    };

    fn json_response(body: &str) -> ResponseData {
        ResponseData {
            status: 200,
            status_text: "OK".to_string(),
            headers: vec![("content-type".to_string(), "application/json".to_string())],
            body: body.to_string(),
            time: std::time::Duration::ZERO,
            size: body.len(),
        }
    }

    fn panel_with<'a>(
        cx: &'a mut TestAppContext,
        body: &str,
    ) -> (Entity<ResponsePanel>, &'a mut VisualTestContext) {
        init_theme(cx);
        bind_text_keys(cx);
        let (panel, cx) = cx.add_window_view(ResponsePanel::new);
        panel.update(cx, |p, cx| p.set_response(json_response(body), cx));
        cx.run_until_parked();
        (panel, cx)
    }

    /// Drags from the start of row `from` to the end of row `to`, counted
    /// from 1 as the gutter shows them.
    fn drag_rows(cx: &mut VisualTestContext, from: usize, to: usize) {
        let first = painted(cx, format!("json-row-{from}"));
        let last = painted(cx, format!("json-row-{to}"));
        drag(
            cx,
            gpui::point(first.left() + px(1.0), first.center().y),
            gpui::point(last.right() - px(1.0), last.center().y),
        );
    }

    fn clipboard(cx: &mut VisualTestContext) -> Option<String> {
        cx.read_from_clipboard().and_then(|item| item.text())
    }

    fn selected(panel: &Entity<ResponsePanel>, cx: &mut VisualTestContext) -> Option<String> {
        panel.read_with(cx, |p, _| selection_text(p))
    }

    #[gpui::test]
    async fn a_wrap_mode_drag_copies_source_json_on_release_and_on_cmd_c(cx: &mut TestAppContext) {
        // Rows: { / "id": 1 / "name": "ada" / }
        let (_panel, cx) = panel_with(cx, r#"{"id":1,"name":"ada"}"#);
        let want = "\"id\": 1,\n  \"name\": \"ada\"";
        drag_rows(cx, 2, 3);
        assert_eq!(clipboard(cx).as_deref(), Some(want));

        cx.write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
        cx.simulate_keystrokes("secondary-c");
        assert_eq!(clipboard(cx).as_deref(), Some(want));
    }

    #[gpui::test]
    async fn a_perf_mode_drag_selects_and_copies(cx: &mut TestAppContext) {
        let body = serde_json::to_string(&(0..2100).collect::<Vec<u32>>()).expect("JSON");
        // Rows: [ / 0 / 1 / ... past the wrap mode limit
        let (_panel, cx) = panel_with(cx, &body);
        drag_rows(cx, 2, 3);
        assert_eq!(clipboard(cx).as_deref(), Some("0,\n  1"));
    }

    #[gpui::test]
    async fn the_row_menu_offers_copy_of_the_selection(cx: &mut TestAppContext) {
        let (_panel, cx) = panel_with(cx, r#"{"id":1,"name":"ada"}"#);
        drag_rows(cx, 2, 3);
        let row = cx.debug_bounds("json-row-2").expect("the id row");
        cx.simulate_mouse_down(row.center(), MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        assert!(menu_has(cx, "Copy Value"));
        assert_eq!(
            copy_from_menu(cx, "Copy").as_deref(),
            Some("\"id\": 1,\n  \"name\": \"ada\"")
        );
    }

    #[gpui::test]
    async fn a_fold_above_the_selection_keeps_it_on_its_rows(cx: &mut TestAppContext) {
        // Rows: { / "a": { / "b": 1 / } / "c": 2 / "d": 3 / }
        let (panel, cx) = panel_with(cx, r#"{"a":{"b":1},"c":2,"d":3}"#);
        drag_rows(cx, 5, 6);
        panel.update(cx, |p, cx| p.toggle_json_collapse("/a".to_string(), cx));
        cx.run_until_parked();
        assert_eq!(
            selected(&panel, cx).as_deref(),
            Some("\"c\": 2,\n  \"d\": 3")
        );
    }

    #[gpui::test]
    async fn a_new_response_clears_the_previous_json_selection(cx: &mut TestAppContext) {
        let (panel, cx) = panel_with(cx, r#"{"a":"b"}"#);
        drag_rows(cx, 2, 2);
        assert!(selected(&panel, cx).is_some());
        panel.update(cx, |p, cx| {
            p.set_response(json_response(r#"{"a":"abcdeé"}"#), cx)
        });
        cx.run_until_parked();
        assert_eq!(selected(&panel, cx), None);
    }

    #[gpui::test]
    async fn escape_clears_a_read_only_viewer_selection(cx: &mut TestAppContext) {
        let (panel, cx) = panel_with(cx, "plain body");
        let viewer = panel.read_with(cx, |p, _| p.body_viewer.clone());
        // A focused input paints through a gpui_component Root, which a
        // test window cannot hold, so focus ends before the next frame.
        cx.update(|window, cx| {
            viewer.update(cx, |state, cx| {
                state.focus(window, cx);
                state.set_selected_range(0..5, cx);
            });
            window.dispatch_action(Box::new(gpui_component::input::Escape), cx);
            window.blur();
        });
        cx.run_until_parked();
        viewer.read_with(cx, |state, _| assert!(state.selected_range().is_empty()));
    }
}

#[cfg(test)]
mod chrome_tests {
    use crate::panels::response::{BodyViewMode, ResponseData, ResponseEvent, ResponsePanel};
    use crate::test_support::init_theme;
    use gpui::{
        AppContext, Context, Entity, IntoElement, Modifiers, MouseButton, ParentElement, Render,
        Styled, TestAppContext, VisualTestContext, Window, div, px,
    };

    fn json(body: &str) -> ResponseData {
        ResponseData {
            status: 200,
            status_text: "OK".to_string(),
            headers: vec![("content-type".to_string(), "application/json".to_string())],
            body: body.to_string(),
            time: std::time::Duration::ZERO,
            size: body.len(),
        }
    }

    fn panel(cx: &mut TestAppContext) -> (Entity<ResponsePanel>, &mut VisualTestContext) {
        init_theme(cx);
        let (panel, cx) = cx.add_window_view(ResponsePanel::new);
        panel.update(cx, |p, cx| p.set_response(json(r#"{"a":1}"#), cx));
        cx.run_until_parked();
        (panel, cx)
    }

    #[gpui::test]
    async fn the_collapse_button_asks_the_window_to_fold_the_panel(cx: &mut TestAppContext) {
        let (panel, cx) = panel(cx);
        let events = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let seen = events.clone();
        cx.update(|_, cx| {
            cx.subscribe(&panel, move |_, event: &ResponseEvent, _| {
                seen.borrow_mut().push(*event)
            })
            .detach()
        });
        let button = cx.debug_bounds("response-collapse").expect("the button");
        cx.simulate_click(button.center(), Modifiers::none());
        assert_eq!(*events.borrow(), [ResponseEvent::ToggleCollapse]);
    }

    #[gpui::test]
    async fn the_view_picker_switches_the_body_view(cx: &mut TestAppContext) {
        let (panel, cx) = panel(cx);
        let trigger = cx.debug_bounds("response-view-mode").expect("the picker");
        cx.simulate_click(trigger.center(), Modifiers::none());
        let raw = cx.debug_bounds("bvm-raw").expect("the Raw option");
        cx.simulate_click(raw.center(), Modifiers::none());
        panel.read_with(cx, |p, _| {
            assert!(p.body_view_mode == BodyViewMode::Raw);
            assert!(!p.view_menu_open);
        });
    }

    // FIXED: a JSON body shown as a tree was also loaded, highlighted, into
    // the hidden code viewer, which held most of a large response's memory.
    #[gpui::test]
    async fn only_a_shown_code_viewer_holds_the_body(cx: &mut TestAppContext) {
        let (panel, cx) = panel(cx);
        let viewer_text = |cx: &mut VisualTestContext| {
            let viewer = panel.read_with(cx, |p, _| p.body_viewer.clone());
            viewer.read_with(cx, |state, _| state.value().to_string())
        };
        assert_eq!(viewer_text(cx), "");

        panel.update(cx, |p, cx| p.set_body_view(BodyViewMode::Raw, cx));
        cx.run_until_parked();
        assert_eq!(viewer_text(cx), r#"{"a":1}"#);

        panel.update(cx, |p, cx| p.set_body_view(BodyViewMode::Pretty, cx));
        cx.run_until_parked();
        assert_eq!(viewer_text(cx), "");
    }

    /// The panel `left` px from the window's edge, as beside the request.
    struct Offset(Entity<ResponsePanel>);

    impl Render for Offset {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().pl(px(300.0)).child(self.0.clone())
        }
    }

    // FIXED: the body menu took window coordinates as the panel's own, so
    // beside the request it opened far right of the click.
    #[gpui::test]
    async fn the_body_menu_opens_at_the_click_in_a_panel_off_the_window_edge(
        cx: &mut TestAppContext,
    ) {
        init_theme(cx);
        let (_, cx) = cx.add_window_view(|window, cx| {
            let panel = cx.new(|cx| ResponsePanel::new(window, cx));
            panel.update(cx, |p, cx| p.set_response(json(r#"{"a":1}"#), cx));
            Offset(panel)
        });
        cx.run_until_parked();
        let tree = cx.debug_bounds("json-tree").expect("the tree");
        let at = gpui::point(tree.left() + px(40.0), tree.bottom() - px(40.0));
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        let item = cx
            .debug_bounds("menu-item-Copy Response")
            .expect("the body menu");
        assert!((item.left() - at.x).abs() < px(2.0), "{item:?} vs {at:?}");
    }

    /// The panel squeezed to 200px, as beside the code panel.
    struct Narrow(Entity<ResponsePanel>);

    impl Render for Narrow {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().h_full().w(px(200.0)).child(self.0.clone())
        }
    }

    // FIXED: a narrow response panel clipped its last tabs, and a mouse
    // wheel could not reach them: the strip scrolled on both axes, so the
    // wheel moved the empty vertical one.
    #[gpui::test]
    async fn a_wheel_scrolls_tabs_that_do_not_fit_into_view(cx: &mut TestAppContext) {
        init_theme(cx);
        let (_, cx) =
            cx.add_window_view(|window, cx| Narrow(cx.new(|cx| ResponsePanel::new(window, cx))));
        cx.run_until_parked();
        let strip = cx.debug_bounds("tab-Body").expect("the Body tab");
        let hidden = cx.debug_bounds("tab-Extract").expect("the Extract tab");
        assert!(hidden.right() > px(200.0), "Extract fits: {hidden:?}");

        cx.simulate_event(gpui::ScrollWheelEvent {
            position: strip.center(),
            delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.0), px(-500.0))),
            ..Default::default()
        });
        cx.run_until_parked();
        let shown = cx.debug_bounds("tab-Extract").expect("the Extract tab");
        assert!(
            shown.right() <= px(200.0),
            "Extract still clipped: {shown:?}"
        );
    }
}
