use super::super::request_types::PendingEditor;
use super::super::request_utils::status_text;
use super::*;
use gpui::Context;
use std::time::Duration;

/// Status shown when the call itself failed, so no server status exists.
const FAILED_STATUS: u16 = 500;
const JSON_HEADER: (&str, &str) = ("content-type", "application/json");

type TrpcResult = Result<(String, Duration, u16), String>;

impl<E: WebSocketExecutor> RequestPanel<E> {
    /// Show `result` in the playground's Response pane and the response
    /// panel, so Send and Run never leave one of them stale.
    pub(super) fn apply_trpc_result(&mut self, result: TrpcResult, cx: &mut Context<Self>) {
        let (status, status_label, body, elapsed) = match result {
            Ok((body, elapsed, status)) => {
                self.trpc_pg_error = None;
                (status, status_text(status).to_string(), body, elapsed)
            }
            Err(e) => {
                log::error!("tRPC error: {}", e);
                let body = serde_json::to_string_pretty(&serde_json::json!({ "error": e }))
                    .unwrap_or_else(|_| e.clone());
                self.trpc_pg_error = Some(e);
                (
                    FAILED_STATUS,
                    "tRPC Error".to_string(),
                    body,
                    Duration::ZERO,
                )
            }
        };

        self.loading = false;
        self.trpc_pg_loading = false;
        self.trpc_pg_status = Some(status);
        self.trpc_pg_elapsed = Some(elapsed);
        self.trpc_pg_response = Some(body.clone());
        self.queue_editor(PendingEditor::TrpcPgResult, body.clone());
        self.response_panel.update(cx, |panel, cx| {
            panel.set_response(
                ResponseData {
                    status,
                    status_text: status_label,
                    headers: vec![(JSON_HEADER.0.to_string(), JSON_HEADER.1.to_string())],
                    size: body.len(),
                    body,
                    time: elapsed,
                },
                cx,
            );
        });
        cx.notify();
    }

    /// Call the current procedure. Send and the playground's Run both land here.
    pub(super) fn send_trpc(&mut self, cx: &mut Context<Self>) {
        if self.trpc_procedure.trim().is_empty() || self.trpc_pg_loading {
            return;
        }

        self.loading = true;
        self.trpc_pg_loading = true;
        self.trpc_pg_response = None;
        self.trpc_pg_error = None;
        self.trpc_pg_status = None;
        self.trpc_pg_elapsed = None;
        cx.notify();
        self.response_panel
            .update(cx, |panel, cx| panel.set_loading(cx));

        let env_state = self
            .explorer_panel
            .as_ref()
            .map(|p| p.read(cx).env_state().clone());
        let substitute = move |s: &str| -> String {
            if let Some(ref env) = env_state {
                env.substitute(s)
            } else {
                s.to_string()
            }
        };
        let url = substitute(&self.url);
        let procedure = substitute(&self.trpc_procedure);
        let params = self.trpc_params_editor.read(cx).value().to_string();

        let mut headers: Vec<(String, String)> = self
            .headers
            .iter()
            .filter(|h| h.enabled && !h.key.is_empty())
            .map(|h| (substitute(&h.key), substitute(&h.value)))
            .collect();
        headers.extend(self.build_auth_headers(&substitute));

        log::info!("tRPC {} {}", url, procedure);

        cx.spawn(
            async move |this: gpui::WeakEntity<Self>, cx: &mut gpui::AsyncApp| {
                let result = run_blocking(cx, move || {
                    protide_core::protocols::trpc::execute_trpc(&url, &procedure, &params, headers)
                })
                .await
                .unwrap_or_else(|_| Err("tRPC thread panicked".to_string()));

                cx.update(|cx| {
                    let _ = this.update(cx, |panel, cx| panel.apply_trpc_result(result, cx));
                });
            },
        )
        .detach();
    }
}
