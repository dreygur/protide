//! The request in flight: one start, finish and cancel path for every
//! protocol the Send button drives.

use super::*;
use gpui::Context;
use protide_core::execution::CANCELLED;

/// Run blocking work on its own thread and await it from a `cx.spawn` task.
/// Joining the thread directly inside the task would block the UI thread
/// until the work finished, so nothing (not even a loading state) renders.
pub(super) async fn run_blocking<T: Send + 'static>(
    cx: &gpui::AsyncApp,
    work: impl FnOnce() -> T + Send + 'static,
) -> std::thread::Result<T> {
    cx.background_executor()
        .spawn(async move { std::thread::spawn(work).join() })
        .await
}

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn is_loading(&self) -> bool {
        self.in_flight.is_some()
    }

    /// Mark the panel busy with a new request and hand back its token.
    pub(super) fn begin_request(&mut self, cx: &mut Context<Self>) -> CancelToken {
        let token = CancelToken::default();
        self.in_flight = Some(token.clone());
        cx.notify();
        token
    }

    /// Run `work` off the UI thread as the panel's request. `apply` gets
    /// its result on the UI thread unless the request was cancelled first.
    pub(super) fn spawn_request<T: Send + 'static>(
        &mut self,
        work: impl FnOnce(&CancelToken) -> Result<T, String> + Send + 'static,
        apply: impl FnOnce(&mut Self, Result<T, String>, &mut Context<Self>) + 'static,
        cx: &mut Context<Self>,
    ) {
        let token = self.begin_request(cx);
        cx.spawn(
            async move |this: gpui::WeakEntity<Self>, cx: &mut gpui::AsyncApp| {
                let worker = token.clone();
                let result = run_blocking(cx, move || work(&worker))
                    .await
                    .unwrap_or_else(|_| Err("Request thread panicked".to_string()));
                cx.update(|cx| {
                    let _ = this.update(cx, |panel, cx| {
                        panel.finish_request(&token, result, apply, cx)
                    });
                });
            },
        )
        .detach();
    }

    /// Land the result of the request `token` belongs to, unless it was
    /// cancelled: then the panel already moved on and the result is dropped.
    pub(super) fn finish_request<T>(
        &mut self,
        token: &CancelToken,
        result: Result<T, String>,
        apply: impl FnOnce(&mut Self, Result<T, String>, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) {
        if token.is_cancelled() {
            return;
        }
        self.in_flight = None;
        apply(self, result, cx);
        cx.notify();
    }

    /// Stop the request in flight. Its work is dropped, which closes the
    /// connection, and the panel goes idle showing that it was cancelled.
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self.in_flight.take() else {
            return;
        };
        token.cancel();
        self.trpc_pg_loading = false;
        if matches!(self.graphql_schema, GraphqlSchemaState::Loading) {
            self.graphql_schema = GraphqlSchemaState::Idle;
        }
        log::info!("{}", CANCELLED);
        self.response_panel
            .update(cx, |panel, cx| panel.set_error(CANCELLED.to_string(), cx));
        if let Some(console) = &self.console_panel {
            console.update(cx, |panel, cx| {
                panel.log(ConsoleEntry::warning(CANCELLED), cx)
            });
        }
        cx.notify();
    }
}
