use super::*;

impl<E: WebSocketExecutor> RequestPanel<E> {
    /// Capture a serialisable snapshot of the current editor state.
    pub fn capture_draft(&self, cx: &gpui::App) -> crate::session::RequestDraft {
        use crate::session::{HeaderEntry, RequestDraft};
        use ApiKeyLocation::*;
        use AuthType::*;

        RequestDraft {
            protocol: match self.request_mode {
                RequestMode::Http => "http",
                RequestMode::GraphQL => "graphql",
                RequestMode::WebSocket => "websocket",
                RequestMode::Grpc => "grpc",
                RequestMode::Trpc => "trpc",
                RequestMode::SocketIo => "socketio",
            }
            .to_string(),
            active_tab: self.active_tab,
            url: self.url.clone(),
            method: self.method.as_str().to_string(),
            headers: self
                .headers
                .iter()
                .filter(|h| !h.key.is_empty())
                .map(|h| HeaderEntry {
                    key: h.key.clone(),
                    value: h.value.clone(),
                    enabled: h.enabled,
                })
                .collect(),
            body: self.body_editor.read(cx).value().to_string(),
            body_type: match self.body_type {
                BodyType::Json => "json",
                BodyType::Xml => "xml",
                BodyType::Raw => "raw",
                BodyType::Form => "form",
                BodyType::Binary => "binary",
            }
            .to_string(),
            auth_type: match self.auth_type {
                None => "none",
                Bearer => "bearer",
                Basic => "basic",
                ApiKey => "apikey",
            }
            .to_string(),
            bearer_token: self.bearer_token.clone(),
            basic_username: self.basic_username.clone(),
            basic_password: self.basic_password.clone(),
            api_key_name: self.api_key_name.clone(),
            api_key_value: self.api_key_value.clone(),
            api_key_location: match self.api_key_location {
                Header => "header",
                QueryParam => "query",
            }
            .to_string(),
            graphql_query: self.graphql_query_editor.read(cx).value().to_string(),
            graphql_variables: self.graphql_variables_editor.read(cx).value().to_string(),
            graphql_operation_name: self.graphql_operation_name.clone(),
            grpc_message: self.grpc_message_editor.read(cx).value().to_string(),
            grpc_proto_path: self.grpc_proto_path.clone(),
            grpc_service: self.grpc_service.clone(),
            grpc_method_name: self.grpc_method.as_ref().map(|m| m.full_name.clone()),
            trpc_procedure: self.trpc_procedure.clone(),
            trpc_params: self.trpc_params_editor.read(cx).value().to_string(),
            ws_message: self.ws_message_editor.read(cx).value().to_string(),
            sio_namespace: self.sio_namespace.clone(),
            sio_event_name: self.sio_event_name.clone(),
            sio_payload: self.sio_payload_editor.read(cx).value().to_string(),
            sio_ack: self.sio_want_ack,
            sio_namespaces: self.sio.saved_namespaces(),
            sio_rooms: self.sio.saved_rooms(&self.sio_active_rooms),
            sio_join_event: self.sio.join_event.clone(),
            sio_leave_event: self.sio.leave_event.clone(),
            sio_auth: self.sio.auth.clone(),
        }
    }

    /// Restore editor state from a previously captured draft.
    pub fn restore_from_draft(
        &mut self,
        draft: &crate::session::RequestDraft,
        cx: &mut Context<Self>,
    ) {
        // Switch protocol mode
        self.request_mode = match draft.protocol.as_str() {
            "graphql" => RequestMode::GraphQL,
            "websocket" => RequestMode::WebSocket,
            "grpc" => RequestMode::Grpc,
            "trpc" => RequestMode::Trpc,
            "socketio" => RequestMode::SocketIo,
            _ => RequestMode::Http,
        };
        // Clamp: a session file can carry a tab index that does not exist in the
        // restored protocol (hand-edited, truncated, or written by a build with a
        // different tab set). An out-of-range index leaves the editor showing an
        // empty pane with no tab highlighted.
        self.active_tab = draft
            .active_tab
            .min(self.request_mode.tab_labels().len().saturating_sub(1));
        self.active_edit = Option::None;
        self.method_dropdown_open = false;
        self.variable_extractions.clear();

        // Method + URL
        if let Some(m) = HttpMethod::from_str(&draft.method) {
            self.method = m;
        }
        self.url = draft.url.clone();
        let len = self.url.chars().count();
        self.url_selection = len..len;

        // Headers
        self.headers = draft
            .headers
            .iter()
            .map(|h| KeyValuePair {
                key: h.key.clone(),
                value: h.value.clone(),
                enabled: h.enabled,
            })
            .collect();
        self.headers.push(KeyValuePair::default());

        // Body
        self.body_type = match draft.body_type.as_str() {
            "xml" => BodyType::Xml,
            "raw" => BodyType::Raw,
            "form" => BodyType::Form,
            "binary" => BodyType::Binary,
            _ => BodyType::Json,
        };
        if !draft.body.is_empty() {
            self.queue_editor(PendingEditor::Body, draft.body.clone());
        }

        // Auth
        self.auth_type = match draft.auth_type.as_str() {
            "bearer" => AuthType::Bearer,
            "basic" => AuthType::Basic,
            "apikey" => AuthType::ApiKey,
            _ => AuthType::None,
        };
        self.bearer_token = draft.bearer_token.clone();
        self.basic_username = draft.basic_username.clone();
        self.basic_password = draft.basic_password.clone();
        self.api_key_name = draft.api_key_name.clone();
        self.api_key_value = draft.api_key_value.clone();
        self.api_key_location = match draft.api_key_location.as_str() {
            "query" => ApiKeyLocation::QueryParam,
            _ => ApiKeyLocation::Header,
        };

        // GraphQL
        if !draft.graphql_query.is_empty() {
            self.queue_editor(PendingEditor::GraphqlQuery, draft.graphql_query.clone());
        }
        if !draft.graphql_variables.is_empty() {
            self.queue_editor(
                PendingEditor::GraphqlVariables,
                draft.graphql_variables.clone(),
            );
        }
        self.graphql_operation_name = draft.graphql_operation_name.clone();

        // gRPC
        if !draft.grpc_message.is_empty() {
            self.queue_editor(PendingEditor::GrpcMessage, draft.grpc_message.clone());
        }
        if let Some(ref proto_path) = draft.grpc_proto_path {
            self.load_grpc_proto_from_path(proto_path.clone(), cx);
            if let Some(ref svc) = draft.grpc_service
                && self.grpc_services.contains(svc)
            {
                self.grpc_service = Some(svc.clone());
                self.grpc_methods
                    .retain(|m| m.full_name.starts_with(svc.as_str()));
            }
            if let Some(ref method_name) = draft.grpc_method_name
                && let Some(m) = self
                    .grpc_methods
                    .iter()
                    .find(|m| &m.full_name == method_name)
            {
                self.grpc_method = Some(m.clone());
            }
        }

        // tRPC
        self.trpc_procedure = draft.trpc_procedure.clone();
        if !draft.trpc_params.is_empty() {
            self.queue_editor(PendingEditor::TrpcParams, draft.trpc_params.clone());
        }

        // WebSocket
        if !draft.ws_message.is_empty() {
            self.queue_editor(PendingEditor::WsMessage, draft.ws_message.clone());
        }

        // Socket.IO
        self.sio_namespace = draft.sio_namespace.clone();
        self.sio_event_name = draft.sio_event_name.clone();
        if !draft.sio_payload.is_empty() {
            self.queue_editor(PendingEditor::SioPayload, draft.sio_payload.clone());
        }
        self.sio_want_ack = draft.sio_ack;
        self.sio.pending_namespaces = draft.sio_namespaces.clone();
        self.sio.pending_rooms = draft.sio_rooms.clone();
        self.sio
            .set_room_events(Some(&draft.sio_join_event), Some(&draft.sio_leave_event));
        self.sio.auth = draft.sio_auth.clone();

        // URL sync keeps disabled params; a restored request starts with none.
        self.params = vec![KeyValuePair::default()];
        self.sync_params_from_url(cx);
        cx.notify();
    }
}
