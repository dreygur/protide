use super::RequestPanel;
use super::script_trust::ALL_SCRIPTS;
use super::select::{DATA_RESULT, DATA_ROW, DATA_STATUS};
use crate::components::ui_kit::{ButtonKind, button};
use crate::panels::file_dialog::{self, Pick};
use crate::panels::request_types::DataRunRow;
use crate::theme::{self, MONO_FONT, text};
use gpui::{
    Context, FontWeight, IntoElement, MouseButton, ParentElement, Styled, div, prelude::*, px,
};
use protide_core::execution::ws::WebSocketExecutor;
use std::collections::HashMap;

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_data_tab(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let running = self.data_running;
        let csv_name = self
            .csv_path
            .as_ref()
            .and_then(|p| p.file_name()?.to_str().map(str::to_string));
        // Each column: its width (None fills the rest) and its header.
        let cols = [
            (Some(40.0), "Row"),
            (Some(60.0), "Status"),
            (None, "Result"),
        ];
        let cell = |(w, _): (Option<f32>, &str)| {
            div().map(|el| match w {
                Some(w) => el.w(px(w)).flex_none(),
                None => el.flex_1().min_w_0(),
            })
        };

        div()
            .w_full()
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        button("data-csv-btn", ButtonKind::Secondary, cx)
                            .h(px(26.0))
                            .px(px(10.0))
                            .bg(c.bg_chip)
                            .border_color(gpui::transparent_black())
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| this.pick_csv_file(cx)),
                            )
                            .child("Browse CSV"),
                    )
                    .child(
                        div().flex_1().min_w_0().text_size(px(text::BODY)).map(
                            |el| match &csv_name {
                                Some(name) => el
                                    .font_family(MONO_FONT)
                                    .text_color(c.text_primary)
                                    .child(name.clone()),
                                None => el.text_color(c.text_muted).child("No CSV selected"),
                            },
                        ),
                    ),
            )
            .child(
                button("data-run-btn", ButtonKind::Primary, cx)
                    .w_full()
                    .when(running, |el| {
                        el.bg(c.bg_chip)
                            .text_color(c.text_muted)
                            .font_weight(FontWeight::MEDIUM)
                            .cursor_default()
                            .hover(|s| s.bg(c.bg_chip))
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if !this.data_running {
                                this.run_trusted(ALL_SCRIPTS, Self::run_with_csv, cx);
                            }
                        }),
                    )
                    .child(if running {
                        "Running…"
                    } else {
                        "Run with CSV"
                    }),
            )
            .when(!self.data_results.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_px()
                        .text_size(px(text::META))
                        .child(
                            div()
                                .h(px(22.0))
                                .px(px(4.0))
                                .flex()
                                .items_center()
                                .bg(c.bg_chip)
                                .text_color(c.text_muted)
                                .children(cols.map(|col| cell(col).child(col.1))),
                        )
                        .children(self.data_results.iter().enumerate().map(|(i, row)| {
                            let status = row.status.map_or_else(|| "-".into(), |s| s.to_string());
                            let (result, color) = if row.passed {
                                ("Passed".to_string(), c.success)
                            } else {
                                let err = row.error.clone();
                                (err.unwrap_or_else(|| "Failed".into()), c.error)
                            };
                            div()
                                .min_h(px(22.0))
                                .px(px(4.0))
                                .pt(px(4.0))
                                .pb(px(3.0))
                                .flex()
                                .items_start()
                                .line_height(px(15.0))
                                .child(
                                    cell(cols[0])
                                        .font_family(MONO_FONT)
                                        .text_color(c.text_muted)
                                        .child(self.text(
                                            DATA_ROW,
                                            i,
                                            (row.row + 1).to_string(),
                                            cx,
                                        )),
                                )
                                .child(
                                    cell(cols[1])
                                        .font_family(MONO_FONT)
                                        .text_color(c.text_primary)
                                        .child(self.text(DATA_STATUS, i, status, cx)),
                                )
                                .child(cell(cols[2]).text_color(color).child(self.text(
                                    DATA_RESULT,
                                    i,
                                    result,
                                    cx,
                                )))
                        })),
                )
            })
            .into_any_element()
    }

    pub(super) fn pick_csv_file(&mut self, cx: &mut Context<Self>) {
        file_dialog::prompt(
            cx,
            Pick::File,
            |d| d.set_title("Select CSV File").add_filter("CSV", &["csv"]),
            |this, path, cx| {
                this.csv_path = Some(path);
                this.data_results.clear();
                cx.notify();
            },
        );
    }

    pub(super) fn run_with_csv(&mut self, cx: &mut Context<Self>) {
        let Some(csv_path) = self.csv_path.clone() else {
            return;
        };
        let csv_content = match std::fs::read_to_string(&csv_path) {
            Ok(s) => s,
            Err(e) => {
                log::error!("Failed to read CSV: {e}");
                return;
            }
        };

        let env_state = self
            .explorer_panel
            .as_ref()
            .map(|p| p.read(cx).env_state().clone());
        let env_vars: HashMap<String, String> = env_state
            .as_ref()
            .and_then(|e| e.active())
            .map(|env| {
                env.variables
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            })
            .unwrap_or_default();

        let request = self.build_http_request_model(cx);

        self.data_results.clear();
        self.data_running = true;
        cx.notify();

        let (tx, rx) = async_channel::unbounded::<
            protide_core::collection_runner::data_driven::DataDrivenProgress,
        >();

        std::thread::spawn(move || {
            let _ = protide_core::collection_runner::data_driven::run_data_driven(
                &request,
                &csv_content,
                env_vars,
                tx,
            );
        });

        cx.spawn(async move |panel, cx| {
            while let Ok(event) = rx.recv().await {
                use protide_core::collection_runner::data_driven::DataDrivenProgress;
                let done = matches!(event, DataDrivenProgress::Done);
                panel
                    .update(cx, |this, cx| match event {
                        DataDrivenProgress::Starting { .. } => {}
                        DataDrivenProgress::Completed { result, .. } => {
                            let row = DataRunRow {
                                row: result.row,
                                status: result.result.as_ref().ok().map(|r| r.status),
                                passed: result.result.is_ok(),
                                error: result.result.err(),
                            };
                            this.data_results.push(row);
                            cx.notify();
                        }
                        DataDrivenProgress::Done => {
                            this.data_running = false;
                            cx.notify();
                        }
                    })
                    .ok();
                if done {
                    break;
                }
            }
        })
        .detach();
    }

    pub(super) fn build_http_request_model(&self, cx: &gpui::App) -> http_parser::Request {
        let body_content = self.body_editor.read(cx).value().to_string();
        let pre = self.pre_script_editor.read(cx).value().to_string();
        let post = self.post_script_editor.read(cx).value().to_string();
        let tests = self.tests_editor.read(cx).value().to_string();

        let headers: Vec<http_parser::KeyValue> = self
            .headers
            .iter()
            .filter(|h| !h.key.is_empty())
            .map(|h| http_parser::KeyValue {
                key: h.key.clone(),
                value: h.value.clone(),
                enabled: h.enabled,
            })
            .collect();

        http_parser::Request {
            meta: http_parser::RequestMeta::default(),
            method: http_parser::HttpMethod::from_str(self.method.as_str())
                .unwrap_or(http_parser::HttpMethod::Get),
            url: self.url.clone(),
            headers,
            body: if body_content.is_empty() {
                None
            } else {
                Some(body_content)
            },
            scripts: http_parser::Scripts {
                pre_script: if pre.is_empty() { None } else { Some(pre) },
                post_script: if post.is_empty() { None } else { Some(post) },
                tests: if tests.is_empty() { None } else { Some(tests) },
            },
            line: 0,
        }
    }
}
