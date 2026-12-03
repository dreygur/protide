//! GraphQL query and variables tab rendering for RequestPanel

use crate::components::code_editor;
use crate::components::ui_kit::{field, sub_strip};
use gpui::{
    AppContext, Context, Div, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px,
};

use super::super::request_types::EditTarget;
use super::RequestPanel;
use crate::theme::{self, text};
use protide_core::execution::ws::WebSocketExecutor;

/// The 32px head of a pane: `title` in 600 and a muted `hint` after it.
pub(super) fn pane_head(title: &'static str, hint: &'static str, cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    sub_strip(cx)
        .px(px(12.0))
        .gap(px(10.0))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.text_primary)
                .child(title),
        )
        .child(
            div()
                .text_size(px(text::META))
                .text_color(c.text_secondary)
                .child(hint),
        )
}

/// The kit field frame around a panel input (`render_input`), mono, which
/// draws its own text and caret inside it.
pub(super) fn field_frame(focused: bool, cx: &impl AppContext) -> Div {
    field(focused, cx)
        .p_0()
        .overflow_hidden()
        .font_family(theme::MONO_FONT)
}

/// A code editor filling the rest of a tab, flush to its edges.
fn editor_pane(editor: &gpui::Entity<gpui_component::input::InputState>) -> Div {
    div()
        .flex_1()
        .min_h(px(150.0))
        .w_full()
        .overflow_hidden()
        .child(code_editor(editor))
}

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_graphql_query_tab(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme::current(cx).colors;

        div()
            .id("graphql-query-tab")
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.edit_focus)
            .child(pane_head(
                "GraphQL Query",
                "Write your query, mutation, or subscription",
                cx,
            ))
            .child(
                div()
                    .flex_none()
                    .h(px(44.0))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .border_b_1()
                    .border_color(c.border)
                    .child(
                        div()
                            .text_size(px(text::META))
                            .text_color(c.text_secondary)
                            .child("Operation"),
                    )
                    .child({
                        let focused = self.active_edit == Some(EditTarget::GqlOperation);
                        field_frame(focused, cx)
                            .w(px(220.0))
                            .child(self.render_input(
                                EditTarget::GqlOperation,
                                "optional: operation to run",
                                cx,
                            ))
                    }),
            )
            .child(editor_pane(&self.graphql_query_editor))
            .into_any_element()
    }

    pub(super) fn render_graphql_variables_tab(
        &mut self,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        div()
            .id("graphql-variables-tab")
            .size_full()
            .flex()
            .flex_col()
            .child(pane_head(
                "Variables",
                "JSON object with query variables",
                cx,
            ))
            .child(editor_pane(&self.graphql_variables_editor))
            .into_any_element()
    }
}
