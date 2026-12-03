use crate::components::selection::{Scroller, SelectionHost, TextSelection};
use gpui::{Context, ScrollHandle};
use protide_core::collection_runner::{RunConfig, RunProgress};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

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
    pub(super) current: usize,
    pub(super) total: usize,
    pub(super) stop_flag: Arc<AtomicBool>,
    pub(super) scroll: ScrollHandle,
    /// Over each row's name and error
    pub(super) selection: TextSelection,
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

impl RunnerPanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            rows: Vec::new(),
            running: false,
            current: 0,
            total: 0,
            stop_flag: Arc::new(AtomicBool::new(false)),
            scroll: ScrollHandle::new(),
            selection: TextSelection::new(None, cx),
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
                self.current = index;
                if let Some(row) = self.rows.get_mut(index) {
                    *row = RunnerRow {
                        name,
                        status: RowStatus::Running,
                    };
                }
            }
            RunProgress::Completed { index, result } => {
                if let Some(row) = self.rows.get_mut(index) {
                    row.status = match result.result {
                        Ok(_) => RowStatus::Passed,
                        Err(e) => RowStatus::Failed(e),
                    };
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
        cx: &mut Context<Self>,
    ) {
        let config = RunConfig {
            collection_path,
            env_vars,
            stop_on_failure: false,
            trust: cx.default_global::<crate::panels::ScriptTrust>().0.clone(),
        };

        let (progress_tx, progress_rx) = async_channel::unbounded::<RunProgress>();
        let stop_flag = Arc::new(AtomicBool::new(false));

        self.rows.clear();
        self.running = true;
        self.current = 0;
        self.total = 0;
        self.stop_flag = stop_flag.clone();
        cx.notify();

        std::thread::spawn(move || {
            protide_core::collection_runner::run_collection(config, progress_tx);
        });

        cx.spawn(async move |panel, cx| {
            while let Ok(event) = progress_rx.recv().await {
                if stop_flag.load(Ordering::Relaxed) {
                    break;
                }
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
        self.stop_flag.store(true, Ordering::Relaxed);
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
            assert_eq!((p.current, p.total), (0, 0));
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
    async fn stopping_marks_the_run_finished_and_raises_the_stop_flag(cx: &mut TestAppContext) {
        let panel = cx.new(RunnerPanel::new);
        panel.update(cx, |p, cx| {
            p.running = true;
            p.stop(cx);
            assert!(!p.running);
            assert!(p.stop_flag.load(Ordering::Relaxed));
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
