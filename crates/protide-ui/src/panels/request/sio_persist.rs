//! Socket.IO settings to and from a request file: annotations, with the body
//! as the emit payload. Older files described the emit in a JSON body.

use super::init::EMPTY_JSON;
use super::sio_options::{DEFAULT_EVENT, DEFAULT_NAMESPACE};
use super::*;
use http_parser::SioMeta;

/// An emit an older file described in its body:
/// `{"event": "chat", "payload": {..}, "ack": true}`.
#[derive(Debug, PartialEq)]
pub(super) struct LegacyEmit {
    pub(super) event: String,
    pub(super) payload: String,
    pub(super) ack: bool,
}

/// The emit in a legacy body, if the body is a JSON object naming an event.
pub(super) fn legacy_emit(body: &str) -> Option<LegacyEmit> {
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    let event = json.get("event")?.as_str()?.to_string();
    let payload = json
        .get("payload")
        .and_then(|p| serde_json::to_string_pretty(p).ok())
        .unwrap_or_default();
    let ack = json
        .get("ack")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    Some(LegacyEmit {
        event,
        payload,
        ack,
    })
}

/// Auth JSON compacted to one line; text that is not JSON yet, such as one
/// with a bare `{{number}}` variable, is kept as typed.
fn one_line_json(text: &str) -> String {
    serde_json::from_str::<serde_json::Value>(text)
        .map(|v| v.to_string())
        .unwrap_or_else(|_| text.trim().to_string())
}

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn reset_sio_settings(&mut self) {
        self.sio_namespace = DEFAULT_NAMESPACE.to_string();
        self.sio_event_name = DEFAULT_EVENT.to_string();
        self.sio_want_ack = false;
        self.queue_editor(PendingEditor::SioPayload, EMPTY_JSON.to_string());
        self.sio.reset_settings();
    }

    /// Restore every Socket.IO setting of `req`. Extra namespaces and rooms
    /// wait for the next main CONNECT.
    pub(super) fn load_sio(&mut self, req: &http_parser::Request) {
        let meta = &req.meta.sio;
        let mut namespaces = meta.namespaces.iter().cloned();
        if let Some(main) = namespaces.next() {
            self.sio_namespace = main;
        }
        self.sio.pending_namespaces = namespaces.collect();
        self.sio.pending_rooms = meta.rooms.clone();
        self.sio
            .set_room_events(meta.join_event.as_deref(), meta.leave_event.as_deref());
        self.sio.auth = meta.auth.clone().unwrap_or_default();
        self.sio_want_ack = meta.ack;

        let legacy = match (&meta.event, &req.body) {
            (None, Some(body)) => legacy_emit(body),
            _ => None,
        };
        let (event, payload) = match legacy {
            Some(legacy) => {
                self.sio_want_ack |= legacy.ack;
                (legacy.event, legacy.payload)
            }
            None => (
                meta.event.clone().unwrap_or_else(|| DEFAULT_EVENT.into()),
                req.body.clone().unwrap_or_else(|| EMPTY_JSON.into()),
            ),
        };
        self.sio_event_name = event;
        self.queue_editor(PendingEditor::SioPayload, payload);
    }

    /// The Socket.IO settings a save writes; defaults are left out.
    pub(super) fn sio_meta(&self) -> SioMeta {
        let extras = self.sio.saved_namespaces();
        let main = self.sio_namespace.trim();
        let namespaces = if main == DEFAULT_NAMESPACE && extras.is_empty() {
            Vec::new()
        } else {
            std::iter::once(main.to_string()).chain(extras).collect()
        };
        let (join_event, leave_event) = self.sio.custom_room_events();
        let auth = self.sio.auth.trim();
        SioMeta {
            namespaces,
            event: (self.sio_event_name.trim() != DEFAULT_EVENT)
                .then(|| self.sio_event_name.clone()),
            ack: self.sio_want_ack,
            rooms: self.sio.saved_rooms(&self.sio_active_rooms),
            join_event,
            leave_event,
            auth: (!auth.is_empty()).then(|| one_line_json(auth)),
        }
    }

    /// Right after the main CONNECT: open the pending extra namespaces and
    /// join the pending rooms.
    pub(super) fn restore_sio_extras(&mut self) {
        let Some(tx) = &self.sio_send_tx else {
            return;
        };
        for namespace in &self.sio.pending_namespaces {
            let _ = tx.send(SioCommand::ConnectNamespace(namespace.clone()));
        }
        for room in self.sio.pending_rooms.clone() {
            self.sio_join(room);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LegacyEmit, legacy_emit, one_line_json};

    #[test]
    fn a_legacy_body_yields_its_event_payload_and_ack() {
        let emit = legacy_emit(r#"{"event": "ping", "payload": {"seq": 1}, "ack": true}"#);
        assert_eq!(
            emit,
            Some(LegacyEmit {
                event: "ping".into(),
                payload: "{\n  \"seq\": 1\n}".into(),
                ack: true,
            })
        );
    }

    #[test]
    fn a_legacy_body_without_a_payload_emits_nothing() {
        let emit = legacy_emit(r#"{"event": "probe"}"#).unwrap();
        assert_eq!((emit.payload.as_str(), emit.ack), ("", false));
    }

    #[test]
    fn a_plain_payload_is_not_a_legacy_body() {
        for body in [
            r#"{"text": "hi"}"#,
            r#"["event"]"#,
            r#"{"event": 1}"#,
            "{{x}}",
        ] {
            assert_eq!(legacy_emit(body), None, "{body}");
        }
    }

    #[test]
    fn auth_is_compacted_when_it_is_json_and_kept_otherwise() {
        assert_eq!(
            one_line_json("{\n  \"token\": \"{{t}}\"\n}"),
            r#"{"token":"{{t}}"}"#
        );
        assert_eq!(one_line_json(" {\"n\": {{n}}} "), "{\"n\": {{n}}}");
    }
}
