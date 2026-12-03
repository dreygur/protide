//! The URL row: mode and method selects, the URL field, Send, Save and the
//! "..." More menu. The window draws it above the request and response.

use gpui::{
    AnyElement, Context, FontWeight, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, Styled, Window, canvas, div, prelude::*, px,
};

use super::super::request_types::RequestMode;
use super::RequestPanel;
use super::url_metrics::URL_INPUT_PADDING;
use crate::components::ui_kit::{field, select_trigger};
use crate::theme::{self, MONO_FONT, sizes, space};
use protide_core::execution::ws::WebSocketExecutor;

/// Gap between a select and the menu it opens.
pub(super) const MENU_GAP: f32 = 4.0;

/// The label the mode select shows for `mode`.
pub(super) fn mode_label(mode: RequestMode) -> &'static str {
    match mode {
        RequestMode::Http => "HTTP",
        RequestMode::GraphQL => "GraphQL",
        RequestMode::WebSocket => "WebSocket",
        RequestMode::Grpc => "gRPC",
        RequestMode::Trpc => "tRPC",
        RequestMode::SocketIo => "Socket.IO",
    }
}

impl<E: WebSocketExecutor> RequestPanel<E> {
    /// The 56px URL row (contract C1). Its menus are anchored to their
    /// buttons and close on Escape or on any mouse down outside them.
    pub fn render_url_row(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("url-row")
            .flex_none()
            .w_full()
            .h(px(sizes::URL_BAR))
            .px(px(space::XL))
            .flex()
            .items_center()
            .gap(px(space::MD))
            .bg(theme::current(cx).colors.bg_primary)
            .child(self.render_mode_select(window, cx))
            .when(self.request_mode == RequestMode::Http, |el| {
                el.child(self.render_method_select(window, cx))
            })
            .child(self.render_url_field(window, cx))
            .child(self.render_send_button(cx))
            .child(self.render_save_button(cx))
            .child(self.render_more_button(window, cx))
            .into_any_element()
    }

    fn render_mode_select(&mut self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.mode_dropdown_open;
        let width = match self.request_mode {
            RequestMode::WebSocket | RequestMode::SocketIo => 120.0,
            _ => 104.0,
        };
        div()
            .relative()
            .flex_none()
            .child(
                select_trigger("mode-selector", mode_label(self.request_mode), open, cx)
                    .debug_selector(|| "mode-selector".to_string())
                    .w(px(width))
                    .h(px(sizes::INPUT_MD))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_url_menus();
                        this.mode_dropdown_open = true;
                        cx.notify();
                    })),
            )
            .when(open, |el| el.children(self.render_mode_menu(window, cx)))
    }

    fn render_method_select(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let open = self.method_dropdown_open;
        let color = theme::current(cx).method_color(self.method.as_str());
        let label = div()
            .font_family(MONO_FONT)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(color)
            .overflow_hidden()
            .child(self.method.as_str().to_string());
        div()
            .relative()
            .flex_none()
            .child(
                select_trigger("method-selector", label, open, cx)
                    .debug_selector(|| "method-selector".to_string())
                    .min_w(px(92.0))
                    .h(px(sizes::INPUT_MD))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.close_url_menus();
                        this.method_dropdown_open = true;
                        cx.notify();
                    })),
            )
            .when(open, |el| el.children(self.render_method_menu(window, cx)))
    }

    fn render_url_field(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let is_url_focused = self.url_focus.is_focused(window);
        field(is_url_focused, cx)
            .id("url-input")
            .debug_selector(|| "url-input".to_string())
            .flex_1()
            .min_w(px(0.0))
            .h(px(sizes::INPUT_MD))
            .px(px(URL_INPUT_PADDING))
            .overflow_hidden()
            .when(is_url_focused, |el| el.bg(c.bg_primary))
            .cursor_text()
            .track_focus(&self.url_focus)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.skip_blur = true;
                    this.focus_url(window, cx);
                    this.handle_url_mouse_down(event, cx);
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                this.handle_url_mouse_move(event, cx);
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| {
                    this.handle_url_mouse_up(event, cx);
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, _, cx| {
                    this.handle_url_mouse_up(event, cx);
                }),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                this.handle_url_key(event, cx);
            }))
            // Records this field's bounds, so `url_input_left` is where the
            // text starts in window coordinates.
            .child({
                let entity = cx.entity();
                canvas(
                    move |bounds, _, cx| {
                        entity.update(cx, |this, _| {
                            this.url_input_left = f32::from(bounds.origin.x) + URL_INPUT_PADDING;
                            this.url_input_width = f32::from(bounds.size.width);
                            // Record what this frame actually painted, so a
                            // click against it maps to the right character.
                            this.url_render_scroll = this.effective_url_scroll(is_url_focused);
                        });
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full()
            })
            .child(self.render_url_text(is_url_focused, cx))
    }
}
