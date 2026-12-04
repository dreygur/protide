//! The protocol a request speaks, and what each one shows.

/// Request mode
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RequestMode {
    #[default]
    Http,
    GraphQL,
    WebSocket,
    Grpc,
    Trpc,
    SocketIo,
}

impl RequestMode {
    /// Every mode, in the order the mode select lists them.
    pub const ALL: [RequestMode; 6] = [
        RequestMode::Http,
        RequestMode::GraphQL,
        RequestMode::WebSocket,
        RequestMode::SocketIo,
        RequestMode::Grpc,
        RequestMode::Trpc,
    ];

    /// The protocol's display name, shown in the mode select, the status
    /// bar and the log.
    pub fn label(self) -> &'static str {
        match self {
            RequestMode::Http => "HTTP",
            RequestMode::GraphQL => "GraphQL",
            RequestMode::WebSocket => "WebSocket",
            RequestMode::Grpc => "gRPC",
            RequestMode::Trpc => "tRPC",
            RequestMode::SocketIo => "Socket.IO",
        }
    }

    /// The name a session file stores the mode under.
    pub fn session_key(self) -> &'static str {
        match self {
            RequestMode::Http => "http",
            RequestMode::GraphQL => "graphql",
            RequestMode::WebSocket => "websocket",
            RequestMode::Grpc => "grpc",
            RequestMode::Trpc => "trpc",
            RequestMode::SocketIo => "socketio",
        }
    }

    /// The mode a session file names `key`; HTTP for anything unknown.
    pub fn from_session_key(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|mode| mode.session_key() == key)
            .unwrap_or_default()
    }

    /// Tabs this mode shows, in order. The single source of truth for how many
    /// tabs exist: the tab bar renders these and `active_tab` is only valid as
    /// an index into them.
    pub fn tab_labels(self) -> &'static [&'static str] {
        match self {
            RequestMode::GraphQL => &["Query", "Variables", "Headers", "Auth", "Schema"],
            RequestMode::WebSocket => &["Messages", "Headers"],
            RequestMode::SocketIo => &["Events", "Headers", "Auth"],
            RequestMode::Grpc => &["Message", "Metadata", "Proto"],
            RequestMode::Trpc => &["Playground", "Headers", "Auth"],
            RequestMode::Http => &[
                "Params", "Headers", "Body", "Auth", "Scripts", "Data", "Settings",
            ],
        }
    }
}
