use super::*;
use gpui::Context;

/// How close to the bottom (in px) the scroll position must be for new
/// events to auto-scroll the view. Mirrors `WS_AUTOSCROLL_THRESHOLD`.
const SIO_AUTOSCROLL_THRESHOLD: f32 = 48.0;

impl<E: WebSocketExecutor> RequestPanel<E> {
    /// True if the Socket.IO event list is scrolled at (or near) the bottom.
    pub(super) fn sio_near_bottom(&self) -> bool {
        let max = self.sio_scroll.max_offset().y;
        if max <= gpui::px(0.0) {
            return true;
        }
        let dist_from_bottom = max + self.sio_scroll.offset().y;
        dist_from_bottom <= gpui::px(SIO_AUTOSCROLL_THRESHOLD)
    }

    /// A namespace was acked. The first is the main CONNECT, after which the
    /// saved extra namespaces and rooms are restored.
    pub(super) fn sio_connected(&mut self, namespace: String) {
        let main = self.sio.namespaces.is_empty();
        self.sio_state = SioConnectionState::Connected;
        self.sio.namespace_connected(namespace);
        if main {
            self.restore_sio_extras();
        }
    }

    pub(super) fn connect_socketio(&mut self, cx: &mut Context<Self>) {
        if self.sio_state != SioConnectionState::Disconnected {
            return;
        }

        self.sio_generation = self.sio_generation.wrapping_add(1);
        let my_generation = self.sio_generation;

        self.sio_state = SioConnectionState::Connecting;
        self.sio_messages.clear();
        self.sio.remember_live(&self.sio_active_rooms);
        self.sio.reset_namespaces();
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

        let headers: Vec<(String, String)> = self
            .headers
            .iter()
            .filter(|h| h.enabled && !h.key.is_empty())
            .map(|h| (substitute(&h.key), substitute(&h.value)))
            .collect();

        let auth = (!self.sio.auth.trim().is_empty()).then(|| substitute(&self.sio.auth));

        let sio_url = substitute(&self.url);
        log::info!("SIO connecting: {}", sio_url);
        let handle = TungsteniteSocketIoExecutor::connect(SioConnectionParams {
            url: sio_url,
            namespace: self.sio_namespace.clone(),
            headers,
            auth,
        });
        self.sio_send_tx = Some(handle.cmd_tx);

        let event_rx = handle.event_rx;
        let (fwd_tx, fwd_rx) = async_channel::unbounded::<SioUiEvent>();
        std::thread::spawn(move || {
            while let Ok(ev) = event_rx.recv() {
                if fwd_tx.try_send(ev).is_err() {
                    break;
                }
            }
        });
        cx.spawn(
            async move |this: gpui::WeakEntity<Self>, cx: &mut gpui::AsyncApp| {
                while let Ok(event) = fwd_rx.recv().await {
                    match event {
                        SioUiEvent::Connected { namespace } => {
                            cx.update(|cx| {
                                let _ = this.update(cx, |this, cx| {
                                    if this.sio_generation != my_generation {
                                        return;
                                    }
                                    this.sio_connected(namespace);
                                    cx.notify();
                                });
                            });
                        }
                        SioUiEvent::NamespaceDisconnected { namespace } => {
                            cx.update(|cx| {
                                let _ = this.update(cx, |this, cx| {
                                    if this.sio_generation != my_generation {
                                        return;
                                    }
                                    this.sio.namespace_disconnected(&namespace);
                                    cx.notify();
                                });
                            });
                        }
                        SioUiEvent::Event(event) => {
                            cx.update(|cx| {
                                let _ = this.update(cx, |this, cx| {
                                    if this.sio_generation != my_generation {
                                        return;
                                    }
                                    let was_near_bottom = this.sio_near_bottom();
                                    this.sio_messages.push(event);
                                    if was_near_bottom {
                                        this.sio_scroll.scroll_to_bottom();
                                    }
                                    cx.notify();
                                });
                            });
                        }
                        SioUiEvent::Disconnected => {
                            cx.update(|cx| {
                                let _ = this.update(cx, |this, cx| {
                                    if this.sio_generation != my_generation {
                                        return;
                                    }
                                    this.sio_state = SioConnectionState::Disconnected;
                                    this.sio_send_tx = None;
                                    cx.notify();
                                });
                            });
                            break;
                        }
                        SioUiEvent::Error(e) => {
                            log::error!("SIO error: {}", e);
                            cx.update(|cx| {
                                let _ = this.update(cx, |this, cx| {
                                    if this.sio_generation != my_generation {
                                        return;
                                    }
                                    this.sio_state = SioConnectionState::Disconnected;
                                    this.sio_send_tx = None;
                                    let was_near_bottom = this.sio_near_bottom();
                                    this.sio_messages.push(protide_core::execution::sio::SioEvent {
                                    direction: protide_core::execution::sio::SioDirection::Received,
                                    namespace: this.sio_namespace.clone(),
                                    event_name: "error".into(),
                                    payload: serde_json::Value::String(e).to_string(),
                                    ack_id: None,
                                    is_ack: false,
                                    timestamp: chrono::Local::now(),
                                });
                                    if was_near_bottom {
                                        this.sio_scroll.scroll_to_bottom();
                                    }
                                    cx.notify();
                                });
                            });
                            break;
                        }
                    }
                }
                cx.update(|cx| {
                    let _ = this.update(cx, |this, cx| {
                        if this.sio_generation != my_generation {
                            return;
                        }
                        if this.sio_state != SioConnectionState::Disconnected {
                            this.sio_state = SioConnectionState::Disconnected;
                            this.sio_send_tx = None;
                            cx.notify();
                        }
                    });
                });
            },
        )
        .detach();
    }

    pub(super) fn disconnect_socketio(&mut self, cx: &mut Context<Self>) {
        if let Some(tx) = self.sio_send_tx.take() {
            let _ = tx.send(SioCommand::Disconnect);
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
        let _ = tx.send(SioCommand::room(&ns, &self.sio.join_event, &room));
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
            let _ = tx.send(SioCommand::room(&ns, &self.sio.leave_event, &room));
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
            let _ = tx.send(SioCommand::ConnectNamespace(ns));
            self.sio.namespace_input.clear();
            cx.notify();
        }
    }

    pub(super) fn disconnect_socketio_namespace(&mut self, ns: String, cx: &mut Context<Self>) {
        if let Some(tx) = &self.sio_send_tx {
            let _ = tx.send(SioCommand::DisconnectNamespace(ns));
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
            let _ = tx.send(SioCommand::Emit {
                namespace,
                event_name: self.sio_event_name.clone(),
                payload,
                ack_id,
            });
            cx.notify();
        }
    }
}
