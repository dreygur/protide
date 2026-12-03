use super::execution_grpc_stream::{call_grpc, grpc_error_response};
use super::*;
use gpui::Context;

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn toggle_grpc_service_picker(&mut self, cx: &mut Context<Self>) {
        self.grpc_service_picker_open = !self.grpc_service_picker_open;
        self.grpc_method_picker_open = false;
        cx.notify();
    }

    pub(super) fn toggle_grpc_method_picker(&mut self, cx: &mut Context<Self>) {
        if self.grpc_service.is_none() {
            return;
        }
        self.grpc_method_picker_open = !self.grpc_method_picker_open;
        self.grpc_service_picker_open = false;
        cx.notify();
    }

    pub(super) fn select_grpc_service(&mut self, service: String, cx: &mut Context<Self>) {
        let prefix = format!("{}/", service);
        self.grpc_method = self
            .grpc_methods
            .iter()
            .find(|m| m.full_name.starts_with(&prefix))
            .cloned();
        self.grpc_service = Some(service);
        self.grpc_service_picker_open = false;
        cx.notify();
    }

    pub(super) fn select_grpc_method(&mut self, method: GrpcMethodInfo, cx: &mut Context<Self>) {
        self.grpc_method = Some(method);
        self.grpc_method_picker_open = false;
        cx.notify();
    }

    pub(super) fn send_grpc_request(&mut self, cx: &mut Context<Self>) {
        let Some(method) = self.grpc_method.clone() else {
            return;
        };
        let Some(proto_path) = self.grpc_proto_path.clone() else {
            return;
        };

        let message = self.grpc_message_editor.read(cx).value().to_string();
        let env_state = self
            .explorer_panel
            .as_ref()
            .map(|p| p.read(cx).env_state().clone());
        let substitute = |s: &str| -> String {
            if let Some(ref env) = env_state {
                env.substitute(s)
            } else {
                s.to_string()
            }
        };
        let url = substitute(&self.url);
        let metadata: Vec<(String, String)> = self
            .grpc_metadata
            .iter()
            .filter(|m| m.enabled && !m.key.is_empty())
            .map(|m| (substitute(&m.key), substitute(&m.value)))
            .collect();
        log::info!("gRPC {} {}", url, method.full_name);

        self.spawn_request(
            move |cancel| call_grpc(cancel, &url, &method, &message, metadata, &proto_path),
            |this, result, cx| {
                let response = result.unwrap_or_else(grpc_error_response);
                this.response_panel
                    .update(cx, |panel, cx| panel.set_response(response, cx));
            },
            cx,
        );
    }
}
