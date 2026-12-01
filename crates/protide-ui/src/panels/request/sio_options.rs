//! Socket.IO settings and live namespace state, kept as plain owned values
//! so a request file can save and restore them.

pub(super) const DEFAULT_NAMESPACE: &str = "/";
pub(super) const DEFAULT_EVENT: &str = "message";
const DEFAULT_JOIN_EVENT: &str = "join";
const DEFAULT_LEAVE_EVENT: &str = "leave";

fn or_default(name: Option<&str>, default: &str) -> String {
    match name.map(str::trim) {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => default.to_string(),
    }
}

fn unless_default(name: &str, default: &str) -> Option<String> {
    (name.trim() != default).then(|| name.to_string())
}

pub(super) struct SioOptions {
    /// JSON object sent with every CONNECT; blank sends none.
    pub(super) auth: String,
    pub(super) join_event: String,
    pub(super) leave_event: String,
    /// Text of the add namespace field.
    pub(super) namespace_input: String,
    /// Namespaces the server acked, the connection's own first.
    pub(super) namespaces: Vec<String>,
    /// Where Emit sends; one of `namespaces` while connected.
    pub(super) emit_namespace: String,
    /// Event log filter on event name or namespace. Display only.
    pub(super) filter: String,
    /// Extra namespaces opened after the next main CONNECT. Filled by a load
    /// and from the live connection before it is reset.
    pub(super) pending_namespaces: Vec<String>,
    /// Rooms joined after the next main CONNECT, kept like `pending_namespaces`.
    pub(super) pending_rooms: Vec<String>,
}

impl Default for SioOptions {
    fn default() -> Self {
        Self {
            auth: String::new(),
            join_event: DEFAULT_JOIN_EVENT.to_string(),
            leave_event: DEFAULT_LEAVE_EVENT.to_string(),
            namespace_input: String::new(),
            namespaces: Vec::new(),
            emit_namespace: String::new(),
            filter: String::new(),
            pending_namespaces: Vec::new(),
            pending_rooms: Vec::new(),
        }
    }
}

impl SioOptions {
    /// Record a namespace the server acked. The first one becomes the emit target.
    pub(super) fn namespace_connected(&mut self, namespace: String) {
        if self.emit_namespace.is_empty() {
            self.emit_namespace = namespace.clone();
        }
        if !self.namespaces.contains(&namespace) {
            self.namespaces.push(namespace);
        }
    }

    /// Forget a namespace; emits that targeted it fall back to the first one.
    pub(super) fn namespace_disconnected(&mut self, namespace: &str) {
        self.namespaces.retain(|n| n != namespace);
        if self.emit_namespace == namespace {
            self.emit_namespace = self.namespaces.first().cloned().unwrap_or_default();
        }
    }

    pub(super) fn reset_namespaces(&mut self) {
        self.namespaces.clear();
        self.emit_namespace.clear();
    }

    /// Extra namespaces a save keeps: the live ones while connected, else
    /// the pending ones.
    pub(super) fn saved_namespaces(&self) -> Vec<String> {
        match self.namespaces.split_first() {
            Some((_, extras)) => extras.to_vec(),
            None => self.pending_namespaces.clone(),
        }
    }

    /// Rooms a save keeps, chosen like `saved_namespaces`.
    pub(super) fn saved_rooms(&self, live_rooms: &[String]) -> Vec<String> {
        if self.namespaces.is_empty() {
            self.pending_rooms.clone()
        } else {
            live_rooms.to_vec()
        }
    }

    /// Keep the live extras and rooms for the next connection. Call before
    /// the live state is reset.
    pub(super) fn remember_live(&mut self, live_rooms: &[String]) {
        if self.namespaces.is_empty() {
            return;
        }
        self.pending_namespaces = self.saved_namespaces();
        self.pending_rooms = live_rooms.to_vec();
    }

    /// Room event names; a blank or missing one falls back to its default.
    pub(super) fn set_room_events(&mut self, join: Option<&str>, leave: Option<&str>) {
        self.join_event = or_default(join, DEFAULT_JOIN_EVENT);
        self.leave_event = or_default(leave, DEFAULT_LEAVE_EVENT);
    }

    /// Room event names that differ from the defaults, as a file stores them.
    pub(super) fn custom_room_events(&self) -> (Option<String>, Option<String>) {
        (
            unless_default(&self.join_event, DEFAULT_JOIN_EVENT),
            unless_default(&self.leave_event, DEFAULT_LEAVE_EVENT),
        )
    }

    /// Back to a fresh request's settings. The live connection is untouched.
    pub(super) fn reset_settings(&mut self) {
        self.auth.clear();
        self.set_room_events(None, None);
        self.pending_namespaces.clear();
        self.pending_rooms.clear();
    }
}
