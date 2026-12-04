use super::super::request_types::PendingEditor;
use super::RequestPanel;
use super::render_trpc_pg_row::row_action;
use super::select::PG_GROUP;
use crate::components::icons::{ICON_CHECK, ICON_CHEVRON_DOWN, ICON_CLOSE, ICON_SM, icon};
use crate::components::selection::plain_click;
use crate::components::ui_kit::input_group;
use crate::theme::{self, MONO_FONT, text};
use gpui::{
    ClickEvent, Context, FontWeight, IntoElement, ParentElement, Role, Styled, div, prelude::*, px,
};
use gpui_component::{Sizable, input::Input};

impl RequestPanel {
    /// The header of group `router`, its text keyed `key`.
    pub(super) fn render_pg_group_header(
        &self,
        router: String,
        key: usize,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let is_editing_group = self.trpc_pg_editing_group.as_deref() == Some(router.as_str());
        let router_click = router.clone();
        let router_ok = router.clone();
        if is_editing_group {
            div()
                .h(px(26.0))
                .px(px(6.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .child(
                    input_group(div(), "trpc-pg-group-edit", "Rename group")
                        .flex_1()
                        .min_w_0()
                        .font_family(MONO_FONT)
                        .child(
                            Input::new(&self.trpc_pg_group_edit_input)
                                .with_size(gpui_component::Size::XSmall)
                                // Inputs set their own 14px text; match the rows.
                                .text_size(px(text::BODY)),
                        ),
                )
                .child(
                    row_action(
                        format!("trpc-grp-ok-{router}"),
                        "Confirm rename",
                        ICON_CHECK,
                        c.success,
                        cx,
                    )
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            let nr = this
                                .trpc_pg_group_edit_input
                                .read(cx)
                                .value()
                                .trim()
                                .to_string();
                            let old = router_ok.clone();
                            for proc in &mut this.trpc_pg_procedures {
                                let or = proc.router().to_string();
                                let lf = proc.leaf().to_string();
                                let hit = if old == "(root)" {
                                    or.is_empty()
                                } else {
                                    or == old
                                };
                                if hit {
                                    proc.name = if nr.is_empty() {
                                        lf
                                    } else {
                                        format!("{}.{}", nr, lf)
                                    };
                                }
                            }
                            this.trpc_pg_editing_group = None;
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    row_action(
                        format!("trpc-grp-x-{router}"),
                        "Cancel rename",
                        ICON_CLOSE,
                        c.error,
                        cx,
                    )
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.trpc_pg_editing_group = None;
                            cx.notify();
                        }),
                    ),
                )
                .into_any_element()
        } else {
            div()
                .id(format!("trpc-grp-hdr-{}", router))
                .role(Role::Button)
                .aria_label(format!("Rename group {router}"))
                .h(px(22.0))
                .pl(px(8.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .font_family(MONO_FONT)
                .text_size(px(text::META))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.text_secondary)
                .cursor_pointer()
                .hover(|s| s.bg(c.row_hover))
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if !plain_click(this, event) {
                        return;
                    }
                    let d = if router_click == "(root)" {
                        String::new()
                    } else {
                        router_click.clone()
                    };
                    this.trpc_pg_editing_group = Some(router_click.clone());
                    this.queue_editor(PendingEditor::TrpcPgGroupEditInput, d);
                    cx.notify();
                }))
                .child(icon(ICON_CHEVRON_DOWN, ICON_SM, c.text_secondary))
                .child(self.text(PG_GROUP, key, router.clone(), cx))
                .into_any_element()
        }
    }
}
