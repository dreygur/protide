//! Request editor panel – URL input, method selector, headers/params/body, auth.

mod render;
mod render_auth;
mod render_auth_apikey_location;
mod render_auth_basic_apikey;
mod render_auth_content;
mod render_body;
mod render_body_form;
mod render_body_form_type_btn;
mod render_data;
mod render_dropdowns;
mod render_dropdowns_grpc;
mod render_graphql_query;
mod render_graphql_schema;
mod render_grpc;
mod render_grpc_proto;
mod render_http;
mod render_import;
mod render_kv;
mod render_kv_input;
mod render_scripts;
mod render_settings;
mod render_socketio;
mod render_socketio_auth;
mod render_socketio_compose;
mod render_socketio_helpers;
mod render_socketio_namespaces;
mod render_socketio_rooms;
mod render_tab_router;
mod render_trpc_pg_group;
mod render_trpc_pg_io;
mod render_trpc_pg_row;
mod render_trpc_pg_sidebar;
mod render_trpc_playground;
mod render_url_bar;
mod render_url_bar_actions;
mod render_url_bar_text;
mod render_websocket;
mod render_websocket_message;

mod body;
mod codegen;
mod draft_load;
mod draft_save;
mod editing_keys;
mod editing_kv;
mod editing_text;
mod editing_text_mouse;
mod editing_url;
mod execution_auth;
mod execution_grpc;
mod execution_grpc_proto;
mod execution_grpc_stream;
mod execution_http;
mod execution_http_body;
mod execution_sio;
mod execution_trpc;
mod execution_trpc_schema;
mod execution_ws;
mod file_state;
mod graphql;
mod import;
mod init;
mod save;
mod script_trust;
mod send;
mod sio_options;
mod sio_persist;
mod state;
mod url_metrics;
mod url_sync;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_gpui;
#[cfg(test)]
mod tests_save;
#[cfg(test)]
mod tests_sio;
#[cfg(test)]
mod tests_trust;

use super::console::{ConsoleEntry, ConsoleEntrySource, ConsolePanel, LogLevel};
use super::explorer::ExplorerPanel;
use super::file_dialog::{self, Pick};
use super::request_types::{
    ApiKeyLocation, AuthType, BodyType, EditTarget, FormField, FormFieldType, GrpcMethodInfo,
    GrpcStreamingType, HttpMethod, KeyValuePair, KvList, PendingEditor, RequestMode,
    SioConnectionState, TrpcPlaygroundProc, TrpcProcKind, WsConnectionState,
};
use super::response::{ResponseData, ResponsePanel};
use crate::last_paths;
use gpui::{Context, Entity, FocusHandle, ScrollHandle, Subscription, Window, prelude::*};
use gpui_component::input::InputState;
use http_parser::VariableExtraction;
use protide_core::codegen::Language as CodegenLanguage;
use protide_core::execution::sio::{
    SioCommand, SioConnectionParams, SioRingBuffer, SioUiEvent, SocketIoExecutor,
    TungsteniteSocketIoExecutor,
};
use protide_core::execution::ws::{
    TungsteniteExecutor, WebSocketExecutor, WsCommand, WsConnectionParams, WsDirection, WsEvent,
    WsMessage, WsRingBuffer,
};
use protide_core::execution::{
    ExecutionBody, ExecutionMode, ExecutionRequest, FormPart, FormPartValue, add_default_header,
};
pub use script_trust::ScriptTrust;
use std::marker::PhantomData;
use std::ops::Range;

/// Summary of a single type from a GraphQL schema introspection response.
#[derive(Clone, Debug)]
pub struct GqlSchemaType {
    pub name: String,
    pub kind: String,
}

/// State of the GraphQL schema for the current endpoint.
#[derive(Clone, Debug, Default)]
pub enum GraphqlSchemaState {
    #[default]
    Idle,
    Loading,
    Loaded(Vec<GqlSchemaType>),
    Error(String),
}

/// Run blocking work on its own thread and await it from a `cx.spawn` task.
/// Joining the thread directly inside the task would block the UI thread
/// until the work finished, so nothing (not even a loading state) renders.
async fn run_blocking<T: Send + 'static>(
    cx: &gpui::AsyncApp,
    work: impl FnOnce() -> T + Send + 'static,
) -> std::thread::Result<T> {
    cx.background_executor()
        .spawn(async move { std::thread::spawn(work).join() })
        .await
}

fn char_to_byte_offset(text: &str, char_idx: usize) -> usize {
    text.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(text.len())
}

/// Request editor panel.
/// `E` is the WebSocket backend (default: `TungsteniteExecutor`).
pub struct RequestPanel<E: WebSocketExecutor = TungsteniteExecutor> {
    pub(super) active_tab: usize,
    pub(super) method: HttpMethod,
    pub(super) url: String,
    pub(super) url_selection: Range<usize>,
    pub(super) method_dropdown_open: bool,
    pub(super) mode_dropdown_open: bool,
    pub(super) url_focus: FocusHandle,
    pub(super) is_selecting: bool,
    pub(super) url_input_left: f32,
    pub(super) url_input_width: f32,
    /// Whether the URL bar painted last frame was too narrow for labelled
    /// Code and Import buttons. Measured on the bar, so side panels count.
    pub(super) url_bar_compact: bool,
    pub(super) url_scroll_offset: f32,
    /// Scroll the last painted frame applied to the URL text. Click mapping
    /// reads this rather than `url_scroll_offset`, because a click arrives
    /// against the frame the user saw - which, if the input was not yet
    /// focused, was painted unscrolled.
    pub(super) url_render_scroll: f32,
    _edit_blur_sub: Option<Subscription>,
    pub(super) response_panel: Entity<ResponsePanel>,
    pub(super) loading: bool,
    pub(super) headers: Vec<KeyValuePair>,
    pub(super) params: Vec<KeyValuePair>,
    pub(super) form_data: Vec<FormField>,
    pub(super) body: String,
    pub(super) body_type: BodyType,
    pub(super) binary_file_path: Option<std::path::PathBuf>,
    pub(super) syncing_params: bool,
    pub(super) auth_type: AuthType,
    pub(super) bearer_token: String,
    pub(super) basic_username: String,
    pub(super) basic_password: String,
    pub(super) api_key_name: String,
    pub(super) api_key_value: String,
    pub(super) api_key_location: ApiKeyLocation,
    pub(super) active_edit: Option<EditTarget>,
    pub(super) edit_selection: Range<usize>,
    pub(super) edit_is_selecting: bool,
    pub(super) edit_input_origins: std::collections::HashMap<EditTarget, f32>,
    pub(super) url_undo_stack: std::collections::VecDeque<(String, Range<usize>)>,
    pub(super) url_redo_stack: std::collections::VecDeque<(String, Range<usize>)>,
    pub(super) edit_undo_stack: std::collections::VecDeque<(EditTarget, String, Range<usize>)>,
    pub(super) edit_redo_stack: std::collections::VecDeque<(EditTarget, String, Range<usize>)>,
    pub(super) skip_blur: bool,
    pub(super) edit_focus: FocusHandle,
    pub(super) body_focus: FocusHandle,
    pub(super) explorer_panel: Option<Entity<ExplorerPanel>>,
    pub(super) body_editor: Entity<InputState>,
    /// Scripts as last loaded. Editor text that differs is the user's own
    /// and trusted; equal text needs trust before it runs.
    pub(super) pre_script: String,
    pub(super) post_script: String,
    pub(super) tests: String,
    pub(super) pre_script_editor: Entity<InputState>,
    pub(super) post_script_editor: Entity<InputState>,
    pub(super) tests_editor: Entity<InputState>,
    pub(super) variable_extractions: Vec<VariableExtraction>,
    pub codegen_content: Option<String>,
    pub codegen_language: CodegenLanguage,
    pub codegen_editor: Entity<InputState>,
    pub import_modal_open: bool,
    pub(super) import_text: String,
    pub(super) import_error: Option<String>,
    pub(super) import_editor: Entity<InputState>,
    pub(super) request_mode: RequestMode,
    pub(super) graphql_query_editor: Entity<InputState>,
    pub(super) graphql_variables_editor: Entity<InputState>,
    pub(super) graphql_operation_name: String,
    pub(super) ws_state: WsConnectionState,
    pub(super) ws_messages: WsRingBuffer,
    pub(super) ws_message_editor: Entity<InputState>,
    ws_send_tx: Option<std::sync::mpsc::Sender<WsCommand>>,
    pub(super) ws_compose_h: f32,
    pub(super) ws_compose_drag: Option<(f32, f32)>,
    pub(super) ws_scroll: ScrollHandle,
    /// Sequence numbers (see `WsRingBuffer::iter_seq`) of folded message cards.
    pub(super) ws_collapsed: std::collections::HashSet<usize>,
    /// Bumped on every `connect_websocket` call; lets the spawned event loop
    /// detect it belongs to a stale (superseded) connection and no-op.
    pub(super) ws_generation: u64,
    pub(super) grpc_message_editor: Entity<InputState>,
    pub(super) grpc_metadata: Vec<KeyValuePair>,
    pub(super) grpc_proto_path: Option<std::path::PathBuf>,
    pub(super) grpc_proto_content: String,
    pub(super) grpc_services: Vec<String>,
    pub(super) grpc_service: Option<String>,
    pub(super) grpc_methods: Vec<GrpcMethodInfo>,
    pub(super) grpc_method: Option<GrpcMethodInfo>,
    pub(super) grpc_service_picker_open: bool,
    pub(super) grpc_method_picker_open: bool,
    pub(super) trpc_procedure: String,
    pub(super) trpc_params_editor: Entity<InputState>,
    pub(super) trpc_pg_procedures: Vec<TrpcPlaygroundProc>,
    pub(super) trpc_pg_selected: Option<usize>,
    pub(super) trpc_pg_loading: bool,
    pub(super) trpc_pg_response: Option<String>,
    pub(super) trpc_pg_error: Option<String>,
    pub(super) trpc_pg_status: Option<u16>,
    pub(super) trpc_pg_elapsed: Option<std::time::Duration>,
    pub(super) trpc_pg_search_input: Entity<InputState>,
    pub(super) trpc_pg_result_viewer: Entity<InputState>,
    pub(super) trpc_pg_add_input: Entity<InputState>,
    pub(super) trpc_pg_add_kind: TrpcProcKind,
    pub(super) trpc_pg_sidebar_w: f32,
    pub(super) trpc_pg_sidebar_drag: Option<(f32, f32)>,
    pub(super) trpc_pg_schema_loading: bool,
    pub(super) trpc_pg_schema_error: Option<String>,
    pub(super) trpc_pg_import_url_input: Entity<InputState>,
    pub(super) trpc_pg_show_import_url: bool,
    pub(super) trpc_pg_editing: Option<usize>,
    pub(super) trpc_pg_edit_input: Entity<InputState>,
    pub(super) trpc_pg_edit_kind: TrpcProcKind,
    pub(super) trpc_pg_editing_group: Option<String>,
    pub(super) trpc_pg_group_edit_input: Entity<InputState>,
    pub(super) sio_state: SioConnectionState,
    pub(super) sio_messages: SioRingBuffer,
    pub(super) sio_namespace: String,
    pub(super) sio_event_name: String,
    pub(super) sio_want_ack: bool,
    pub(super) sio_next_ack_id: u32,
    pub(super) sio_payload_editor: Entity<InputState>,
    sio_send_tx: Option<std::sync::mpsc::Sender<SioCommand>>,
    pub(super) sio_room_name: String,
    pub(super) sio_active_rooms: Vec<String>,
    pub(super) sio_scroll: ScrollHandle,
    /// Bumped on every `connect_socketio` call; lets the spawned event loop
    /// detect it belongs to a stale (superseded) connection and no-op.
    pub(super) sio_generation: u64,
    sio: sio_options::SioOptions,
    pub(super) kv_col_key_w: f32,
    pub(super) kv_col_drag: Option<(f32, f32)>,
    pub(super) script_pre_open: bool,
    pub(super) script_post_open: bool,
    pub(super) script_tests_open: bool,
    pub(super) script_pre_h: f32,
    pub(super) script_post_h: f32,
    pub(super) drag_script_pre: Option<(f32, f32)>,
    pub(super) drag_script_post: Option<(f32, f32)>,
    pub(super) current_file: Option<std::path::PathBuf>,
    /// Which request of `current_file` is loaded, counted from 0
    pub(super) current_request_index: usize,
    /// The request as last loaded from or saved to `current_file`; saving
    /// starts from it so annotations the editor does not show survive
    pub(super) loaded_request: Option<http_parser::Request>,
    /// Text of `current_file` as last loaded or written by the app
    pub(super) disk_content: Option<String>,
    /// What a save would have written right after the last load or save
    pub(super) clean_snapshot: Option<String>,
    /// Edits since the last load or save
    pub(super) dirty: bool,
    /// Set when the file watcher observes `current_file` change on disk
    /// while it's open here. Rendered as a visible warning on the Save
    /// button so the user can't blindly overwrite an external edit without
    /// at least seeing it happened - cleared on the next successful save or
    /// the next time the file is (re)loaded.
    pub(super) external_change_pending: bool,
    pub(super) save_feedback: bool,
    pub(super) custom_method_input: String,
    pub(super) custom_method_focus: FocusHandle,
    pub(super) graphql_schema: GraphqlSchemaState,
    pub(super) graphql_schema_search: String,
    pub(super) console_panel: Option<Entity<ConsolePanel>>,
    pub(super) csv_path: Option<std::path::PathBuf>,
    pub(super) data_results: Vec<crate::panels::request_types::DataRunRow>,
    pub(super) data_running: bool,
    pub(super) timeout_input: Entity<gpui_component::input::InputState>,
    pub(super) verify_ssl: bool,
    pub(super) impersonate_browser: bool,
    pub(super) kv_row_drag: Option<(KvList, usize, f32)>,
    pub(super) kv_row_drag_over: Option<usize>,
    pub(super) form_row_drag: Option<(usize, f32)>,
    pub(super) form_row_drag_over: Option<usize>,
    /// Editor content updates deferred until render() (set_value needs &mut Window).
    /// Each entry is (target editor, new content); applied and cleared on next render.
    pub(super) editor_pending: Vec<(PendingEditor, String)>,
    pub(super) pending_trust: Option<script_trust::PendingTrust<E>>,
    _executor: PhantomData<E>,
}
