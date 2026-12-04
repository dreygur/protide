use super::*;
use crate::components::ui_kit::{
    ButtonKind, add_row, button, column_label, empty_state, grip_handle, remove_btn, top_bar,
};
use crate::theme::sizes;
use gpui::{
    Context, IntoElement, MouseButton, MouseDownEvent, ParentElement, SharedString, Styled, Window,
    div, px,
};

/// Side of the editor's delete environment button.
const DELETE_ENV_BUTTON: f32 = 22.0;
/// Left inset of the header labels and "Add variable", past the row grips.
const GRIP_INSET: f32 = 16.0;

impl ExplorerPanel {
    /// The active environment's variables: KEY/VALUE header with the delete
    /// environment button, one row per variable, and "Add variable".
    pub(super) fn render_env_editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let vars: Vec<(usize, String)> = self
            .env_state
            .active()
            .map(|e| e.variables.keys().cloned().enumerate().collect())
            .unwrap_or_default();
        let dragging = self.env_row_drag.map(|(i, _)| i);
        let can_delete = self.env_state.environments.len() > 1;
        let active_index = self.env_state.active_index;
        let has_vars = !vars.is_empty();
        let accent = theme::current(cx).colors.accent;

        div()
            .w_full()
            .flex()
            .flex_col()
            .px(px(12.0))
            .pt(px(8.0))
            .pb(px(4.0))
            .child(
                div()
                    .h(px(sizes::INPUT_XS))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .pl(px(GRIP_INSET))
                    .child(column_label("KEY", cx).w(px(self.env_col_key_w)))
                    .child(self.render_env_col_drag_handle(cx))
                    .child(column_label("VALUE", cx).flex_1())
                    .when_some(active_index.filter(|_| can_delete), |el, idx| {
                        el.child(
                            icon_btn("delete-env-btn", "Delete environment", ICON_TRASH, cx)
                                .size(px(DELETE_ENV_BUTTON))
                                .tooltip(tooltip_text("Delete environment"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.delete_environment(idx, cx);
                                })),
                        )
                    }),
            )
            .children(vars.into_iter().map(|(i, key)| {
                let drop_here = dragging.is_some() && self.env_row_drag_over == Some(i);

                div()
                    .h(px(sizes::INPUT_MD))
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .when(drop_here, |el| el.shadow(top_bar(accent)))
                    .child(
                        grip_handle(
                            SharedString::from(format!("env-grip-{}", i)),
                            dragging == Some(i),
                            cx,
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                                this.env_row_drag = Some((i, f32::from(event.position.y)));
                                this.env_row_drag_over = Some(i);
                                cx.notify();
                            }),
                        ),
                    )
                    .child(self.render_text_input(
                        format!("var-key-{}", i),
                        EnvEditTarget::VarKey(i),
                        Some(self.env_col_key_w),
                        window,
                        cx,
                    ))
                    .child(self.render_text_input(
                        format!("var-value-{}", i),
                        EnvEditTarget::VarValue(i),
                        None,
                        window,
                        cx,
                    ))
                    .child(
                        remove_btn(
                            SharedString::from(format!("var-remove-{}", i)),
                            "Remove variable",
                            cx,
                        )
                        .size(px(sizes::INPUT_XS))
                        .tooltip(tooltip_text("Remove variable"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove_variable(&key, cx);
                        })),
                    )
            }))
            .when(has_vars, |el| {
                el.child(
                    add_row("add-var-ghost", "Add variable", cx)
                        .pl(px(GRIP_INSET))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.add_variable(cx);
                        })),
                )
            })
            .when(!has_vars, |el| {
                el.child(
                    empty_state(ICON_BRACES, "No variables defined", "", None, cx)
                        .h_auto()
                        .px(px(16.0))
                        .child(
                            button(
                                "add-first-var-btn",
                                "Add Variable",
                                ButtonKind::Outline(Some(accent)),
                                cx,
                            )
                            .mt(px(6.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.add_variable(cx);
                            }))
                            .child(icon(ICON_PLUS, ICON_SM, accent))
                            .child("Add Variable"),
                        ),
                )
            })
    }
}
