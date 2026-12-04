use super::*;
use crate::components::ui_kit::{ButtonKind, button, input_field, status_dot};
use crate::theme::{MONO_FONT, text};
use gpui::{
    AnyElement, Context, Div, ElementId, Entity, FontWeight, IntoElement, ParentElement, Stateful,
    Styled, div, prelude::*, px,
};
use gpui_component::input::InputState;
use protide_core::mock_server::HttpMethod;

/// Width of the Add Route form beside the routes.
const FORM_W: f32 = 680.0;

/// A form column that grows by `grow` against its neighbours.
fn column(grow: f32) -> Div {
    let mut column = div().min_w(px(0.0)).flex().flex_col().gap(px(8.0));
    column.style().flex_grow = Some(grow);
    column.style().flex_basis = Some(px(0.0).into());
    column
}

/// A 1px rule between form columns.
fn rule(cx: &Context<MockServerPanel>) -> Div {
    div().w(px(1.0)).bg(theme::current(cx).colors.border)
}

/// A mono text field over `state`.
fn mono_field(state: &Entity<InputState>) -> impl IntoElement + Styled + use<> {
    input_field(state).w_full().font_family(MONO_FONT)
}

/// An outlined accent button filling its column.
fn add_button(
    id: &'static str,
    label: &'static str,
    cx: &Context<MockServerPanel>,
) -> Stateful<Div> {
    let accent = theme::current(cx).colors.accent;
    button(ElementId::from(id), ButtonKind::Outline(Some(accent)), cx)
        .w_full()
        .child(label)
}

/// `label` over `field`, with `extra` (the Record toggle) at the label's right.
fn labelled(
    label: &'static str,
    field: impl IntoElement,
    extra: Option<AnyElement>,
    cx: &Context<MockServerPanel>,
) -> Div {
    let c = theme::current(cx).colors;
    div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(
            div()
                .h(px(18.0))
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(text::HINT))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(c.text_muted)
                        .child(label),
                )
                .children(extra),
        )
        .child(field)
}

impl MockServerPanel {
    /// One chip per method; the selected one tinted in its colour.
    fn render_method_chips(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::current(cx);
        let c = theme.colors.clone();
        div().flex().flex_wrap().gap(px(4.0)).children(
            HttpMethod::all().iter().copied().enumerate().map(|(i, m)| {
                let color = theme.method_color(m.as_str());
                div()
                    .id(("method-btn", i))
                    .h(px(24.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .border_1()
                    .font_family(MONO_FONT)
                    .text_size(px(text::META))
                    .cursor_pointer()
                    .when(self.new_route_method == m, |el| {
                        el.border_color(color.opacity(0.6))
                            .bg(color.opacity(0.12))
                            .text_color(color)
                    })
                    .when(self.new_route_method != m, |el| {
                        el.border_color(c.border_control)
                            .bg(c.bg_tertiary)
                            .text_color(c.text_secondary)
                            .hover(|s| s.text_color(c.text_primary))
                    })
                    .child(m.as_str())
                    .on_click(cx.listener(move |this, _, _, cx| this.set_method(m, cx)))
            }),
        )
    }

    /// The Record toggle: "REC" with a dot while recording.
    fn render_record_toggle(&self, cx: &mut Context<Self>) -> AnyElement {
        let c = theme::current(cx).colors;
        let recording = self.server.is_recording();
        div()
            .id("toggle-record-btn")
            .h(px(18.0))
            .px(px(6.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .border_1()
            .text_size(px(text::BADGE))
            .font_weight(FontWeight::SEMIBOLD)
            .cursor_pointer()
            .when(recording, |el| {
                el.border_color(c.error.opacity(0.5))
                    .bg(c.error.opacity(0.1))
                    .text_color(c.error)
                    .child(status_dot(5.0, c.error, true))
                    .child("REC")
            })
            .when(!recording, |el| {
                el.border_color(c.border_control)
                    .bg(c.bg_tertiary)
                    .text_color(c.text_secondary)
                    .child("Record")
            })
            .on_click(cx.listener(|this, _, _, cx| this.toggle_record_mode(cx)))
            .into_any_element()
    }

    /// The Add Route form: method chips over three columns, a mock route,
    /// a proxy route and the recorder.
    pub(super) fn render_add_form(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let accent = c.accent;
        let import_offered = self.import_offered();
        let inline_label = |label: &'static str| {
            div()
                .text_size(px(text::META))
                .text_color(c.text_secondary)
                .child(label)
        };

        let mock = column(1.25)
            .child(
                div()
                    .h(px(28.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(inline_label("Status:"))
                    .child(
                        input_field(&self.status_input)
                            .w(px(80.0))
                            .font_family(MONO_FONT),
                    )
                    .child(inline_label("Delay ms:"))
                    .child(
                        input_field(&self.delay_input)
                            .w(px(80.0))
                            .font_family(MONO_FONT),
                    ),
            )
            .child(labelled(
                "MOCK PATH",
                mono_field(&self.mock_path_input),
                None,
                cx,
            ))
            .child(labelled(
                "HEADERS",
                mono_field(&self.headers_input).h(px(48.0)),
                None,
                cx,
            ))
            .child(labelled(
                "RESPONSE BODY",
                mono_field(&self.body_input).h(px(72.0)),
                None,
                cx,
            ))
            .child(
                add_button("add-route-btn", "Add Mock Route", cx)
                    .on_click(cx.listener(|this, _, _, cx| this.add_route(cx))),
            );
        let proxy = column(1.0)
            .child(labelled(
                "PROXY PATH",
                mono_field(&self.proxy_path_input),
                None,
                cx,
            ))
            .child(labelled(
                "TARGET URL",
                mono_field(&self.proxy_target_input),
                None,
                cx,
            ))
            .child(
                add_button("add-proxy-btn", "Add Proxy Route", cx)
                    .on_click(cx.listener(|this, _, _, cx| this.add_proxy_route(cx))),
            );
        let toggle = self.render_record_toggle(cx);
        let record = column(1.0)
            .child(labelled(
                "RECORD TARGET",
                mono_field(&self.record_target_input),
                Some(toggle),
                cx,
            ))
            .when(import_offered, |el| {
                el.child(
                    add_button("import-recorded-btn", "Import Recorded Routes", cx)
                        .h(px(26.0))
                        .text_size(px(text::META))
                        .bg(accent.opacity(0.08))
                        .on_click(cx.listener(|this, _, _, cx| this.import_recorded(cx))),
                )
            });

        div()
            .w(px(FORM_W))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .px(px(14.0))
            .py(px(12.0))
            .border_l_1()
            .border_color(c.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(c.text_primary)
                            .child("Add Route"),
                    )
                    .child(self.render_method_chips(cx)),
            )
            .child(
                div()
                    .flex()
                    .gap(px(16.0))
                    .child(mock)
                    .child(rule(cx))
                    .child(proxy)
                    .child(rule(cx))
                    .child(record),
            )
    }
}
