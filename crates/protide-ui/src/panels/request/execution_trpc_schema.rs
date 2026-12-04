use super::super::request_types::{PendingEditor, TrpcPlaygroundProc, TrpcProcKind};
use super::*;
use gpui::Context;
use protide_core::protocols::trpc::{
    TrpcError, TrpcSchemaProc, fetch_trpc_schema_raw, parse_trpc_schema,
};

/// A schema procedure as the playground lists it.
fn playground_proc(proc: TrpcSchemaProc) -> TrpcPlaygroundProc {
    let kind = if proc.is_mutation {
        TrpcProcKind::Mutation
    } else {
        TrpcProcKind::Query
    };
    TrpcPlaygroundProc {
        kind,
        name: proc.name,
    }
}

impl RequestPanel {
    pub(super) fn import_trpc_from_file(&mut self, cx: &mut Context<Self>) {
        file_dialog::prompt(
            cx,
            Pick::File,
            |d| {
                let d = d
                    .set_title("Import tRPC Schema")
                    .add_filter("JSON", &["json"]);
                match last_paths::last_dir("trpc_schema") {
                    Some(dir) => d.set_directory(dir),
                    None => d,
                }
            },
            |this, path, cx| {
                last_paths::save_last_dir("trpc_schema", &path);
                match std::fs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|s| parse_trpc_schema(&s).map_err(|e| e.to_string()))
                {
                    Ok(procs) => {
                        this.merge_trpc_procs(procs);
                        this.trpc_pg_schema_error = None;
                    }
                    Err(e) => {
                        this.trpc_pg_schema_error = Some(e);
                    }
                }
                cx.notify();
            },
        );
    }

    pub(super) fn import_trpc_from_url(&mut self, cx: &mut Context<Self>) {
        let url = self
            .trpc_pg_import_url_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if url.is_empty() {
            return;
        }
        let fetch = move || fetch_trpc_schema_raw(&url, &[]);
        self.load_trpc_schema(fetch, Self::apply_url_import, cx);
    }

    /// Fetch the schema from the request's own URL, with its headers and
    /// auth, and replace the procedure list with it.
    pub(super) fn fetch_trpc_schema(&mut self, cx: &mut Context<Self>) {
        let substitute = self.substituter(cx);
        let url = self.with_auth_query(substitute(&self.url), &substitute);
        let headers = self.wire_headers(&substitute);
        let fetch = move || fetch_trpc_schema_raw(&url, &headers);
        self.load_trpc_schema(fetch, Self::replace_trpc_procs, cx);
    }

    /// Run `fetch` off the UI thread, parse what it returns as a schema and
    /// hand the procedures to `apply`; an error shows under the playground.
    fn load_trpc_schema(
        &mut self,
        fetch: impl FnOnce() -> Result<String, TrpcError> + Send + 'static,
        apply: fn(&mut Self, Vec<TrpcSchemaProc>),
        cx: &mut Context<Self>,
    ) {
        self.trpc_pg_schema_loading = true;
        self.trpc_pg_schema_error = None;
        cx.notify();
        cx.spawn(
            async move |this: gpui::WeakEntity<Self>, cx: &mut gpui::AsyncApp| {
                let result = run_blocking(cx, move || {
                    fetch()
                        .and_then(|raw| parse_trpc_schema(&raw))
                        .map_err(|e| e.to_string())
                })
                .await
                .unwrap_or_else(|_| Err("tRPC schema thread panicked".to_string()));
                cx.update(|cx| {
                    let _ = this.update(cx, |panel, cx| {
                        panel.trpc_pg_schema_loading = false;
                        match result {
                            Ok(procs) => {
                                apply(panel, procs);
                                panel.trpc_pg_schema_error = None;
                            }
                            Err(e) => panel.trpc_pg_schema_error = Some(e),
                        }
                        cx.notify();
                    });
                });
            },
        )
        .detach();
    }

    /// Add `procs` to the list; one with a name already listed replaces it.
    fn merge_trpc_procs(&mut self, procs: Vec<TrpcSchemaProc>) {
        for proc in procs.into_iter().map(playground_proc) {
            let listed = self
                .trpc_pg_procedures
                .iter_mut()
                .find(|existing| existing.name == proc.name);
            match listed {
                Some(existing) => *existing = proc,
                None => self.trpc_pg_procedures.push(proc),
            }
        }
    }

    fn replace_trpc_procs(&mut self, procs: Vec<TrpcSchemaProc>) {
        self.trpc_pg_procedures = procs.into_iter().map(playground_proc).collect();
    }

    /// A URL import merges, then closes the URL field and clears it.
    fn apply_url_import(&mut self, procs: Vec<TrpcSchemaProc>) {
        self.merge_trpc_procs(procs);
        self.trpc_pg_show_import_url = false;
        self.queue_editor(PendingEditor::TrpcPgImportUrlInput, String::new());
    }
}
