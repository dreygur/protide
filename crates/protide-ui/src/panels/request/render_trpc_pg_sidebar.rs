//! tRPC Playground: the procedure list and the add procedure row

use super::super::request_types::{PendingEditor, TrpcPlaygroundProc, TrpcProcKind};
use super::RequestPanel;
use super::render_trpc_pg_row::kind_toggle;
use crate::components::icons::ICON_PLUS;
use crate::components::ui_kit::{icon_btn, input_group, tooltip_text};
use crate::theme::{self, MONO_FONT, text};
use gpui::{Context, IntoElement, ParentElement, Role, Styled, div, prelude::*, px};
use gpui_component::{Sizable, input::Input};

impl RequestPanel {
    pub(super) fn render_pg_proc_list(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let search = self.trpc_pg_search_input.read(cx).value().to_string();
        let q = search.to_lowercase();

        let filtered: Vec<usize> = self
            .trpc_pg_procedures
            .iter()
            .enumerate()
            .filter(|(_, p)| q.is_empty() || p.name.to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect();

        let mut routers: Vec<String> = Vec::new();
        for &idx in &filtered {
            let r = self.trpc_pg_procedures[idx].router();
            let key = if r.is_empty() {
                "(root)".to_string()
            } else {
                r.to_string()
            };
            if !routers.contains(&key) {
                routers.push(key);
            }
        }

        let selected = self.trpc_pg_selected;
        let editing = self.trpc_pg_editing;
        let edit_kind = self.trpc_pg_edit_kind;

        div()
            .id("trpc-pg-proc-list")
            .role(Role::ListBox)
            .aria_label("Procedures")
            .flex_1()
            .w_full()
            .overflow_scroll()
            .track_scroll(&self.texts.pg_procs_scroll)
            .flex()
            .flex_col()
            .children(routers.into_iter().map(|router| {
                let procs: Vec<usize> = filtered
                    .iter()
                    .copied()
                    .filter(|&i| {
                        let r = self.trpc_pg_procedures[i].router();
                        (if r.is_empty() { "(root)" } else { r }) == router.as_str()
                    })
                    .collect();

                // Group header, normal or edit mode, keyed by its first
                // procedure, which no other group holds.
                let first = procs.first().copied().unwrap_or_default();
                let group_header = self.render_pg_group_header(router, first, cx);

                div()
                    .flex_none()
                    .flex()
                    .flex_col()
                    .child(group_header)
                    .children(
                        procs.into_iter().map(|idx| {
                            self.render_pg_proc_row(idx, selected, editing, edit_kind, cx)
                        }),
                    )
            }))
            .into_any_element()
    }

    pub(super) fn render_pg_add_row(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let add_kind = self.trpc_pg_add_kind;
        let chip = |kind: TrpcProcKind, id: &'static str, cx: &mut Context<Self>| {
            kind_toggle(id, kind, add_kind == kind, 22.0, cx).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.trpc_pg_add_kind = kind;
                    cx.notify();
                },
            ))
        };
        div()
            .flex_none()
            .h(px(40.0))
            .px(px(8.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .border_t_1()
            .border_color(c.border)
            .child(
                div()
                    .id("trpc-pg-kind")
                    .role(Role::RadioGroup)
                    .aria_label("New procedure kind")
                    .flex()
                    .gap(px(4.0))
                    .child(chip(TrpcProcKind::Query, "trpc-pg-kind-q", cx))
                    .child(chip(TrpcProcKind::Mutation, "trpc-pg-kind-m", cx)),
            )
            .child(
                input_group(div(), "trpc-pg-add", "New procedure")
                    .flex_1()
                    .min_w_0()
                    .font_family(MONO_FONT)
                    .child(
                        Input::new(&self.trpc_pg_add_input)
                            .with_size(gpui_component::Size::Small)
                            // Inputs set their own 14px text; match the rows.
                            .text_size(px(text::BODY)),
                    ),
            )
            .child(
                icon_btn("trpc-pg-add-btn", "Add procedure", ICON_PLUS, cx)
                    .tooltip(tooltip_text("Add procedure"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let name = this.trpc_pg_add_input.read(cx).value().trim().to_string();
                        if !name.is_empty() {
                            let kind = this.trpc_pg_add_kind;
                            this.trpc_pg_procedures
                                .push(TrpcPlaygroundProc { kind, name });
                            this.queue_editor(PendingEditor::TrpcPgAddInput, String::new());
                            cx.notify();
                        }
                    })),
            )
            .into_any_element()
    }
}
