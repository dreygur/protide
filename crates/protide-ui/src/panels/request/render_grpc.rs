//! gRPC message and metadata tab rendering for RequestPanel

use crate::components::code_editor;
use gpui::{Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::super::request_types::{GrpcStreamingType, KvList};
use super::RequestPanel;
use super::render_dropdowns_grpc::GrpcPicker;
use crate::theme::{self, text};
use protide_core::execution::ws::WebSocketExecutor;

/// The splitter in `execution_grpc_stream.rs` cuts on the `---` line.
const STREAM_HINT: &str = "Separate stream messages with a line holding only ---";

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_grpc_message_tab(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let sends_many = self.grpc_method.as_ref().is_some_and(|m| {
            matches!(
                m.streaming_type,
                GrpcStreamingType::ClientStreaming | GrpcStreamingType::BidiStreaming
            )
        });

        div()
            .id("grpc-message-tab")
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .flex()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .pt(px(10.0))
                    .child(
                        self.render_grpc_picker(GrpcPicker::Service, window, cx)
                            .w(gpui::relative(0.42)),
                    )
                    .child(
                        self.render_grpc_picker(GrpcPicker::Method, window, cx)
                            .flex_1(),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_baseline()
                    .gap(px(10.0))
                    .px(px(12.0))
                    .pt(px(12.0))
                    .pb(px(6.0))
                    .text_size(px(text::META))
                    .child(
                        div()
                            .text_color(c.text_primary)
                            .child("Request Message (JSON)"),
                    )
                    .when(sends_many, |el| {
                        el.child(
                            div()
                                .debug_selector(|| "grpc-stream-hint".to_string())
                                .text_color(c.text_secondary)
                                .child(STREAM_HINT),
                        )
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(120.0))
                    .mx(px(12.0))
                    .mb(px(12.0))
                    .border_1()
                    .border_color(c.border_control)
                    .overflow_hidden()
                    .child(code_editor(&self.grpc_message_editor)),
            )
            .when(self.grpc_proto_path.is_none(), |el| {
                el.child(
                    div()
                        .flex_none()
                        .mx(px(12.0))
                        .mb(px(12.0))
                        .py(px(8.0))
                        .px(px(12.0))
                        .bg(c.accent.opacity(0.1))
                        .text_size(px(text::META))
                        .text_color(c.text_secondary)
                        .child(
                            "Load a .proto file in the Proto tab to select services and methods",
                        ),
                )
            })
            .into_any_element()
    }

    pub(super) fn render_grpc_metadata_tab(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        self.render_kv_tab(KvList::GrpcMeta, cx)
    }
}
