use super::*;
use crate::components::icons::{ICON_ARROW_RIGHT, ICON_SM, icon};
use crate::components::selection::{selectable, selection_root, surface_of};
use crate::components::ui_kit::{
    ButtonKind, button, danger_remove_btn, dock_toolbar, input_field, status_dot, tooltip_text,
};
use crate::theme::{MONO_FONT, text};
use gpui::{Context, FontWeight, IntoElement, ParentElement, Render, Styled, Window, div, px};
use protide_core::mock_server::MockRoute;

/// Text sites, each keyed by row through `surface_of`.
pub(super) const STATUS: u8 = 0;
const METHOD: u8 = 1;
const PATH: u8 = 2;

impl MockServerPanel {
    /// The toolbar: the server's state, the port while stopped, Start or Stop.
    fn render_toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let is_running = self.server.is_running();
        let (status_text, status_color) = match (self.server.base_url(), &self.start_error) {
            (Some(url), _) => (url, c.text_secondary),
            (None, Some(err)) => (err.clone(), c.error),
            (None, None) => ("Not running".to_string(), c.text_secondary),
        };
        let dot = if is_running { c.success } else { c.text_muted };
        let (label, tone) = if is_running {
            ("Stop", c.error)
        } else {
            ("Start", c.accent)
        };
        dock_toolbar("Mock Server", cx)
            .child(div().w(px(1.0)).h(px(14.0)).bg(c.border_control))
            .child(status_dot(8.0, dot, true))
            .child(
                div()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .font_family(MONO_FONT)
                    .text_size(px(text::META))
                    .text_color(status_color)
                    .child(selectable(
                        &self.selection,
                        surface_of(STATUS, 0),
                        status_text,
                        cx,
                    )),
            )
            .child(div().flex_1())
            .when(!is_running, |el| {
                el.child(
                    div()
                        .text_size(px(text::META))
                        .text_color(c.text_secondary)
                        .child("Port:"),
                )
                .child(
                    input_field(&self.port_input, "Port")
                        .w(px(70.0))
                        .font_family(MONO_FONT),
                )
            })
            .child(
                button("toggle-server", label, ButtonKind::Outline(Some(tone)), cx)
                    .h(px(24.0))
                    .child(label)
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_server(cx))),
            )
    }

    /// Route `i`: method, path, status (or proxy target) badge, remove.
    fn render_route(
        &self,
        i: usize,
        route: &MockRoute,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let theme = theme::current(cx);
        let c = &theme.colors;
        let text = |site: u8, value: &str, cx: &mut Context<Self>| {
            selectable(&self.selection, surface_of(site, i), value.to_string(), cx)
        };
        let (badge_bg, badge) = match route.proxy_target.as_deref().filter(|_| route.is_proxy()) {
            Some(target) => (
                c.accent,
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(icon(ICON_ARROW_RIGHT, ICON_SM, c.bg_primary))
                    .child(target.to_string()),
            ),
            None => (
                theme.status_color(route.response.status),
                div().child(route.response.status.to_string()),
            ),
        };
        div()
            .id(("route", i))
            .flex_none()
            .h(px(30.0))
            .pl(px(8.0))
            .pr(px(4.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .bg(c.bg_secondary)
            .border_1()
            .border_color(c.border)
            .whitespace_nowrap()
            .font_family(MONO_FONT)
            .child(
                div()
                    .min_w(px(52.0))
                    .text_size(px(text::META))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.method_color(route.method.as_str()))
                    .child(text(METHOD, route.method.as_str(), cx)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .text_color(c.text_primary)
                    .child(text(PATH, &route.path, cx)),
            )
            .child(
                badge
                    .flex_none()
                    .px(px(6.0))
                    .py(px(1.0))
                    .bg(badge_bg)
                    .text_size(px(text::META))
                    .text_color(c.bg_primary),
            )
            .child(
                danger_remove_btn(("delete", i), "Remove route", cx)
                    .size(px(22.0))
                    .tooltip(tooltip_text("Remove route"))
                    .on_click(cx.listener(move |this, _, _, cx| this.remove_route(i, cx))),
            )
    }
}

impl Render for MockServerPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let routes = self.server.routes();

        selection_root(&self.selection, cx)
            .id("mock-server-panel")
            .size_full()
            .flex()
            .flex_col()
            .bg(c.bg_dock)
            .text_size(px(text::BODY))
            .child(self.render_toolbar(cx))
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex()
                    .child(
                        div()
                            .id("routes-list")
                            .flex_1()
                            .h_full()
                            .min_w(px(0.0))
                            .overflow_scroll()
                            .track_scroll(&self.routes_scroll)
                            .child(
                                div()
                                    .p(px(12.0))
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .when(routes.is_empty(), |el| {
                                        el.child(
                                            div()
                                                .text_color(c.text_muted)
                                                .child("No routes configured"),
                                        )
                                    })
                                    .children(
                                        routes
                                            .iter()
                                            .enumerate()
                                            .map(|(i, route)| self.render_route(i, route, cx))
                                            .collect::<Vec<_>>(),
                                    ),
                            ),
                    )
                    .child(self.render_add_form(cx)),
            )
    }
}
