use super::console_log::{CONNECT_METHOD, error_entry};
use super::live_pump::{Pump, send_command};
use super::*;
use gpui::Context;
use protide_core::execution::sio::SioDirection;

impl RequestPanel {
    /// A namespace was acked. The first ack of a connection is the main
    /// CONNECT, after which the saved extra namespaces and rooms are
    /// restored; a namespace added later restores nothing, even when every
    /// other namespace has closed.
    pub(super) fn sio_connected(&mut self, namespace: String) {
        let main = self.sio_state == SioConnectionState::Connecting;
        self.sio_state = SioConnectionState::Connected;
        self.sio.namespace_connected(namespace);
        if main {
            self.restore_sio_extras();
        }
    }

    fn sio_closed(&mut self, state: SioConnectionState) {
        self.sio_state = state;
        self.sio_send_tx = None;
    }

    pub(super) fn apply_sio_events(&mut self, batch: Vec<SioUiEvent>, cx: &mut Context<Self>) {
        let mut events = Vec::new();
        let mut failure = None;
        for event in batch {
            match event {
                SioUiEvent::Connected { namespace } => self.sio_connected(namespace),
                SioUiEvent::NamespaceDisconnected { namespace } => {
                    self.sio.namespace_disconnected(&namespace)
                }
                SioUiEvent::Event(event) => events.push(event),
                SioUiEvent::Disconnected => self.sio_closed(SioConnectionState::Disconnected),
                SioUiEvent::Error(e) => {
                    tracing::error!("SIO error: {}", e);
                    self.sio_closed(SioConnectionState::Error);
                    let entry = error_entry(
                        RequestMode::SocketIo.label(),
                        CONNECT_METHOD,
                        &self.url,
                        e.clone(),
                    );
                    self.log_console(entry, cx);
                    failure = Some(SioEvent {
                        direction: SioDirection::Received,
                        namespace: self.sio_namespace.clone(),
                        event_name: "error".into(),
                        payload: serde_json::Value::String(e).to_string(),
                        ack_id: None,
                        is_ack: false,
                        timestamp: chrono::Local::now(),
                    });
                }
            }
        }
        // `cut_at_close` leaves an error last in its batch.
        self.sio_log.update(cx, |log, cx| {
            log.push(events, cx);
            if let Some(failure) = failure {
                log.push_error(failure, cx);
            }
        });
        cx.notify();
    }

    pub(super) fn connect_socketio(&mut self, cx: &mut Context<Self>) {
        if !matches!(
            self.sio_state,
            SioConnectionState::Disconnected | SioConnectionState::Error
        ) {
            return;
        }

        self.sio_generation = self.sio_generation.wrapping_add(1);

        self.sio_state = SioConnectionState::Connecting;
        self.sio_log.update(cx, |log, cx| log.clear(cx));
        self.sio.remember_live(&self.sio_active_rooms);
        self.sio.reset_namespaces();
        cx.notify();

        let substitute = self.substituter(cx);

        let headers = self.enabled_headers(&substitute);

        let auth = (!self.sio.auth.trim().is_empty()).then(|| substitute(&self.sio.auth));

        let sio_url = substitute(&self.url);
        // As written: the sent URL carries resolved secrets.
        tracing::info!("SIO connecting: {}", self.url);
        let handle = TungsteniteSocketIoExecutor::connect(SioConnectionParams {
            url: sio_url,
            namespace: self.sio_namespace.clone(),
            headers,
            auth,
        });
        self.sio_send_tx = Some(handle.cmd_tx);

        let pump = Pump {
            is_close: |event| matches!(event, SioUiEvent::Disconnected | SioUiEvent::Error(_)),
            generation: |this: &Self| this.sio_generation,
            apply: Box::new(Self::apply_sio_events),
            on_end: |this, cx| {
                if !matches!(
                    this.sio_state,
                    SioConnectionState::Disconnected | SioConnectionState::Error
                ) {
                    this.sio_closed(SioConnectionState::Disconnected);
                    cx.notify();
                }
            },
        };
        self.pump_events(handle.event_rx, pump, cx);
    }

    pub(super) fn disconnect_socketio(&mut self, cx: &mut Context<Self>) {
        if let Some(tx) = self.sio_send_tx.take() {
            send_command(&tx, SioCommand::Disconnect);
        }
        self.sio_state = SioConnectionState::Disconnected;
        self.sio.remember_live(&self.sio_active_rooms);
        self.sio_active_rooms.clear();
        self.sio.reset_namespaces();
        cx.notify();
    }

    /// The namespace the connection opened with, which rooms belong to.
    fn sio_main_namespace(&self) -> String {
        self.sio
            .namespaces
            .first()
            .cloned()
            .unwrap_or_else(|| self.sio_namespace.clone())
    }

    pub(super) fn sio_join(&mut self, room: String) {
        let Some(tx) = &self.sio_send_tx else {
            return;
        };
        let ns = self.sio_main_namespace();
        send_command(tx, SioCommand::room(&ns, &self.sio.join_event, &room));
        if !self.sio_active_rooms.contains(&room) {
            self.sio_active_rooms.push(room);
        }
    }

    pub(super) fn join_socketio_room(&mut self, cx: &mut Context<Self>) {
        if self.sio_state != SioConnectionState::Connected {
            return;
        }
        let room = self.sio_room_name.trim().to_string();
        if room.is_empty() {
            return;
        }
        self.sio_join(room);
        cx.notify();
    }

    pub(super) fn leave_socketio_room(&mut self, room: String, cx: &mut Context<Self>) {
        if self.sio_state != SioConnectionState::Connected {
            return;
        }
        if let Some(tx) = &self.sio_send_tx {
            let ns = self.sio_main_namespace();
            send_command(tx, SioCommand::room(&ns, &self.sio.leave_event, &room));
            self.sio_active_rooms.retain(|r| r != &room);
            cx.notify();
        }
    }

    pub(super) fn connect_socketio_namespace(&mut self, cx: &mut Context<Self>) {
        let ns = self.sio.namespace_input.trim().to_string();
        if self.sio_state != SioConnectionState::Connected || ns.is_empty() {
            return;
        }
        if let Some(tx) = &self.sio_send_tx {
            send_command(tx, SioCommand::ConnectNamespace(ns));
            self.sio.namespace_input.clear();
            cx.notify();
        }
    }

    pub(super) fn disconnect_socketio_namespace(&mut self, ns: String, cx: &mut Context<Self>) {
        if let Some(tx) = &self.sio_send_tx {
            send_command(tx, SioCommand::DisconnectNamespace(ns));
            cx.notify();
        }
    }

    pub(super) fn emit_socketio_event(&mut self, cx: &mut Context<Self>) {
        if self.sio_state != SioConnectionState::Connected {
            return;
        }
        let payload = self.sio_payload_editor.read(cx).value().to_string();
        let ack_id = if self.sio_want_ack {
            let id = self.sio_next_ack_id;
            self.sio_next_ack_id = self.sio_next_ack_id.wrapping_add(1);
            Some(id)
        } else {
            None
        };
        if let Some(tx) = &self.sio_send_tx {
            let namespace = if self.sio.emit_namespace.is_empty() {
                self.sio_main_namespace()
            } else {
                self.sio.emit_namespace.clone()
            };
            let emit = SioCommand::Emit {
                namespace,
                event_name: self.sio_event_name.clone(),
                payload,
                ack_id,
            };
            send_command(tx, emit);
            cx.notify();
        }
    }
}
