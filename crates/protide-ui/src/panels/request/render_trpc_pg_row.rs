use super::super::request_types::{PendingEditor, TrpcProcKind};
use super::RequestPanel;
use super::select::PG_LEAF;
use crate::components::icons::{ICON_CHECK, ICON_CLOSE, ICON_EDIT, ICON_SM, icon};
use crate::components::selection::plain_click;
use crate::components::ui_kit::{input_group, left_bar, tooltip_text};
use crate::theme::{self, Colors, MONO_FONT, text};
use gpui::{
    AppContext, ClickEvent, Context, Div, ElementId, FontWeight, Hsla, IntoElement, ParentElement,
    Role, Styled, Toggled, div, prelude::*, px,
};
use gpui_component::{Sizable, input::Input};

/// The colour of a procedure kind: queries read like GET, mutations like POST.
pub(super) fn kind_color(kind: TrpcProcKind, c: &Colors) -> Hsla {
    match kind {
        TrpcProcKind::Query => c.method_get,
        TrpcProcKind::Mutation => c.method_post,
    }
}

/// The letter of a procedure kind.
pub(super) fn kind_letter(kind: TrpcProcKind) -> &'static str {
    match kind {
        TrpcProcKind::Query => "Q",
        TrpcProcKind::Mutation => "M",
    }
}

/// The 16px badge of a procedure kind holding `label` (its letter, plain or
/// selectable), tinted in the kind's colour.
pub(super) fn kind_badge(kind: TrpcProcKind, label: impl IntoElement, cx: &impl AppContext) -> Div {
    let color = kind_color(kind, &theme::current(cx).colors);
    kind_mark()
        .size(px(16.0))
        .bg(color.opacity(0.12))
        .text_color(color)
        .child(label)
}

/// The square that holds a kind letter: mono 700, centred.
fn kind_mark() -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .font_family(MONO_FONT)
        .text_size(px(text::HINT))
        .font_weight(FontWeight::BOLD)
}

/// A Q or M radio button: filled in its colour when `on`, outlined when off.
pub(super) fn kind_toggle(
    id: impl Into<ElementId>,
    kind: TrpcProcKind,
    on: bool,
    size: f32,
    cx: &impl AppContext,
) -> gpui::Stateful<Div> {
    let c = theme::current(cx).colors;
    let color = kind_color(kind, &c);
    kind_mark()
        .id(id)
        .role(Role::RadioButton)
        .aria_label(kind.prefix())
        .aria_toggled(Toggled::from(on))
        .child(kind_letter(kind))
        .size(px(size))
        .cursor_pointer()
        .when(on, |el| el.bg(color).text_color(c.text_on_accent))
        .when(!on, |el| {
            el.border_1()
                .border_color(c.border_control)
                .text_color(c.text_secondary)
                .hover(|s| s.text_color(c.text_primary))
        })
}

/// A 20px icon action inside a procedure or group row, named `label`.
pub(super) fn row_action(
    id: String,
    label: &'static str,
    src: &'static str,
    hover: Hsla,
    cx: &impl AppContext,
) -> gpui::Stateful<Div> {
    let c = theme::current(cx).colors;
    div()
        .id(gpui::SharedString::from(id))
        .role(Role::Button)
        .aria_label(label)
        .group("pg-action")
        .flex_none()
        .size(px(20.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(c.hover))
        .child(
            icon(src, ICON_SM, c.text_secondary).group_hover("pg-action", |s| s.text_color(hover)),
        )
}

impl RequestPanel {
    pub(super) fn render_pg_proc_row(
        &self,
        idx: usize,
        selected: Option<usize>,
        editing: Option<usize>,
        edit_kind: TrpcProcKind,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let kind = self.trpc_pg_procedures[idx].kind;
        let is_sel = selected == Some(idx);

        if editing == Some(idx) {
            let toggle = |k: TrpcProcKind, id: String, cx: &mut Context<Self>| {
                kind_toggle(id, k, edit_kind == k, 16.0, cx).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.trpc_pg_edit_kind = k;
                        cx.notify();
                    },
                ))
            };
            div()
                .id(format!("trpc-pg-row-{idx}"))
                .h(px(30.0))
                .px(px(8.0))
                .flex()
                .items_center()
                .gap(px(4.0))
                .bg(c.accent.opacity(0.04))
                .shadow(left_bar(c.accent))
                .child(
                    div()
                        .id(format!("trpc-pg-ek-{idx}"))
                        .role(Role::RadioGroup)
                        .aria_label("Procedure kind")
                        .flex()
                        .gap(px(4.0))
                        .child(toggle(
                            TrpcProcKind::Query,
                            format!("trpc-pg-ek-q-{idx}"),
                            cx,
                        ))
                        .child(toggle(
                            TrpcProcKind::Mutation,
                            format!("trpc-pg-ek-m-{idx}"),
                            cx,
                        )),
                )
                .child(
                    input_group(div(), "trpc-pg-edit", "Procedure name")
                        .flex_1()
                        .min_w_0()
                        .font_family(MONO_FONT)
                        .child(
                            Input::new(&self.trpc_pg_edit_input)
                                .with_size(gpui_component::Size::XSmall)
                                // Inputs set their own 14px text; match the rows.
                                .text_size(px(text::BODY)),
                        ),
                )
                .child(
                    row_action(
                        format!("trpc-pg-ok-{idx}"),
                        "Confirm edit",
                        ICON_CHECK,
                        c.success,
                        cx,
                    )
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            let n = this.trpc_pg_edit_input.read(cx).value().trim().to_string();
                            if !n.is_empty()
                                && let Some(proc) = this.trpc_pg_procedures.get_mut(idx)
                            {
                                proc.name = n;
                                proc.kind = this.trpc_pg_edit_kind;
                            }
                            this.trpc_pg_editing = None;
                            cx.notify();
                        }),
                    ),
                )
                .child(
                    row_action(
                        format!("trpc-pg-cl-{idx}"),
                        "Cancel edit",
                        ICON_CLOSE,
                        c.error,
                        cx,
                    )
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.trpc_pg_editing = None;
                            cx.notify();
                        }),
                    ),
                )
                .into_any_element()
        } else {
            let (name, leaf) = self
                .trpc_pg_procedures
                .get(idx)
                .map(|p| (p.name.clone(), p.leaf().to_string()))
                .unwrap_or_default();
            div()
                .id(format!("trpc-pg-row-{idx}"))
                .role(Role::ListBoxOption)
                .aria_label(name)
                .aria_selected(is_sel)
                .group("trpc-pg-row")
                .h(px(30.0))
                .pl(px(22.0))
                .pr(px(4.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .font_family(MONO_FONT)
                .text_size(px(text::BODY))
                .cursor_pointer()
                .when(is_sel, |el| {
                    el.bg(c.accent.opacity(0.08))
                        .shadow(left_bar(c.accent))
                        .text_color(c.text_primary)
                })
                .when(!is_sel, |el| {
                    el.text_color(c.text_soft).hover(|s| s.bg(c.row_hover))
                })
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    if !plain_click(this, event) {
                        return;
                    }
                    if let Some(proc) = this.trpc_pg_procedures.get(idx) {
                        this.trpc_pg_selected = Some(idx);
                        this.trpc_procedure = proc.full_procedure();
                    }
                    cx.notify();
                }))
                .child(kind_badge(kind, kind_letter(kind), cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(self.text(PG_LEAF, idx, leaf, cx)),
                )
                .child(
                    div()
                        .flex()
                        .opacity(0.0)
                        .group_hover("trpc-pg-row", |s| s.opacity(1.0))
                        .child(
                            row_action(
                                format!("trpc-pg-ed-{idx}"),
                                "Edit procedure",
                                ICON_EDIT,
                                c.accent,
                                cx,
                            )
                            .tooltip(tooltip_text("Edit procedure"))
                            .on_mouse_down(
                                gpui::MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    if let Some(proc) = this.trpc_pg_procedures.get(idx) {
                                        let n = proc.name.clone();
                                        this.trpc_pg_editing = Some(idx);
                                        this.trpc_pg_edit_kind = proc.kind;
                                        this.queue_editor(PendingEditor::TrpcPgEditInput, n);
                                        cx.notify();
                                    }
                                }),
                            ),
                        )
                        .child(
                            row_action(
                                format!("trpc-pg-del-{idx}"),
                                "Remove procedure",
                                ICON_CLOSE,
                                c.error,
                                cx,
                            )
                            .tooltip(tooltip_text("Remove procedure"))
                            .on_mouse_down(
                                gpui::MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.trpc_pg_procedures.remove(idx);
                                    match this.trpc_pg_selected {
                                        Some(s) if s == idx => this.trpc_pg_selected = None,
                                        Some(s) if s > idx => this.trpc_pg_selected = Some(s - 1),
                                        _ => {}
                                    }
                                    cx.notify();
                                }),
                            ),
                        ),
                )
                .into_any_element()
        }
    }
}
