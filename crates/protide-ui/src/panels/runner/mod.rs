use crate::components::selection::{Scroller, SelectionHost, TextSelection};
use gpui::{Context, ScrollHandle};
use protide_core::collection_runner::{RunConfig, RunProgress, RunSettings};
use protide_core::execution::{CancelToken, ExecutionResult};
use std::collections::HashMap;
use std::path::PathBuf;

pub mod render;

#[derive(Clone, Debug, PartialEq)]
pub enum RowStatus {
    Pending,
    Running,
    Passed,
    Failed(String),
}

#[derive(Clone, Debug)]
pub struct RunnerRow {
    pub name: String,
    pub status: RowStatus,
}

pub struct RunnerPanel {
    pub(super) rows: Vec<RunnerRow>,
    pub(super) running: bool,
    pub(super) total: usize,
    /// Cancels the run in the core: the request in flight and every later one.
    pub(super) stop: CancelToken,
    pub(super) scroll: ScrollHandle,
    /// Over each row's name and error
    pub(super) selection: TextSelection,
    /// Timeout and TLS checks of the last run, as the request panel had them.
    pub(crate) settings: RunSettings,
}

impl SelectionHost for RunnerPanel {
    fn text_selection(&self) -> &TextSelection {
        &self.selection
    }

    fn text_selection_mut(&mut self) -> &mut TextSelection {
        &mut self.selection
    }

    fn scroller(&self, _surface: usize) -> Scroller {
        Scroller::Div(self.scroll.clone())
    }
}

/// A row's status for a finished request: failed when it errored or any of
/// its tests failed.
fn finished_status(result: Result<ExecutionResult, String>) -> RowStatus {
    let res = match result {
        Ok(res) => res,
        Err(e) => return RowStatus::Failed(e),
    };
    let failed = res.test_results.iter().filter(|t| !t.passed).count();
    if failed == 0 {
        RowStatus::Passed
    } else {
        RowStatus::Failed(format!(
            "{failed} of {} tests failed",
            res.test_results.len()
        ))
    }
}

impl RunnerPanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            rows: Vec::new(),
            running: false,
            total: 0,
            stop: CancelToken::default(),
            scroll: ScrollHandle::new(),
            selection: TextSelection::new(None, cx),
            settings: RunSettings::default(),
        }
    }

    /// Show one progress event from the run.
    fn apply(&mut self, event: RunProgress, cx: &mut Context<Self>) {
        match event {
            RunProgress::Queued { names } => {
                self.total = names.len();
                self.rows = names
                    .into_iter()
                    .map(|name| RunnerRow {
                        name,
                        status: RowStatus::Pending,
                    })
                    .collect();
            }
            RunProgress::Starting { index, total, name } => {
                self.total = total;
                if let Some(row) = self.rows.get_mut(index) {
                    *row = RunnerRow {
                        name,
                        status: RowStatus::Running,
                    };
                }
            }
            RunProgress::Completed { index, result } => {
                if let Some(row) = self.rows.get_mut(index) {
                    row.status = finished_status(result.result);
                }
            }
            RunProgress::Done => self.running = false,
        }
        cx.notify();
    }

    pub fn start(
        &mut self,
        collection_path: PathBuf,
        env_vars: HashMap<String, String>,
        settings: RunSettings,
        cx: &mut Context<Self>,
    ) {
        self.settings = settings;
        let config = RunConfig {
            collection_path,
            env_vars,
            stop_on_failure: false,
            trust: cx.default_global::<crate::panels::ScriptTrust>().0.clone(),
            stop: CancelToken::default(),
            settings: self.settings.clone(),
        };

        let (progress_tx, progress_rx) = async_channel::unbounded::<RunProgress>();

        self.rows.clear();
        self.running = true;
        self.total = 0;
        self.stop = config.stop.clone();
        cx.notify();

        std::thread::spawn(move || {
            protide_core::collection_runner::run_collection(config, progress_tx);
        });

        cx.spawn(async move |panel, cx| {
            while let Ok(event) = progress_rx.recv().await {
                let done = matches!(event, RunProgress::Done);
                panel.update(cx, |this, cx| this.apply(event, cx)).ok();
                if done {
                    break;
                }
            }
        })
        .detach();
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        self.stop.cancel();
        self.running = false;
        cx.notify();
    }

    pub fn passed(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| r.status == RowStatus::Passed)
            .count()
    }

    pub fn failed(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| matches!(r.status, RowStatus::Failed(_)))
            .count()
    }

    /// Requests that have finished, passed or failed.
    pub fn done(&self) -> usize {
        self.passed() + self.failed()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext as _, TestAppContext};

    fn row(name: &str, status: RowStatus) -> RunnerRow {
        RunnerRow {
            name: name.to_string(),
            status,
        }
    }

    #[gpui::test]
    async fn a_new_runner_is_idle_and_empty(cx: &mut TestAppContext) {
        let panel = cx.new(RunnerPanel::new);
        panel.read_with(cx, |p, _| {
            assert!(!p.running);
            assert!(p.rows.is_empty());
            assert_eq!(p.total, 0);
            assert_eq!((p.passed(), p.failed()), (0, 0));
        });
    }

    #[gpui::test]
    async fn the_tallies_count_only_finished_rows(cx: &mut TestAppContext) {
        let panel = cx.new(RunnerPanel::new);
        panel.update(cx, |p, _| {
            p.rows = vec![
                row("a", RowStatus::Passed),
                row("b", RowStatus::Failed("assertion failed".into())),
                row("c", RowStatus::Passed),
                row("d", RowStatus::Running),
                row("e", RowStatus::Pending),
            ];
        });
        panel.read_with(cx, |p, _| {
            assert_eq!(p.passed(), 2);
            assert_eq!(p.failed(), 1);
            assert_eq!(
                p.passed() + p.failed(),
                3,
                "in-flight and queued rows must not be counted as results"
            );
        });
    }

    #[gpui::test]
    async fn a_failure_is_counted_whatever_its_message(cx: &mut TestAppContext) {
        let panel = cx.new(RunnerPanel::new);
        panel.update(cx, |p, _| {
            p.rows = vec![
                row("a", RowStatus::Failed(String::new())),
                row("b", RowStatus::Failed("日本語のエラー".into())),
            ];
        });
        panel.read_with(cx, |p, _| assert_eq!(p.failed(), 2));
    }

    /// REGRESSION: queued requests had no row until each one started.
    #[gpui::test]
    async fn queued_requests_show_as_pending_rows(cx: &mut TestAppContext) {
        let panel = cx.new(RunnerPanel::new);
        panel.update(cx, |p, cx| {
            p.apply(
                RunProgress::Queued {
                    names: vec!["a".into(), "b".into()],
                },
                cx,
            );
            p.apply(
                RunProgress::Starting {
                    index: 0,
                    total: 2,
                    name: "a".into(),
                },
                cx,
            );
        });
        panel.read_with(cx, |p, _| {
            let statuses: Vec<_> = p
                .rows
                .iter()
                .map(|r| (r.name.as_str(), &r.status))
                .collect();
            assert_eq!(
                statuses,
                [("a", &RowStatus::Running), ("b", &RowStatus::Pending)]
            );
        });
    }

    #[gpui::test]
    async fn stopping_marks_the_run_finished_and_cancels_it(cx: &mut TestAppContext) {
        let panel = cx.new(RunnerPanel::new);
        panel.update(cx, |p, cx| {
            p.running = true;
            p.stop(cx);
            assert!(!p.running);
            assert!(p.stop.is_cancelled());
        });
    }

    /// REGRESSION: progress read "index + 1 done" while that request was
    /// still running.
    #[gpui::test]
    async fn progress_counts_only_finished_rows(cx: &mut TestAppContext) {
        let panel = cx.new(RunnerPanel::new);
        panel.update(cx, |p, _| {
            p.rows = vec![
                row("a", RowStatus::Passed),
                row("b", RowStatus::Running),
                row("c", RowStatus::Pending),
            ];
        });
        panel.read_with(cx, |p, _| assert_eq!(p.done(), 1));
    }

    /// REGRESSION: a request whose tests failed showed as passed.
    #[gpui::test]
    async fn a_failed_test_fails_its_row(cx: &mut TestAppContext) {
        use protide_core::collection_runner::RequestRunResult;
        use protide_core::execution::ExecutionResult;
        use protide_core::scripting::results::TestResult;

        let result = ExecutionResult {
            status: 200,
            status_text: "OK".into(),
            headers: Vec::new(),
            body: String::new(),
            time: std::time::Duration::ZERO,
            size: 0,
            test_results: vec![TestResult::fail("toBe", "1", "2")],
            console_output: Vec::new(),
            env_changes: Vec::new(),
            env_removals: Vec::new(),
            extracted_vars: Vec::new(),
            extraction_errors: Vec::new(),
        };
        let panel = cx.new(RunnerPanel::new);
        panel.update(cx, |p, cx| {
            p.rows = vec![row("a", RowStatus::Running)];
            let result = RequestRunResult {
                name: "a".into(),
                path: PathBuf::from("a.http"),
                result: Ok(result),
            };
            p.apply(RunProgress::Completed { index: 0, result }, cx);
        });
        panel.read_with(cx, |p, _| {
            assert!(
                matches!(p.rows[0].status, RowStatus::Failed(_)),
                "{:?}",
                p.rows[0].status
            );
        });
    }

    #[gpui::test]
    async fn a_failure_message_selects_and_copies(cx: &mut TestAppContext) {
        crate::test_support::init_theme(cx);
        cx.update(gpui_component::init);
        crate::test_support::bind_text_keys(cx);
        let (panel, cx) = cx.add_window_view(|_, cx| RunnerPanel::new(cx));
        panel.update(cx, |p, cx| {
            p.rows = vec![row("a", RowStatus::Failed("expected 200".into()))];
            cx.notify();
        });
        cx.run_until_parked();

        let surface = crate::components::selection::surface_of(render::ERROR, 0);
        let (keyed, menu) = crate::test_support::copy_selectable(cx, surface);
        assert_eq!(keyed.as_deref(), Some("expected 200"));
        assert_eq!(menu.as_deref(), Some("expected 200"));
    }

    // NOT COVERED: `start()` spawns an OS thread that sends progress over an
    // async channel, waking the gpui task from a foreign thread. gpui's test
    // scheduler treats that as non-determinism and aborts the whole test
    // binary, so the reset-on-start and fresh-stop-flag behaviour cannot be
    // driven from a #[gpui::test] as `start` is currently written - it would
    // need the progress channel injected rather than created inside.
}
