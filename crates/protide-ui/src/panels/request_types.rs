//! Plain data the request panel and its neighbours share.

use std::path::PathBuf;

pub use super::request_mode::RequestMode;

/// The header naming the body's media type.
pub const CONTENT_TYPE: &str = "Content-Type";

/// What the request panel tells its subscribers.
#[derive(Clone, Debug)]
pub enum RequestEvent {
    /// An HTTP style send got a response. `name` is the request's `@name`,
    /// else its URL; `url` is as written, so it carries no resolved secrets.
    HttpFinished {
        name: String,
        status: u16,
        time_ms: u64,
        method: String,
        url: String,
    },
}

/// One row of the Params, Headers or gRPC metadata table.
#[derive(Clone, Default)]
pub struct KeyValuePair {
    pub key: String,
    pub value: String,
    pub enabled: bool,
}

impl KeyValuePair {
    /// Whether the row goes on the wire: switched on and named.
    pub fn is_sent(&self) -> bool {
        self.enabled && !self.key.is_empty()
    }

    /// Whether the row holds no text at all.
    pub fn is_blank(&self) -> bool {
        self.key.is_empty() && self.value.is_empty()
    }

    /// Whether the row's key is `name`; header names ignore ASCII case.
    pub fn has_key(&self, name: &str) -> bool {
        self.key.eq_ignore_ascii_case(name)
    }
}

/// The editor a queued text update targets. `InputState::set_value` needs
/// `&mut Window`, so updates wait in a queue until render applies them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PendingEditor {
    Body,
    PreScript,
    PostScript,
    Tests,
    GraphqlQuery,
    GraphqlVariables,
    GrpcMessage,
    TrpcParams,
    SioPayload,
    WsMessage,
    TrpcPgResult,
    TrpcPgAddInput,
    TrpcPgEditInput,
    TrpcPgGroupEditInput,
    TrpcPgImportUrlInput,
}

/// Whether a form row sends its typed value or a picked file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum FormFieldType {
    #[default]
    Text,
    File,
}

/// One row of the form body; a file row makes the body multipart.
#[derive(Clone, Default)]
pub struct FormField {
    pub key: String,
    pub value: String, // Text value or display name for file
    pub field_type: FormFieldType,
    pub file_path: Option<PathBuf>, // Path to file when field_type is File
    pub enabled: bool,
}

impl FormField {
    /// Whether the row goes on the wire: switched on and named.
    pub fn is_sent(&self) -> bool {
        self.enabled && !self.key.is_empty()
    }
}

/// The inline field that has the caret, so keys and undo reach the right text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EditTarget {
    ParamKey(usize),
    ParamValue(usize),
    HeaderKey(usize),
    HeaderValue(usize),
    BearerToken,
    BasicUsername,
    BasicPassword,
    ApiKeyName,
    ApiKeyValue,
    FormKey(usize),
    FormValue(usize),
    GrpcMetaKey(usize),
    GrpcMetaValue(usize),
    SioNamespace,
    SioEventName,
    SioRoomName,
    SioAuth,
    SioJoinEvent,
    SioLeaveEvent,
    SioNamespaceInput,
    SioFilter,
    WsFilter,
    GqlOperation,
    GqlSchemaSearch,
}

/// The Auth tab's scheme, applied to every send of the request.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AuthType {
    #[default]
    None,
    Bearer,
    Basic,
    ApiKey,
}

/// Where an API key goes: a header, or the URL query.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ApiKeyLocation {
    #[default]
    Header,
    QueryParam,
}

/// The method picker's choice; `Custom` holds any other verb, uppercased.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum HttpMethod {
    #[default]
    Get,
    Post,
    Put,
    Patch,
    Delete,
    Custom(String),
}

impl HttpMethod {
    /// The method as it goes on the request line.
    pub fn as_str(&self) -> &str {
        match self {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Patch => "PATCH",
            HttpMethod::Delete => "DELETE",
            HttpMethod::Custom(s) => s.as_str(),
        }
    }

    /// The method spelled `s` in any case; one not in `all()` is `Custom`.
    pub fn from_str(s: &str) -> Option<Self> {
        if s.is_empty() {
            return None;
        }
        let known = Self::all()
            .iter()
            .find(|m| m.as_str().eq_ignore_ascii_case(s));
        Some(
            known
                .cloned()
                .unwrap_or_else(|| HttpMethod::Custom(s.to_uppercase())),
        )
    }

    /// The methods the picker lists, in its order.
    pub fn all() -> &'static [HttpMethod] {
        &[
            HttpMethod::Get,
            HttpMethod::Post,
            HttpMethod::Put,
            HttpMethod::Patch,
            HttpMethod::Delete,
        ]
    }
}

/// The Body tab's format; it picks the editor and the default Content-Type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BodyType {
    #[default]
    Json,
    Xml,
    Raw,
    Form,
    Binary,
}

impl BodyType {
    /// The Content-Type this body type implies, `None` when the body itself
    /// decides (binary files).
    pub fn content_type(self) -> Option<&'static str> {
        match self {
            BodyType::Json => Some("application/json"),
            BodyType::Xml => Some("application/xml"),
            BodyType::Form => Some("application/x-www-form-urlencoded"),
            BodyType::Raw => Some("text/plain"),
            BodyType::Binary => None,
        }
    }
}

/// Which side of a gRPC method streams; it decides how the call runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GrpcStreamingType {
    #[default]
    Unary,
    ServerStreaming,
    ClientStreaming,
    BidiStreaming,
}

impl GrpcStreamingType {
    /// The short tag the method picker shows beside a method.
    pub fn label(&self) -> &'static str {
        match self {
            GrpcStreamingType::Unary => "unary",
            GrpcStreamingType::ServerStreaming => "server",
            GrpcStreamingType::ClientStreaming => "client",
            GrpcStreamingType::BidiStreaming => "bidi",
        }
    }
}

/// A method from the loaded proto: `package.Service/Method` and how it streams.
#[derive(Debug, Clone)]
pub struct GrpcMethodInfo {
    pub full_name: String,
    pub streaming_type: GrpcStreamingType,
}

/// WebSocket connection state as the UI shows it, including the Connecting phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WsConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Error,
}

/// Socket.IO connection state as the UI shows it, including the Connecting phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SioConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    /// The connection failed or dropped with an error; Connect retries.
    Error,
}

/// The outcome of one CSV row in a data run.
#[derive(Debug, Clone)]
pub struct DataRunRow {
    pub row: usize,
    pub status: Option<u16>,
    pub passed: bool,
    pub error: Option<String>,
}

/// The table a row drag is reordering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KvList {
    Params,
    Headers,
    GrpcMeta,
}

/// A tRPC procedure's kind: a query is sent as GET, a mutation as POST.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrpcProcKind {
    Query,
    Mutation,
}

impl TrpcProcKind {
    /// The word that leads the procedure field, as in `query.user.list`.
    pub fn prefix(self) -> &'static str {
        match self {
            TrpcProcKind::Query => "query",
            TrpcProcKind::Mutation => "mutation",
        }
    }
}

/// A procedure in the tRPC playground sidebar.
#[derive(Clone, Debug)]
pub struct TrpcPlaygroundProc {
    pub kind: TrpcProcKind,
    pub name: String,
}

impl TrpcPlaygroundProc {
    /// The dotted path before the last name, the group the sidebar files it under.
    pub fn router(&self) -> &str {
        match self.name.rfind('.') {
            Some(dot) => &self.name[..dot],
            None => "",
        }
    }

    /// The last dotted name, the label the sidebar row shows.
    pub fn leaf(&self) -> &str {
        match self.name.rfind('.') {
            Some(dot) => &self.name[dot + 1..],
            None => &self.name,
        }
    }

    /// The procedure field's text for this entry: kind, then dotted name.
    pub fn full_procedure(&self) -> String {
        format!("{}.{}", self.kind.prefix(), self.name)
    }
}
