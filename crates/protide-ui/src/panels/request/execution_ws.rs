use super::console_log::error_entry;
use super::*;
use crate::components::message_log::{cut_at_close, spawn_batches, yield_now};
use gpui::Context;

/// The protocol and verb a failed WebSocket connect is logged under.
const WS_PROTOCOL: &str = "WebSocket";
const CONNECT_METHOD: &str = "CONNECT";
/// The verb a failed on message script is logged under.
const SCRIPT_METHOD: &str = "ON MESSAGE";

impl<E: WebSocketExecutor> RequestPanel<E> {
    /// The script a WebSocket runs on every message. WebSocket mode has no
    /// Scripts tab, so only the script a WebSocket request file carried
    /// runs; a pre script left from another mode stays out.
    pub(super) fn ws_on_message_script(&self, cx: &gpui::App) -> String {
        let from_ws_file = self
            .loaded_request
            .as_ref()
            .is_some_and(|req| req.protocol() == http_parser::Protocol::WebSocket);
        if !from_ws_file {
            return String::new();
        }
        self.pre_script_editor.read(cx).value().to_string()
    }

    pub(super) fn apply_ws_events(&mut self, batch: Vec<WsEvent>, cx: &mut Context<Self>) {
        let mut msgs = Vec::new();
        let mut failure = None;
        for event in batch {
            match event {
                WsEvent::Connected => self.ws_state = WsConnectionState::Connected,
                WsEvent::Message {
                    msg,
                    env_changes,
                    env_removals,
                } => {
                    self.apply_script_env(&env_changes, &env_removals, cx);
                    msgs.push(msg);
                }
                WsEvent::ScriptError(e) => {
                    let entry = error_entry(WS_PROTOCOL, SCRIPT_METHOD, &self.url, e);
                    self.log_console(entry, cx);
                }
                WsEvent::Disconnected => {
                    self.ws_state = WsConnectionState::Disconnected;
                    self.ws_send_tx = None;
                }
                WsEvent::Error(e) => {
                    self.ws_state = WsConnectionState::Error;
                    self.ws_send_tx = None;
                    let entry = error_entry(WS_PROTOCOL, CONNECT_METHOD, &self.url, e.clone());
                    self.log_console(entry, cx);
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
        let headers = self.enabled_headers(&substitute);
        let on_message_script = self.ws_on_message_script(cx);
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
        // As written: the sent URL carries resolved secrets.
        let ws_log_url = self.url.clone();
        log::info!("WS connecting: {}", ws_log_url);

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
                                WsEvent::Message { .. } | WsEvent::ScriptError(_) => {}
                                WsEvent::Error(e) => {
                                    log::error!("WS error {}: {}", ws_log_url, e);
                                }
                            }
                        }
                        let _ = this.update(cx, |this, cx| {
                            if this.ws_generation != my_generation {
                                return;
                            }
                            this.apply_ws_events(batch, cx);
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
