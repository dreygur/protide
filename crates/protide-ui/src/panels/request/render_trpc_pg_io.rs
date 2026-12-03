//! tRPC Playground: the Parameters pane and the Response pane

use super::RequestPanel;
use super::render_trpc_pg_row::{kind_badge, kind_letter};
use super::select::{PG_ELAPSED, PG_KIND, PG_NAME, PG_STATUS};
use crate::components::icons::{ICON_COPY, ICON_LOADER, ICON_PLAY, ICON_SM, icon};
use crate::components::ui_kit::{ButtonKind, button, tooltip_text};
use crate::components::{code_editor, read_only_input};
use crate::theme::{self, MONO_FONT, sizes, text};
use gpui::{
    AppContext, Context, Div, FontWeight, IntoElement, ParentElement, Styled, div, prelude::*, px,
};
use protide_core::execution::ws::WebSocketExecutor;

/// The 36px head of a playground pane, titled `title`.
fn pane_head(title: &'static str, cx: &impl AppContext) -> Div {
    let c = theme::current(cx).colors;
    div()
        .h(px(sizes::TAB_STRIP))
        .flex_none()
        .w_full()
        .px(px(12.0))
        .flex()
        .items_center()
        .gap(px(8.0))
        .border_b_1()
        .border_color(c.border)
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.text_primary)
                .child(title),
        )
}

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_pg_middle(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let selected = self
            .trpc_pg_selected
            .and_then(|i| self.trpc_pg_procedures.get(i))
            .map(|p| (p.kind, p.name.clone()));

        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .min_w(px(200.0))
            .border_r_1()
            .border_color(c.border)
            .child(
                pane_head("Parameters", cx).when_some(selected, |el, (kind, name)| {
                    el.child(kind_badge(
                        kind,
                        self.text(PG_KIND, 0, kind_letter(kind), cx),
                        cx,
                    ))
                    .child(
                        div()
                            .font_family(MONO_FONT)
                            .text_color(c.text_soft)
                            .child(self.text(PG_NAME, 0, name, cx)),
                    )
                }),
            )
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .child(code_editor(&self.trpc_params_editor)),
            )
            .child(self.render_pg_run_bar(cx))
            .into_any_element()
    }

    fn render_pg_run_bar(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let loading = self.trpc_pg_loading;
        let active = self.trpc_pg_selected.is_some() && !loading;

        div()
            .h(px(44.0))
            .flex_none()
            .w_full()
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .border_t_1()
            .border_color(c.border)
            .bg(c.bg_secondary)
            .child(
                button("trpc-pg-run-btn", ButtonKind::Primary, cx)
                    .when(!active, |el| el.opacity(0.4).cursor_default())
                    .when(self.trpc_pg_selected.is_none(), |el| {
                        el.tooltip(tooltip_text("Select a procedure to run"))
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.trpc_pg_selected.is_some() && !this.trpc_pg_loading {
                            this.send_trpc(cx);
                        }
                    }))
                    .child(icon(
                        if loading { ICON_LOADER } else { ICON_PLAY },
                        ICON_SM,
                        c.text_on_accent,
                    ))
                    .child(if loading { "Running..." } else { "Run" }),
            )
            .child(
                div()
                    .ml_auto()
                    .text_size(px(text::META))
                    .text_color(c.text_secondary)
                    .child("tRPC v10"),
            )
    }

    pub(super) fn render_pg_right(&self, cx: &Context<Self>) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let status = self.trpc_pg_status;
        let elapsed = self.trpc_pg_elapsed;
        let is_error = self.trpc_pg_error.is_some();
        let has_result = self.trpc_pg_response.is_some() || is_error;

        let status_color = match status {
            _ if is_error => c.status_client_error,
            Some(s) if s < 300 => c.status_success,
            Some(s) if s < 400 => c.status_redirect,
            Some(s) if s < 500 => c.status_client_error,
            Some(_) => c.status_server_error,
            None => c.text_muted,
        };

        div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .min_w(px(200.0))
            .child(
                pane_head("Response", cx)
                    .pr(px(6.0))
                    .gap(px(10.0))
                    .font_family(MONO_FONT)
                    .when_some(status.filter(|_| has_result), |el, s| {
                        el.child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(status_color)
                                .child(self.text(PG_STATUS, 0, s.to_string(), cx)),
                        )
                    })
                    .when_some(elapsed.filter(|_| has_result), |el, d| {
                        el.child(div().text_color(c.text_secondary).child(self.text(
                            PG_ELAPSED,
                            0,
                            format!("{}ms", d.as_millis()),
                            cx,
                        )))
                    })
                    .when(has_result, |el| {
                        el.child(
                            button("trpc-pg-copy-resp", ButtonKind::Ghost, cx)
                                .ml_auto()
                                .h(px(sizes::INPUT_XS))
                                .px(px(8.0))
                                .tooltip(tooltip_text("Copy response"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let content =
                                        this.trpc_pg_result_viewer.read(cx).value().to_string();
                                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(content));
                                }))
                                .child(icon(ICON_COPY, ICON_SM, c.text_secondary))
                                .child("Copy"),
                        )
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .w_full()
                    .overflow_hidden()
                    .child(read_only_input(&self.trpc_pg_result_viewer)),
            )
            .into_any_element()
    }
}
