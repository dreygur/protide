//! GraphQL schema tab rendering for RequestPanel

use crate::components::ui_kit::counted;
use gpui::{
    Context, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px,
};

use super::super::request_types::EditTarget;
use super::render_graphql_query::field_frame;
use super::select::{GQL_ERROR, GQL_KIND, GQL_NAME};
use super::{GraphqlSchemaState, RequestPanel};
use crate::components::icons::{
    ICON_FILE, ICON_INBOX, ICON_LOADER, ICON_MD, ICON_REFRESH, ICON_SEARCH, ICON_SM, icon,
};
use crate::components::ui_kit::{ButtonKind, button, empty_state};
use crate::theme::{self, MONO_FONT, text};

impl RequestPanel {
    pub(super) fn render_graphql_schema_tab(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let schema = self.graphql_schema.clone();
        let search = self.graphql_schema_search.clone();

        let toolbar = div()
            .flex_none()
            .flex()
            .gap(px(6.0))
            .px(px(12.0))
            .py(px(10.0))
            .child(
                button(
                    "gql-schema-refresh",
                    "Refresh Schema",
                    ButtonKind::Secondary,
                    cx,
                )
                .px(px(10.0))
                .text_color(c.accent)
                .border_color(c.accent.opacity(0.4))
                .on_click(cx.listener(|this, _, _, cx| this.fetch_graphql_schema(cx)))
                .child(icon(ICON_REFRESH, ICON_SM, c.accent))
                .child("Refresh Schema"),
            )
            .child(
                button(
                    "gql-schema-import",
                    "Import File",
                    ButtonKind::Secondary,
                    cx,
                )
                .px(px(10.0))
                .on_click(cx.listener(|this, _, _, cx| this.import_graphql_schema_file(cx)))
                .child(icon(ICON_FILE, ICON_SM, c.text_primary))
                .child("Import File"),
            );

        let centred = || {
            div()
                .w_full()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
        };

        let body: gpui::AnyElement = match &schema {
            GraphqlSchemaState::Idle => empty_state(
                ICON_INBOX,
                "No schema loaded",
                "Use \"Refresh Schema\" to fetch via introspection, \
                 or \"Import File\" to load a .graphql / .json schema.",
                None,
                cx,
            )
            .flex_1()
            .into_any_element(),

            GraphqlSchemaState::Loading => centred()
                .gap(px(8.0))
                .child(icon(ICON_LOADER, ICON_MD, c.accent))
                .child(
                    div()
                        .text_size(px(text::EMPHASIS))
                        .text_color(c.text_secondary)
                        .child("Fetching schema..."),
                )
                .into_any_element(),

            GraphqlSchemaState::Error(msg) => centred()
                .px(px(20.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(4.0))
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c.error)
                                .child("Introspection failed"),
                        )
                        .child(
                            div()
                                .text_size(px(text::META))
                                .font_family(MONO_FONT)
                                .text_color(c.text_secondary)
                                .child(self.text(GQL_ERROR, 0, msg.clone(), cx)),
                        ),
                )
                .into_any_element(),

            GraphqlSchemaState::Loaded(types) => {
                let q = search.to_lowercase();
                let filtered: Vec<_> = types
                    .iter()
                    .filter(|t| q.is_empty() || t.name.to_lowercase().contains(&q))
                    .cloned()
                    .collect();
                let focused = self.active_edit == Some(EditTarget::GqlSchemaSearch);

                div()
                    .w_full()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(
                        div().flex_none().px(px(12.0)).pb(px(8.0)).child(
                            field_frame(focused, cx)
                                .pl(px(8.0))
                                .child(icon(ICON_SEARCH, ICON_SM, c.text_secondary))
                                .child(self.render_input(
                                    EditTarget::GqlSchemaSearch,
                                    "Filter types...",
                                    cx,
                                )),
                        ),
                    )
                    .child(
                        div()
                            .flex_none()
                            .px(px(12.0))
                            .pt(px(2.0))
                            .pb(px(6.0))
                            .text_size(px(text::META))
                            .text_color(c.text_secondary)
                            .child(SharedString::from(counted(filtered.len(), "type"))),
                    )
                    .child(
                        div()
                            .id("gql-schema-type-list")
                            .w_full()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .overflow_scroll()
                            .track_scroll(&self.texts.gql_types_scroll)
                            .children(filtered.iter().enumerate().map(|(i, t)| {
                                let kind_color = match t.kind.as_str() {
                                    "OBJECT" => c.method_post,
                                    "INTERFACE" => c.accent,
                                    "ENUM" => c.method_patch,
                                    "INPUT_OBJECT" | "INPUT" => c.method_put,
                                    "SCALAR" => c.text_muted,
                                    _ => c.text_secondary,
                                };
                                div()
                                    .id(SharedString::from(format!("gql-type-{i}")))
                                    .debug_selector(move || format!("gql-type-{i}"))
                                    .flex_none()
                                    .w_full()
                                    .h(px(26.0))
                                    .px(px(12.0))
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .font_family(MONO_FONT)
                                    .hover(|s| s.bg(c.row_hover))
                                    .child(
                                        div()
                                            .flex_none()
                                            .min_w(px(88.0))
                                            .px(px(5.0))
                                            .py(px(1.0))
                                            .text_size(px(text::META))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(kind_color)
                                            .child(self.text(GQL_KIND, i, t.kind.clone(), cx)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .text_size(px(text::BODY))
                                            .text_color(c.text_primary)
                                            .child(self.text(GQL_NAME, i, t.name.clone(), cx)),
                                    )
                            })),
                    )
                    .into_any_element()
            }
        };

        div()
            .id("graphql-schema-tab")
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.edit_focus)
            .child(toolbar)
            .child(body)
            .into_any_element()
    }
}
