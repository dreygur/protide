//! gRPC proto tab rendering for RequestPanel

use gpui::{Context, IntoElement, ParentElement, Role, Styled, div, prelude::*, px};

use super::RequestPanel;
use super::select::GRPC_PROTO;
use crate::components::ui_kit::{ButtonKind, button};
use crate::theme::{self, MONO_FONT, sizes, text};

impl RequestPanel {
    pub(super) fn render_grpc_proto_tab(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let proto_path = self
            .grpc_proto_path
            .as_ref()
            .map(|p| p.display().to_string());
        let has_proto = proto_path.is_some();

        div()
            .id("grpc-proto-tab")
            .size_full()
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex_none()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        button(
                            "load-proto-btn",
                            "Load .proto file",
                            ButtonKind::Primary,
                            cx,
                        )
                        .h(px(sizes::INPUT_MD))
                        .px(px(16.0))
                        .on_click(cx.listener(|this, _, _, cx| this.load_proto_file(cx)))
                        .child("Load .proto file"),
                    )
                    .when_some(proto_path, |el, path| {
                        el.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .font_family(MONO_FONT)
                                .text_size(px(text::META))
                                .text_color(c.text_muted)
                                .child(path),
                        )
                        .child(
                            div()
                                .id("clear-proto-btn")
                                .role(Role::Button)
                                .aria_label("Clear proto file")
                                .flex_none()
                                .h(px(sizes::INPUT_MD))
                                .px(px(12.0))
                                .flex()
                                .items_center()
                                .bg(c.bg_chip)
                                .cursor_pointer()
                                .text_size(px(text::META))
                                .text_color(c.text_muted)
                                .hover(|s| s.bg(c.error.opacity(0.1)).text_color(c.error))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.grpc_proto_path = None;
                                    this.grpc_proto_content.clear();
                                    this.grpc_services.clear();
                                    this.grpc_service = None;
                                    this.grpc_methods.clear();
                                    this.grpc_method = None;
                                    cx.notify();
                                }))
                                .child("Clear"),
                        )
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(text::META))
                            .text_color(c.text_muted)
                            .child("Proto Definition"),
                    )
                    .child(
                        div()
                            .id("proto-content-scroll")
                            .flex_1()
                            .w_full()
                            .border_1()
                            .border_color(c.border_control)
                            .bg(c.bg_secondary)
                            .p(px(12.0))
                            .overflow_scroll()
                            .track_scroll(&self.texts.proto_scroll)
                            .when(has_proto, |el| {
                                el.child(
                                    div()
                                        .font_family(MONO_FONT)
                                        .text_size(px(text::BODY))
                                        .line_height(px(18.0))
                                        .text_color(c.text_primary)
                                        .child(self.text(
                                            GRPC_PROTO,
                                            0,
                                            self.grpc_proto_content.clone(),
                                            cx,
                                        )),
                                )
                            })
                            .when(!has_proto, |el| {
                                el.child(
                                    div()
                                        .size_full()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(text::BODY))
                                        .text_color(c.text_muted)
                                        .child("No proto file loaded"),
                                )
                            }),
                    ),
            )
            .into_any_element()
    }
}
