//! Form body rendering for RequestPanel: KEY, TYPE and VALUE columns, a
//! Text/File type button per row and a file picker for File rows.

use gpui::{
    Context, IntoElement, ParentElement, Role, SharedString, Styled, Toggled, div, prelude::*, px,
};

use super::super::request_types::{EditTarget, FormFieldType};
use super::RequestPanel;
use crate::components::ui_kit::{ButtonKind, button, column_label, kv_header, kv_row, top_bar};
use crate::theme::{self, MONO_FONT, sizes, text};

const KEY_W: f32 = 130.0;
const TYPE_W: f32 = 50.0;

impl RequestPanel {
    pub(super) fn render_form_body(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let can_remove = self.form_data.len() > 1;
        let active_edit = self.active_edit;
        let enabled_count = self.form_data.iter().filter(|f| f.is_sent()).count();
        let rows: Vec<_> = self
            .form_data
            .iter()
            .map(|f| {
                (
                    f.enabled,
                    f.key.clone(),
                    f.value.clone(),
                    f.field_type == FormFieldType::File,
                    f.file_path.is_some(),
                )
            })
            .collect();
        let dragging = self.form_row_drag.is_some();

        let mut container = div()
            .w_full()
            .p(px(12.0))
            .flex()
            .flex_col()
            .track_focus(&self.edit_focus)
            .child(
                kv_header(cx)
                    .mb(px(4.0))
                    .child(div().flex_none().w(px(12.0)))
                    .child(div().flex_none().size(px(16.0)))
                    .child(column_label("KEY", cx).w(px(KEY_W)))
                    .child(column_label("TYPE", cx).w(px(TYPE_W)))
                    .child(self.render_value_label("VALUE", enabled_count, cx))
                    .child(div().flex_none().size(px(sizes::ICON_BUTTON))),
            );

        for (i, (is_enabled, key, value, is_file, has_file)) in rows.into_iter().enumerate() {
            let key_target = EditTarget::FormKey(i);
            let value_target = EditTarget::FormValue(i);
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
            let drop_here = dragging && self.form_row_drag_over == Some(i);

            container = container.child(
                kv_row()
                    .id(SharedString::from(format!("form-row-{i}")))
                    .when(!editing_key && !editing_value, |el| {
                        el.hover(|s| s.bg(c.hover))
                    })
                    .when(drop_here, |el| el.shadow(top_bar(c.accent)))
                    .child(self.render_form_row_drag_handle(i, cx))
                    .child(
                        self.render_kv_checkbox(
                            format!("form-checkbox-{i}").into(),
                            is_enabled,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.toggle_form_field(i, cx);
                        })),
                    )
                    .child(self.render_kv_input(
                        format!("form-key-{i}"),
                        key_target,
                        &key,
                        "key",
                        editing_key,
                        key_sel,
                        px(KEY_W),
                        cx,
                    ))
                    .child(
                        div()
                            .id(SharedString::from(format!("form-type-{i}")))
                            .role(Role::Switch)
                            .aria_label("Send as file")
                            .aria_toggled(Toggled::from(is_file))
                            .flex_none()
                            .w(px(TYPE_W))
                            .h(px(sizes::INPUT_XS))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .border_1()
                            .border_color(c.border_control)
                            .bg(c.bg_elevated)
                            .hover(|s| s.bg(c.menu_hover))
                            .text_size(px(text::META))
                            .text_color(if is_file { c.accent } else { c.text_muted })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.toggle_form_field_type(i, cx);
                            }))
                            .child(if is_file { "File" } else { "Text" }),
                    )
                    .child(if is_file {
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .h(px(sizes::INPUT_XS))
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                button(
                                    format!("form-file-btn-{i}"),
                                    "Choose File",
                                    ButtonKind::Secondary,
                                    cx,
                                )
                                .h(px(sizes::INPUT_XS))
                                .px(px(10.0))
                                .text_size(px(text::META))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.select_form_file(i, cx);
                                }))
                                .child("Choose File"),
                            )
                            .child(if has_file {
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_ellipsis()
                                    .font_family(MONO_FONT)
                                    .text_size(px(text::BODY))
                                    .text_color(c.text_primary)
                                    .child(value)
                            } else {
                                div()
                                    .text_size(px(text::BODY))
                                    .text_color(c.text_muted)
                                    .child("No file selected")
                            })
                            .into_any_element()
                    } else {
                        self.render_kv_input_flex(
                            format!("form-value-{i}"),
                            value_target,
                            &value,
                            "value",
                            editing_value,
                            value_sel,
                            cx,
                        )
                        .into_any_element()
                    })
                    .child(
                        self.render_kv_remove_btn(
                            format!("form-remove-{i}").into(),
                            can_remove,
                            cx,
                        )
                        .when(can_remove, |el| {
                            el.on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_form_field(i, cx);
                            }))
                        }),
                    ),
            );
        }

        container
            .child(
                div().w_full().pt(px(8.0)).child(
                    self.render_kv_add_btn("add-form-field-btn", "+ Add Field", cx)
                        .on_click(cx.listener(|this, _, _, cx| this.add_form_field(cx))),
                ),
            )
            .into_any_element()
    }
}
