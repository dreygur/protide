use super::RequestPanel;
use super::in_flight::run_blocking;
use super::script_trust::ALL_SCRIPTS;
use super::select::{DATA_ERROR, DATA_RESULT, DATA_ROW, DATA_STATUS};
use crate::components::ui_kit::{ButtonKind, button};
use crate::panels::file_dialog::{self, Pick};
use crate::panels::request_types::DataRunRow;
use crate::theme::{self, MONO_FONT, text};
use gpui::{Context, IntoElement, MouseButton, ParentElement, Styled, div, prelude::*, px};
use protide_core::collection_runner::data_driven::{DataDrivenProgress, run_data_driven};
use protide_core::execution::ws::WebSocketExecutor;
use std::collections::HashMap;

/// The Data tab: a CSV of variables, one request per row.
#[derive(Default)]
pub(super) struct DataRun {
    pub(super) csv_path: Option<std::path::PathBuf>,
    pub(super) results: Vec<DataRunRow>,
    pub(super) running: bool,
    /// Why the last run stopped short, such as a CSV that does not parse.
    pub(super) error: Option<String>,
}

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_data_tab(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let running = self.data.running;
        let run_kind = if running {
            ButtonKind::Disabled
        } else {
            ButtonKind::Primary
        };
        let csv_name = self
            .data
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
                button("data-run-btn", run_kind, cx)
                    .debug_selector(|| "data-run-btn".to_string())
                    .w_full()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            if !this.data.running {
                                this.run_trusted(ALL_SCRIPTS, Self::run_with_csv, cx);
                            }
                        }),
                    )
                    .child(if running {
                        "Running..."
                    } else {
                        "Run with CSV"
                    }),
            )
            .when_some(self.data.error.clone(), |el, error| {
                el.child(
                    div()
                        .text_size(px(text::META))
                        .text_color(c.error)
                        .child(self.text(DATA_ERROR, 0, error, cx)),
                )
            })
            .when(!self.data.results.is_empty(), |el| {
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
                        .children(self.data.results.iter().enumerate().map(|(i, row)| {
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
                this.data.csv_path = Some(path);
                this.data.results.clear();
                this.data.error = None;
                cx.notify();
            },
        );
    }

    fn data_row(&mut self, event: DataDrivenProgress, cx: &mut Context<Self>) {
        let DataDrivenProgress::Completed { result, .. } = event else {
            return;
        };
        self.data.results.push(DataRunRow {
            row: result.row,
            status: result.result.as_ref().ok().map(|r| r.status),
            passed: result.result.is_ok(),
            error: result.result.err(),
        });
        cx.notify();
    }

    /// Run the request once per CSV row. The request is the one a save
    /// writes, so auth, the body type and `@set` lines all apply.
    pub(super) fn run_with_csv(&mut self, cx: &mut Context<Self>) {
        let Some(csv_path) = self.data.csv_path.clone() else {
            return;
        };
        self.data.results.clear();
        self.data.error = None;
        let csv_content = match std::fs::read_to_string(&csv_path) {
            Ok(s) => s,
            Err(e) => {
                self.data.error = Some(format!("Could not read {}: {e}", csv_path.display()));
                cx.notify();
                return;
            }
        };

        let env_vars: HashMap<String, String> = self
            .explorer_panel
            .as_ref()
            .and_then(|p| {
                p.read(cx)
                    .env_state()
                    .active()
                    .map(|env| env.variables.clone())
            })
            .map(|vars| vars.into_iter().collect())
            .unwrap_or_default();
        let request = self.build_request(cx);
        let settings = self.run_settings(cx);
        self.data.running = true;
        cx.notify();

        let (tx, rx) = async_channel::unbounded::<DataDrivenProgress>();
        cx.spawn(async move |panel, cx| {
            while let Ok(event) = rx.recv().await {
                if panel
                    .update(cx, |this, cx| this.data_row(event, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
        cx.spawn(async move |panel, cx| {
            let result = run_blocking(cx, move || {
                run_data_driven(&request, &csv_content, env_vars, &settings, tx)
            })
            .await
            .unwrap_or_else(|_| Err("Data run thread panicked".to_string()));
            panel
                .update(cx, |this, cx| {
                    this.data.running = false;
                    this.data.error = result.err();
                    cx.notify();
                })
                .ok();
        })
        .detach();
    }
}
