//! The one key/value table every list draws: Params, Headers (every
//! protocol) and gRPC Metadata.

use gpui::{Context, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};

use super::super::request_types::{EditTarget, KeyValuePair, KvList};
use super::RequestPanel;
use crate::components::ui_kit::{add_row, kv_row, top_bar};
use crate::theme;
use protide_core::execution::ws::WebSocketExecutor;

/// What tells one key/value list's table from another's.
struct KvTable {
    prefix: &'static str,
    key_label: &'static str,
    key_placeholder: &'static str,
    key: fn(usize) -> EditTarget,
    value: fn(usize) -> EditTarget,
    /// Any row, blank ones included, can go while more than one is left.
    /// Otherwise a row can go once it holds text (the trailing blank row
    /// that the list keeps for typing stays).
    remove_any: bool,
    /// The "+ Add ..." row under a list that keeps no trailing blank row.
    add_label: Option<&'static str>,
}

fn table_of(list: KvList) -> KvTable {
    match list {
        KvList::Params => KvTable {
            prefix: "param",
            key_label: "KEY",
            key_placeholder: "Key",
            key: EditTarget::ParamKey,
            value: EditTarget::ParamValue,
            remove_any: false,
            add_label: None,
        },
        KvList::Headers => KvTable {
            prefix: "header",
            key_label: "HEADER",
            key_placeholder: "Header name",
            key: EditTarget::HeaderKey,
            value: EditTarget::HeaderValue,
            remove_any: false,
            add_label: None,
        },
        KvList::GrpcMeta => KvTable {
            prefix: "grpc-meta",
            key_label: "KEY",
            key_placeholder: "metadata-key",
            key: EditTarget::GrpcMetaKey,
            value: EditTarget::GrpcMetaValue,
            remove_any: true,
            add_label: Some("Add Metadata"),
        },
    }
}

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_params_tab(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        self.render_kv_tab(KvList::Params, cx)
    }

    pub(super) fn render_headers_tab(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        self.render_kv_tab(KvList::Headers, cx)
    }

    fn kv_list(&self, list: KvList) -> &[KeyValuePair] {
        match list {
            KvList::Params => &self.params,
            KvList::Headers => &self.headers,
            KvList::GrpcMeta => &self.grpc_metadata,
        }
    }

    fn add_kv(&mut self, list: KvList, cx: &mut Context<Self>) {
        match list {
            KvList::Params => &mut self.params,
            KvList::Headers => &mut self.headers,
            KvList::GrpcMeta => &mut self.grpc_metadata,
        }
        .push(KeyValuePair::default());
        cx.notify();
    }

    fn toggle_kv(&mut self, list: KvList, i: usize, cx: &mut Context<Self>) {
        match list {
            KvList::Params => self.toggle_param(i, cx),
            KvList::Headers => self.toggle_header(i, cx),
            KvList::GrpcMeta => self.toggle_grpc_meta(i, cx),
        }
    }

    fn remove_kv(&mut self, list: KvList, i: usize, cx: &mut Context<Self>) {
        match list {
            KvList::Params => self.remove_param(i, cx),
            KvList::Headers => self.remove_header(i, cx),
            KvList::GrpcMeta => self.remove_grpc_meta(i, cx),
        }
    }

    /// The key/value table of `list` (Params, Headers or gRPC metadata).
    pub(super) fn render_kv_tab(
        &mut self,
        list: KvList,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let t = table_of(list);
        let active_edit = self.active_edit;
        let rows: Vec<_> = self
            .kv_list(list)
            .iter()
            .map(|p| (p.enabled, p.key.clone(), p.value.clone()))
            .collect();
        let enabled_count = rows
            .iter()
            .filter(|(on, k, _)| *on && !k.is_empty())
            .count();
        let dragging = self.kv_row_drag.map(|(l, _, _)| l) == Some(list);
        let prefix = t.prefix;

        let mut container = div()
            .w_full()
            .p(px(12.0))
            .flex()
            .flex_col()
            .track_focus(&self.edit_focus)
            .child(self.render_kv_table_header(t.key_label, "VALUE", enabled_count, cx));

        let row_count = rows.len();
        for (i, (is_enabled, key, value)) in rows.into_iter().enumerate() {
            let can_remove = if t.remove_any {
                row_count > 1
            } else {
                !key.is_empty() || !value.is_empty()
            };
            let (key_target, value_target) = ((t.key)(i), (t.value)(i));
            let selection = |target| {
                if active_edit == Some(target) {
                    self.edit_selection.clone()
                } else {
                    0..0
                }
            };
            let (key_sel, value_sel) = (selection(key_target), selection(value_target));
            let editing_key = active_edit == Some(key_target);
            let editing_value = active_edit == Some(value_target);
            let drop_here = dragging && self.kv_row_drag_over == Some(i);

            container = container.child(
                kv_row(cx)
                    .id(SharedString::from(format!("{prefix}-row-{i}")))
                    .when(!editing_key && !editing_value, |el| {
                        el.hover(|s| s.bg(c.hover))
                    })
                    .when(drop_here, |el| el.shadow(top_bar(c.accent)))
                    .child(self.render_kv_row_drag_handle(list, i, cx))
                    .child(
                        self.render_kv_checkbox(
                            format!("{prefix}-checkbox-{i}").into(),
                            is_enabled,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_kv(list, i, cx))),
                    )
                    .child(self.render_kv_input(
                        format!("{prefix}-key-{i}"),
                        key_target,
                        &key,
                        t.key_placeholder,
                        editing_key,
                        key_sel,
                        px(self.kv_col_key_w),
                        cx,
                    ))
                    .child(
                        self.render_kv_input_flex(
                            format!("{prefix}-value-{i}"),
                            value_target,
                            &value,
                            "Value",
                            editing_value,
                            value_sel,
                            cx,
                        )
                        // Under the column resize handle.
                        .ml(px(4.0)),
                    )
                    .child(
                        self.render_kv_remove_btn(
                            format!("{prefix}-remove-{i}").into(),
                            can_remove,
                            cx,
                        )
                        .when(can_remove, |el| {
                            el.on_click(
                                cx.listener(move |this, _, _, cx| this.remove_kv(list, i, cx)),
                            )
                        }),
                    ),
            );
        }

        container
            .when_some(t.add_label, |el, label| {
                el.child(
                    add_row(format!("{prefix}-add"), label, cx)
                        .on_click(cx.listener(move |this, _, _, cx| this.add_kv(list, cx))),
                )
            })
            .into_any_element()
    }
}
