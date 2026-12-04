use super::console_log::{CONNECT_METHOD, error_entry};
use super::live_pump::{Pump, send_command};
use super::*;
use gpui::Context;

/// The verb a failed on message script is logged under.
const SCRIPT_METHOD: &str = "ON MESSAGE";

/// Log a connection event; `url` is as written, without resolved secrets.
fn log_ws_event(event: &WsEvent, url: &str) {
    match event {
        WsEvent::Connected => tracing::info!("WS connected: {url}"),
        WsEvent::Disconnected => tracing::info!("WS disconnected: {url}"),
        WsEvent::Error(e) => tracing::error!("WS error {url}: {e}"),
        WsEvent::Message { .. } | WsEvent::ScriptError(_) => {}
    }
}

impl RequestPanel {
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
                    let entry =
                        error_entry(RequestMode::WebSocket.label(), SCRIPT_METHOD, &self.url, e);
                    self.log_console(entry, cx);
                }
                WsEvent::Disconnected => {
                    self.ws_state = WsConnectionState::Disconnected;
                    self.ws_send_tx = None;
                }
                WsEvent::Error(e) => {
                    self.ws_state = WsConnectionState::Error;
                    self.ws_send_tx = None;
                    let entry = error_entry(
                        RequestMode::WebSocket.label(),
                        CONNECT_METHOD,
                        &self.url,
                        e.clone(),
                    );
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

        self.ws_state = WsConnectionState::Connecting;
        self.ws_log.update(cx, |log, cx| log.clear(cx));
        cx.notify();

        let substitute = self.substituter(cx);

        let url = substitute(&self.url);
        let headers = self.enabled_headers(&substitute);
        let on_message_script = self.ws_on_message_script(cx);
        let env_vars = self.env_vars(cx);
        // As written: the sent URL carries resolved secrets.
        let ws_log_url = self.url.clone();
        tracing::info!("WS connecting: {}", ws_log_url);

        let handle = TungsteniteExecutor::connect(WsConnectionParams {
            url,
            headers,
            on_message_script,
            env_vars,
        });
        self.ws_send_tx = Some(handle.cmd_tx);

        let pump = Pump {
            is_close: |event| matches!(event, WsEvent::Disconnected | WsEvent::Error(_)),
            generation: |this: &Self| this.ws_generation,
            apply: Box::new(move |this: &mut Self, batch: Vec<WsEvent>, cx| {
                for event in &batch {
                    log_ws_event(event, &ws_log_url);
                }
                this.apply_ws_events(batch, cx);
            }),
            on_end: |this, cx| {
                if !matches!(
                    this.ws_state,
                    WsConnectionState::Disconnected | WsConnectionState::Error
                ) {
                    this.ws_state = WsConnectionState::Disconnected;
                    this.ws_send_tx = None;
                    cx.notify();
                }
            },
        };
        self.pump_events(handle.event_rx, pump, cx);
    }

    pub(super) fn disconnect_websocket(&mut self, cx: &mut Context<Self>) {
        if let Some(tx) = self.ws_send_tx.take() {
            send_command(&tx, WsCommand::Disconnect);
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
            send_command(tx, WsCommand::Send(message));
            cx.notify();
        }
    }
}
