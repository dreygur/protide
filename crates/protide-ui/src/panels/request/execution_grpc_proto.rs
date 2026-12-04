use super::console_log::error_entry;
use super::*;
use gpui::Context;

/// The verb a proto that does not compile is logged under.
const PARSE_METHOD: &str = "PROTO";

impl RequestPanel {
    pub(super) fn load_proto_file(&mut self, cx: &mut Context<Self>) {
        file_dialog::prompt(
            cx,
            Pick::File,
            |d| {
                let d = d
                    .add_filter("Proto Files", &["proto"])
                    .set_title("Select Proto File");
                match last_paths::last_dir("proto_file") {
                    Some(dir) => d.set_directory(dir),
                    None => d,
                }
            },
            |this, path, cx| {
                last_paths::save_last_dir("proto_file", &path);
                this.load_grpc_proto_from_path(path, cx);
            },
        );
    }

    /// Read and compile the proto at `path`, filling the service and method
    /// pickers; a failure is logged to the console.
    pub(super) fn load_grpc_proto_from_path(
        &mut self,
        path: std::path::PathBuf,
        cx: &mut Context<Self>,
    ) {
        match std::fs::read_to_string(&path) {
            Ok(content) => {
                tracing::info!("Proto loaded: {}", path.display());
                self.grpc_proto_path = Some(path);
                self.grpc_proto_content = content.clone();
                if let Err(e) = self.parse_proto_services(&content) {
                    let target = self
                        .grpc_proto_path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    tracing::warn!("Proto did not compile, read as text: {target}: {e}");
                    let message =
                        format!("{e}; services were read from the text, every method as unary");
                    self.log_console(
                        error_entry(RequestMode::Grpc.label(), PARSE_METHOD, &target, message),
                        cx,
                    );
                }
                cx.notify();
            }
            Err(e) => {
                tracing::error!("Failed to read proto file: {}", e);
            }
        }
    }

    /// Fill the service and method pickers from the proto. One that does
    /// not compile is read as text, every method unary, and its compile
    /// error returned so the caller can report it.
    pub(super) fn parse_proto_services(&mut self, content: &str) -> Result<(), String> {
        self.grpc_services.clear();
        self.grpc_methods.clear();
        self.grpc_service = None;
        self.grpc_method = None;

        let parsed = match &self.grpc_proto_path {
            Some(path) => {
                protide_core::protocols::grpc::parse_proto_file(path).map_err(|e| e.to_string())
            }
            None => Err("no proto file".to_string()),
        };
        if let Ok(pool) = &parsed {
            for svc in pool.services() {
                let svc_name = svc.full_name().to_string();
                self.grpc_services.push(svc_name.clone());
                for method in svc.methods() {
                    let streaming_type =
                        match (method.is_client_streaming(), method.is_server_streaming()) {
                            (false, false) => GrpcStreamingType::Unary,
                            (false, true) => GrpcStreamingType::ServerStreaming,
                            (true, false) => GrpcStreamingType::ClientStreaming,
                            (true, true) => GrpcStreamingType::BidiStreaming,
                        };
                    self.grpc_methods.push(GrpcMethodInfo {
                        full_name: format!("{}/{}", svc_name, method.name()),
                        streaming_type,
                    });
                }
            }
            if let Some(s) = self.grpc_services.first() {
                self.grpc_service = Some(s.clone());
            }
            if let Some(m) = self.grpc_methods.first() {
                self.grpc_method = Some(m.clone());
            }
            return Ok(());
        }

        // Fallback: basic text parsing
        let mut in_service = false;
        let mut current_service = String::new();
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("service ")
                && let Some(name) = trimmed
                    .strip_prefix("service ")
                    .and_then(|s| s.split_whitespace().next())
            {
                current_service = name.to_string();
                self.grpc_services.push(current_service.clone());
                in_service = true;
            }
            if in_service
                && trimmed.starts_with("rpc ")
                && let Some(name) = trimmed
                    .strip_prefix("rpc ")
                    .and_then(|s| s.split('(').next())
                    .map(|s| s.trim())
            {
                self.grpc_methods.push(GrpcMethodInfo {
                    full_name: format!("{}/{}", current_service, name),
                    streaming_type: GrpcStreamingType::Unary,
                });
            }
            if in_service && trimmed == "}" {
                in_service = false;
            }
        }
        if let Some(s) = self.grpc_services.first() {
            self.grpc_service = Some(s.clone());
        }
        if let Some(m) = self.grpc_methods.first() {
            self.grpc_method = Some(m.clone());
        }
        parsed.map(|_| ())
    }
}
