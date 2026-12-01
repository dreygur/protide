//! Socket.IO settings carried as annotations on a socketio request. The
//! request body is the emit payload.

use serde::{Deserialize, Serialize};

use crate::writer::single_line;

const NAMESPACE: &str = "namespace";
const EVENT: &str = "event";
const ACK: &str = "ack";
const ROOM: &str = "room";
const JOIN_EVENT: &str = "join-event";
const LEAVE_EVENT: &str = "leave-event";
const AUTH: &str = "auth";

/// Socket.IO settings of a socketio request. Empty fields write nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SioMeta {
    /// `@namespace`, repeatable: the connection's own namespace first, then
    /// the extra ones opened after it.
    pub namespaces: Vec<String>,
    /// `@event`: the event Emit sends.
    pub event: Option<String>,
    /// `@ack`: Emit asks the server for an acknowledgement.
    pub ack: bool,
    /// `@room`, repeatable: rooms joined once connected.
    pub rooms: Vec<String>,
    /// `@join-event`: the event that joins a room.
    pub join_event: Option<String>,
    /// `@leave-event`: the event that leaves a room.
    pub leave_event: Option<String>,
    /// `@auth`: the CONNECT auth JSON, on one line.
    pub auth: Option<String>,
}

fn push_line(out: &mut String, key: &str, value: &str) {
    let value = single_line(value);
    if !value.trim().is_empty() {
        out.push_str(&format!("# @{key} {value}\n"));
    }
}

impl SioMeta {
    /// Take one annotation. Keys that are not Socket.IO settings are ignored.
    pub(crate) fn apply(&mut self, key: &str, value: Option<String>) {
        if key == ACK {
            self.ack = true;
            return;
        }
        let Some(value) = value else {
            return;
        };
        match key {
            NAMESPACE => self.namespaces.push(value),
            EVENT => self.event = Some(value),
            ROOM => self.rooms.push(value),
            JOIN_EVENT => self.join_event = Some(value),
            LEAVE_EVENT => self.leave_event = Some(value),
            AUTH => self.auth = Some(value),
            _ => {}
        }
    }

    pub(crate) fn write(&self, out: &mut String) {
        for namespace in &self.namespaces {
            push_line(out, NAMESPACE, namespace);
        }
        if let Some(event) = &self.event {
            push_line(out, EVENT, event);
        }
        if self.ack {
            out.push_str(&format!("# @{ACK}\n"));
        }
        for room in &self.rooms {
            push_line(out, ROOM, room);
        }
        let single = [
            (JOIN_EVENT, &self.join_event),
            (LEAVE_EVENT, &self.leave_event),
            (AUTH, &self.auth),
        ];
        for (key, value) in single {
            if let Some(value) = value {
                push_line(out, key, value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SioMeta;
    use crate::ast::{HttpMethod, Protocol, Request};
    use pretty_assertions::assert_eq;

    fn full() -> SioMeta {
        SioMeta {
            namespaces: vec!["/admin".into(), "/chat".into()],
            event: Some("chat".into()),
            ack: true,
            rooms: vec!["lobby".into(), "vip".into()],
            join_event: Some("subscribe".into()),
            leave_event: Some("unsubscribe".into()),
            auth: Some(r#"{"token":"{{token}}"}"#.into()),
        }
    }

    fn sio_request(meta: SioMeta) -> Request {
        let mut req = Request::new(HttpMethod::Post, "{{sio_host}}".into());
        req.meta.protocol = Some(Protocol::SocketIO);
        req.meta.sio = meta;
        req.body = Some("{\"text\": \"hi\"}".into());
        req
    }

    #[test]
    fn socketio_settings_round_trip_through_the_writer() {
        let req = sio_request(full());
        let back = crate::parse(&req.to_http()).unwrap().remove(0);
        assert_eq!(back.meta.sio, req.meta.sio);
        assert_eq!(back.body, req.body);
        assert_eq!(back.protocol(), Protocol::SocketIO);
    }
}
