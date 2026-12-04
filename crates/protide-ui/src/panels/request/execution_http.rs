use super::super::request_types::RequestEvent;
use super::super::request_utils::undefined_variables;
use super::console_log::error_entry;
use super::execution_http_body::sends_body;
use super::script_trust::ALL_SCRIPTS;
use super::*;
use gpui::Context;

impl<E: WebSocketExecutor> gpui::EventEmitter<RequestEvent> for RequestPanel<E> {}

impl<E: WebSocketExecutor> RequestPanel<E> {
    /// Write variables a request or its scripts set, then the ones its
    /// scripts removed, to the active environment.
    pub(super) fn apply_script_env<'a>(
        &self,
        changes: impl IntoIterator<Item = &'a (String, String)>,
        removals: &[String],
        cx: &mut gpui::App,
    ) {
        let Some(explorer) = &self.explorer_panel else {
            return;
        };
        explorer.update(cx, |panel, cx| {
            for (name, value) in changes {
                panel.set_env_variable(name, value, cx);
            }
            for name in removals {
                panel.remove_variable(name, cx);
            }
        });
    }

    /// Send the request once its scripts are trusted.
    pub fn send_request(&mut self, cx: &mut Context<Self>) {
        self.run_trusted(ALL_SCRIPTS, Self::send_trusted_request, cx);
    }

    fn send_trusted_request(&mut self, cx: &mut Context<Self>) {
        if self.is_loading() || self.url.is_empty() {
            return;
        }

        let body_content = self.body_editor.read(cx).value().to_string();
        let is_graphql_mode = self.request_mode == RequestMode::GraphQL;
        let graphql_query = if is_graphql_mode {
            self.graphql_query_editor.read(cx).value().to_string()
        } else {
            String::new()
        };
        let graphql_variables = if is_graphql_mode {
            self.graphql_variables_editor.read(cx).value().to_string()
        } else {
            String::new()
        };
        let pre_script = self.pre_script_editor.read(cx).value().to_string();
        let post_script = self.post_script_editor.read(cx).value().to_string();
        let tests_script = self.tests_editor.read(cx).value().to_string();

        self.response_panel
            .update(cx, |panel, cx| panel.set_loading(cx));

        let env_state = self
            .explorer_panel
            .as_ref()
            .map(|panel| panel.read(cx).env_state().clone());
        let undefined = std::cell::RefCell::new(std::collections::BTreeSet::new());
        let substitute = |s: &str| -> String {
            undefined
                .borrow_mut()
                .extend(undefined_variables(env_state.as_ref(), s));
            if let Some(ref env) = env_state {
                env.substitute(s)
            } else {
                s.to_string()
            }
        };

        let url = substitute(&self.url);
        let method = self.method.clone();
        let variable_extractions = self.variable_extractions.clone();

        let written_headers = self.enabled_headers(&|s: &str| s.to_string());
        let mut headers = self.wire_headers(&substitute);

        let exec_body =
            self.build_execution_body(is_graphql_mode, &method, &body_content, &substitute);
        self.add_body_content_type(&mut headers, &exec_body);

        let exec_mode = if is_graphql_mode {
            ExecutionMode::GraphQL {
                query: substitute(&graphql_query),
                variables: substitute(&graphql_variables),
                operation_name: if self.graphql_operation_name.trim().is_empty() {
                    None
                } else {
                    Some(substitute(&self.graphql_operation_name))
                },
            }
        } else {
            ExecutionMode::Http
        };

        let env_vars: std::collections::HashMap<String, String> = env_state
            .as_ref()
            .and_then(|e| e.active())
            .map(|env| {
                env.variables
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect()
            })
            .unwrap_or_default();

        let final_url = self.with_auth_query(url, &substitute);

        let history_badge = match self.request_mode {
            RequestMode::Http => method.as_str().to_string(),
            RequestMode::GraphQL => "GQL".to_string(),
            RequestMode::WebSocket => "WS".to_string(),
            RequestMode::Grpc => "GRPC".to_string(),
            RequestMode::Trpc => "TRPC".to_string(),
            RequestMode::SocketIo => "SIO".to_string(),
        };
        // History is persisted to disk, so it records the request as written
        // ({{vars}} unresolved, no auth headers or query key) to keep secrets out.
        let written_body = self
            .build_execution_body(is_graphql_mode, &method, &body_content, &|s: &str| {
                s.to_string()
            })
            .as_text();
        let history_id =
            cx.update_global::<super::super::history::RequestHistory, _>(|history, _| {
                history.add(
                    history_badge,
                    self.url.clone(),
                    written_headers,
                    written_body,
                )
            });

        let undefined = undefined.into_inner();
        if !undefined.is_empty()
            && let Some(console) = &self.console_panel
        {
            let names = undefined.into_iter().collect::<Vec<_>>().join(", ");
            let message = format!("Undefined variables sent literally: {names}");
            console.update(cx, |panel, cx| {
                panel.log(ConsoleEntry::warning(message), cx)
            });
        }
        let log_protocol = match self.request_mode {
            RequestMode::Http => "HTTP",
            RequestMode::GraphQL => "GraphQL",
            RequestMode::WebSocket => "WebSocket",
            RequestMode::Grpc => "gRPC",
            RequestMode::Trpc => "tRPC",
            RequestMode::SocketIo => "Socket.IO",
        };
        let log_method = method.as_str().to_string();
        // The URL as written: the sent one carries resolved secrets and the
        // API key query, which must not reach the log or the console.
        let log_url = self.url.clone();
        log::info!("[{}] → {} {}", log_protocol, log_method, log_url);

        let settings = self.run_settings(cx);
        let event_name = self
            .loaded_request
            .as_ref()
            .and_then(|r| r.meta.name.clone())
            .unwrap_or_else(|| self.url.clone());
        let impersonate_browser = self.impersonate_browser;
        let binary_path = self.binary_file_path.clone().filter(|_| {
            self.body_type == BodyType::Binary && sends_body(&method) && !is_graphql_mode
        });
        let mut req = ExecutionRequest {
            method: method.as_str().to_string(),
            url: final_url,
            headers,
            body: exec_body,
            mode: exec_mode,
            pre_script,
            post_script,
            tests: tests_script,
            env_vars,
            variable_extractions,
            timeout_secs: settings.timeout_secs,
            verify_ssl: settings.verify_ssl,
            impersonate_browser,
        };

        self.spawn_request(
            move |cancel| {
                if let Some(path) = binary_path {
                    let bytes = std::fs::read(&path).map_err(|e| {
                        format!("Could not read the body file {}: {e}", path.display())
                    })?;
                    req.body = ExecutionBody::Binary(bytes);
                }
                protide_core::execution::execute(req, cancel)
            },
            move |this, result, cx| match result {
                Ok(data) => {
                    log::info!(
                        "[{}] ← {} {} in {}ms",
                        log_protocol,
                        data.status,
                        data.status_text,
                        data.time.as_millis()
                    );
                    cx.update_global::<super::super::history::RequestHistory, _>(|history, _| {
                        history.update_response(history_id, data.status, data.time);
                    });
                    cx.emit(RequestEvent::HttpFinished {
                        name: event_name,
                        status: data.status,
                        time_ms: data.time.as_millis() as u64,
                        method: log_method.clone(),
                        url: log_url.clone(),
                    });
                    this.apply_script_env(
                        data.extracted_vars.iter().chain(&data.env_changes),
                        &data.env_removals,
                        cx,
                    );
                    if let Some(console) = &this.console_panel {
                        let duration_ms = data.time.as_millis() as u64;
                        let status = data.status;
                        let body_preview = data.body.clone();
                        let extraction_errors = data.extraction_errors.clone();
                        console.update(cx, |panel, cx| {
                            panel.log(
                                ConsoleEntry {
                                    timestamp: chrono::Local::now(),
                                    level: LogLevel::Info,
                                    source: ConsoleEntrySource::Request,
                                    protocol: log_protocol.to_string(),
                                    method: log_method.clone(),
                                    url: log_url.clone(),
                                    status,
                                    duration_ms,
                                    error: None,
                                    response_body: body_preview,
                                    troubleshoot_hint: None,
                                },
                                cx,
                            );
                            for err in extraction_errors {
                                panel.log(ConsoleEntry::extraction_error(err), cx);
                            }
                        });
                    }
                    this.response_panel.update(cx, |panel, cx| {
                        panel.set_response(
                            ResponseData {
                                status: data.status,
                                status_text: data.status_text,
                                headers: data.headers,
                                body: data.body,
                                time: data.time,
                                size: data.size,
                            },
                            cx,
                        );
                        if !data.test_results.is_empty() {
                            panel.set_test_results(data.test_results, cx);
                        }
                    });
                }
                Err(e) => {
                    log::error!("[{}] Request failed {}: {}", log_protocol, log_url, e);
                    this.log_console(
                        error_entry(log_protocol, &log_method, &log_url, e.clone()),
                        cx,
                    );
                    this.response_panel.update(cx, |panel, cx| {
                        panel.set_error(e, cx);
                    });
                }
            },
            cx,
        );
    }
}
