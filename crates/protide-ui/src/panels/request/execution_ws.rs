use super::graphql::dns_troubleshoot_hint;
use super::*;
use crate::components::message_log::{cut_at_close, spawn_batches, yield_now};
use gpui::Context;

impl<E: WebSocketExecutor> RequestPanel<E> {
    fn apply_ws_events(
        &mut self,
        batch: Vec<WsEvent>,
        explorer_panel: &Option<Entity<ExplorerPanel>>,
        cx: &mut Context<Self>,
    ) {
        let mut msgs = Vec::new();
        let mut failure = None;
        for event in batch {
            match event {
                WsEvent::Connected => self.ws_state = WsConnectionState::Connected,
                WsEvent::Message { msg, env_changes } => {
                    if let Some(ep) = explorer_panel {
                        for (k, v) in &env_changes {
                            ep.update(cx, |p, cx| p.set_env_variable(k, v, cx));
                        }
                    }
                    msgs.push(msg);
                }
                WsEvent::Disconnected => {
                    self.ws_state = WsConnectionState::Disconnected;
                    self.ws_send_tx = None;
                }
                WsEvent::Error(e) => {
                    self.ws_state = WsConnectionState::Error;
                    self.ws_send_tx = None;
                    failure = Some(WsMessage {
                        direction: WsDirection::Received,
                        content: format!("Connection failed: {}", e),
                        timestamp: chrono::Local::now(),
                    });
                }
            }
        }
        // `cut_at_close` leaves an error last in its batch.
        self.ws_log.update(cx, |log, cx| {
            log.push(msgs, cx);
            if let Some(failure) = failure {
                log.push_error(failure, cx);
            }
        });
        cx.notify();
    }

    /// Connect to WebSocket server
    pub(super) fn connect_websocket(&mut self, cx: &mut Context<Self>) {
        if !matches!(
            self.ws_state,
            WsConnectionState::Disconnected | WsConnectionState::Error
        ) {
            return;
        }

        self.ws_generation = self.ws_generation.wrapping_add(1);
        let my_generation = self.ws_generation;

        self.ws_state = WsConnectionState::Connecting;
        self.ws_log.update(cx, |log, cx| log.clear(cx));
        cx.notify();

        let env_state = self
            .explorer_panel
            .as_ref()
            .map(|p| p.read(cx).env_state().clone());
        let substitute = |s: &str| -> String {
            env_state
                .as_ref()
                .map_or_else(|| s.to_string(), |e| e.substitute(s))
        };

        let url = substitute(&self.url);
        let headers: Vec<(String, String)> = self
            .headers
            .iter()
            .filter(|h| h.enabled && !h.key.is_empty())
            .map(|h| (substitute(&h.key), substitute(&h.value)))
            .collect();
        let on_message_script = self.pre_script_editor.read(cx).value().to_string();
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
        let explorer_panel = self.explorer_panel.clone();
        let ws_console_panel = self.console_panel.clone();
        let ws_log_url = url.clone();
        log::info!("WS connecting: {}", ws_log_url);
        let ws_protocol = match self.request_mode {
            RequestMode::SocketIo => "Socket.IO",
            _ => "WebSocket",
        }
        .to_string();

        let handle = E::connect(WsConnectionParams {
            url,
            headers,
            on_message_script,
            env_vars,
        });
        self.ws_send_tx = Some(handle.cmd_tx);

        let fwd_rx = spawn_batches(handle.event_rx);
        cx.spawn(
            async move |this: gpui::WeakEntity<Self>, cx: &mut gpui::AsyncApp| {
                while let Ok(mut batch) = fwd_rx.recv().await {
                    let closed = cut_at_close(&mut batch, |event| {
                        matches!(event, WsEvent::Disconnected | WsEvent::Error(_))
                    });
                    cx.update(|cx| {
                        for event in &batch {
                            match event {
                                WsEvent::Connected => log::info!("WS connected: {}", ws_log_url),
                                WsEvent::Disconnected => {
                                    log::info!("WS disconnected: {}", ws_log_url)
                                }
                                WsEvent::Message { .. } => {}
                                WsEvent::Error(e) => {
                                    log::error!("WS error {}: {}", ws_log_url, e);
                                    let hint = dns_troubleshoot_hint(e);
                                    if let Some(ref console) = ws_console_panel {
                                        let entry = ConsoleEntry {
                                            timestamp: chrono::Local::now(),
                                            level: LogLevel::Error,
                                            source: ConsoleEntrySource::Request,
                                            protocol: ws_protocol.clone(),
                                            method: "CONNECT".to_string(),
                                            url: ws_log_url.clone(),
                                            status: 0,
                                            duration_ms: 0,
                                            error: Some(e.clone()),
                                            response_body: String::new(),
                                            troubleshoot_hint: hint,
                                        };
                                        console.update(cx, |panel, cx| panel.log(entry, cx));
                                    }
                                }
                            }
                        }
                        let _ = this.update(cx, |this, cx| {
                            if this.ws_generation != my_generation {
                                return;
                            }
                            this.apply_ws_events(batch, &explorer_panel, cx);
                        });
                    });
                    if closed {
                        break;
                    }
                    yield_now().await;
                }
                cx.update(|cx| {
                    let _ = this.update(cx, |this, cx| {
                        if this.ws_generation != my_generation {
                            return;
                        }
                        if !matches!(
                            this.ws_state,
                            WsConnectionState::Disconnected | WsConnectionState::Error
                        ) {
                            this.ws_state = WsConnectionState::Disconnected;
                            this.ws_send_tx = None;
                            cx.notify();
                        }
                    });
                });
            },
        )
        .detach();
    }

    pub(super) fn disconnect_websocket(&mut self, cx: &mut Context<Self>) {
        if let Some(tx) = self.ws_send_tx.take() {
            let _ = tx.send(WsCommand::Disconnect);
        }
        self.ws_state = WsConnectionState::Disconnected;
        cx.notify();
    }

    pub(super) fn send_websocket_message(&mut self, cx: &mut Context<Self>) {
        if self.ws_state != WsConnectionState::Connected {
            return;
        }
        let message = self.ws_message_editor.read(cx).value().to_string();
        if message.trim().is_empty() {
            return;
        }
        if let Some(tx) = &self.ws_send_tx {
            let _ = tx.send(WsCommand::Send(message));
            cx.notify();
        }
    }
}
