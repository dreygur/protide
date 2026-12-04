//! tRPC Playground: top level layout and the procedures aside header

use super::RequestPanel;
use super::select::PG_SCHEMA_ERROR;
use crate::components::icons::{ICON_FILE, ICON_GLOBE, ICON_REFRESH, ICON_SEARCH, ICON_SM, icon};
use crate::components::ui_kit::{
    ButtonKind, button, count_chip, icon_btn, input_group, resize_handle, tooltip_text,
};
use crate::theme::{self, sizes, text};
use gpui::{
    Axis, Context, FontWeight, IntoElement, MouseDownEvent, MouseMoveEvent, ParentElement, Styled,
    deferred, div, prelude::*, px,
};
use gpui_component::{Sizable, input::Input};

impl RequestPanel {
    pub(super) fn render_trpc_playground_tab(
        &mut self,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let sidebar_w = self.trpc_pg_sidebar_w;
        let is_dragging = self.trpc_pg_sidebar_drag.is_some();

        let sidebar_header = self.render_pg_sidebar_header(cx);
        let proc_list = self.render_pg_proc_list(cx);
        let add_row = self.render_pg_add_row(cx);
        let middle = self.render_pg_middle(cx);
        let right = self.render_pg_right(cx);

        div()
            .id("trpc-playground")
            .size_full()
            .flex()
            .text_size(px(text::BODY))
            // Left: procedures aside
            .child(
                div()
                    .w(px(sidebar_w))
                    .h_full()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .bg(c.bg_secondary)
                    .border_r_1()
                    .border_color(c.border)
                    .child(sidebar_header)
                    .child(proc_list)
                    .child(add_row),
            )
            .child(
                resize_handle(
                    "trpc-pg-sidebar-handle",
                    "Resize procedures",
                    Axis::Horizontal,
                    is_dragging,
                    cx,
                )
                .h_full()
                .tooltip(tooltip_text("Drag to resize"))
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        this.trpc_pg_sidebar_drag = Some((f32::from(event.position.x), sidebar_w));
                        cx.notify();
                    }),
                ),
            )
            .child(middle)
            .child(right)
            .when(is_dragging, |el| {
                el.child(
                    deferred(
                        div()
                            .id("trpc-pg-sidebar-drag-overlay")
                            .absolute()
                            .inset_0()
                            .cursor_col_resize()
                            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                                if let Some((start_x, start_w)) = this.trpc_pg_sidebar_drag {
                                    let new_w = (start_w + f32::from(event.position.x) - start_x)
                                        .clamp(160.0, 400.0);
                                    this.trpc_pg_sidebar_w = new_w;
                                    cx.notify();
                                }
                            }))
                            .on_mouse_up(
                                gpui::MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.trpc_pg_sidebar_drag = None;
                                    cx.notify();
                                }),
                            ),
                    )
                    .with_priority(5),
                )
            })
            .into_any_element()
    }

    pub(super) fn render_pg_sidebar_header(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let q = self.trpc_pg_search_input.read(cx).value().to_lowercase();
        let count = self
            .trpc_pg_procedures
            .iter()
            .filter(|p| q.is_empty() || p.name.to_lowercase().contains(&q))
            .count();
        let loading = self.trpc_pg_schema_loading;
        let schema_error = self.trpc_pg_schema_error.clone();
        let show_import_url = self.trpc_pg_show_import_url;
        let idle_tone = |on: bool| if on { c.text_secondary } else { c.text_muted };

        div()
            .flex_none()
            .flex()
            .flex_col()
            // Title row
            .child(
                div()
                    .h(px(sizes::TAB_STRIP))
                    .pl(px(12.0))
                    .pr(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c.text_primary)
                            .child("Procedures"),
                    )
                    .child(count_chip(count.to_string(), Some(c.accent), cx))
                    .child(
                        button(
                            "trpc-fetch-schema",
                            "Fetch procedures from the server",
                            ButtonKind::Ghost,
                            cx,
                        )
                        .ml_auto()
                        .h(px(sizes::INPUT_XS))
                        .px(px(8.0))
                        .when(loading, |el| el.cursor_default().text_color(c.text_muted))
                        .child(icon(ICON_REFRESH, ICON_SM, idle_tone(!loading)))
                        .child(if loading { "Fetching..." } else { "Fetch" })
                        .tooltip(tooltip_text("Fetch procedures from the server"))
                        .when(!loading, |el| {
                            el.on_click(cx.listener(|this, _, _, cx| this.fetch_trpc_schema(cx)))
                        }),
                    )
                    .child(
                        icon_btn("trpc-import-file", "Import schema file", ICON_FILE, cx)
                            .tooltip(tooltip_text("Import schema file"))
                            .on_click(cx.listener(|this, _, _, cx| this.import_trpc_from_file(cx))),
                    )
                    .child(
                        icon_btn(
                            "trpc-import-url-toggle",
                            "Import schema from URL",
                            ICON_GLOBE,
                            cx,
                        )
                        .tooltip(tooltip_text("Import schema from URL"))
                        .aria_expanded(show_import_url)
                        .when(show_import_url, |el| el.bg(c.accent.opacity(0.1)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.trpc_pg_show_import_url = !this.trpc_pg_show_import_url;
                            cx.notify();
                        })),
                    ),
            )
            // URL import row
            .when(show_import_url, |el| {
                el.child(
                    div()
                        .px(px(8.0))
                        .pb(px(8.0))
                        .flex()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            input_group(div(), "trpc-pg-import-url", "Schema URL")
                                .flex_1()
                                .min_w_0()
                                .child(
                                    Input::new(&self.trpc_pg_import_url_input)
                                        .with_size(gpui_component::Size::Small)
                                        // Inputs set their own 14px text; match the rows.
                                        .text_size(px(text::BODY)),
                                ),
                        )
                        .child(
                            button("trpc-import-url-btn", "Import", ButtonKind::Primary, cx)
                                .px(px(10.0))
                                .when(loading, |el| el.opacity(0.5).cursor_default())
                                .when(!loading, |el| {
                                    el.on_click(
                                        cx.listener(|this, _, _, cx| this.import_trpc_from_url(cx)),
                                    )
                                })
                                .child(if loading { "Importing..." } else { "Import" }),
                        ),
                )
            })
            // Search row
            .child(
                input_group(div(), "trpc-pg-search", "Search procedures")
                    .px(px(8.0))
                    .pb(px(8.0))
                    .child(
                        Input::new(&self.trpc_pg_search_input)
                            .prefix(icon(ICON_SEARCH, ICON_SM, c.text_secondary))
                            .with_size(gpui_component::Size::Small)
                            // Inputs set their own 14px text; match the rows.
                            .text_size(px(text::BODY)),
                    ),
            )
            // Error banner
            .when_some(schema_error, |el, err| {
                el.child(
                    div()
                        .mx(px(8.0))
                        .mb(px(8.0))
                        .px(px(10.0))
                        .py(px(6.0))
                        .text_size(px(text::META))
                        .text_color(c.error)
                        .bg(c.error.opacity(0.08))
                        .border_1()
                        .border_color(c.error.opacity(0.25))
                        .child(self.text(PG_SCHEMA_ERROR, 0, err, cx)),
                )
            })
            .into_any_element()
    }
}
