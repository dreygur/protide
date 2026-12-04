//! The URL row's menus: mode, method (with a custom method field) and More.

use gpui::{
    AnyElement, Context, FontWeight, KeyDownEvent, MouseButton, ParentElement, SharedString,
    Styled, Window, div, prelude::*, px,
};

use super::super::request_types::{HttpMethod, RequestMode};
use super::RequestPanel;
use super::render_url_bar::{MENU_GAP, mode_label};
use crate::components::icons::{ICON_ARROW_DOWN, ICON_CODE, ICON_MD, icon};
use crate::components::ui_kit::{
    listbox_option, menu_item, menu_popup, menu_separator, menu_surface,
};
use crate::theme::{self, MONO_FONT, sizes, text};
use protide_core::execution::ws::WebSocketExecutor;

/// Top of a menu opened under a 32px URL row control.
const MENU_TOP: f32 = sizes::INPUT_MD + MENU_GAP;

const MODES: [RequestMode; 6] = [
    RequestMode::Http,
    RequestMode::GraphQL,
    RequestMode::WebSocket,
    RequestMode::SocketIo,
    RequestMode::Grpc,
    RequestMode::Trpc,
];

impl<E: WebSocketExecutor> RequestPanel<E> {
    /// `menu` opened under its URL row control; any outside mouse down closes it.
    fn url_menu(
        &self,
        window: &Window,
        menu: impl IntoElement,
        cx: &Context<Self>,
    ) -> [AnyElement; 2] {
        let entity = cx.entity();
        menu_popup(window, menu, move |_, cx| {
            entity.update(cx, |this, cx| {
                this.close_url_menus();
                cx.notify();
            })
        })
    }

    pub(super) fn render_mode_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> [AnyElement; 2] {
        let c = theme::current(cx).colors;
        let menu = menu_surface(cx)
            .id("mode-dropdown-overlay")
            .absolute()
            .top(px(MENU_TOP))
            .left_0()
            .w(px(140.0))
            .children(MODES.iter().map(|&mode| {
                listbox_option(
                    SharedString::from(format!("mode-{:?}", mode)),
                    mode == self.request_mode,
                    c.accent,
                    cx,
                )
                .debug_selector(move || format!("mode-{:?}", mode))
                .text_size(px(text::EMPHASIS))
                .child(mode_label(mode))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_request_mode(mode, cx);
                    this.mode_dropdown_open = false;
                    cx.notify();
                }))
            }));
        self.url_menu(window, menu, cx)
    }

    pub(super) fn render_method_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> [AnyElement; 2] {
        let theme = theme::current(cx);
        let c = &theme.colors;
        let custom_focused = self.custom_method_focus.is_focused(window);
        let custom = &self.custom_method_input;
        let menu = menu_surface(cx)
            .id("method-dropdown-overlay")
            .absolute()
            .top(px(MENU_TOP))
            .left_0()
            .min_w(px(160.0))
            .children(HttpMethod::all().iter().map(|m| {
                let m = m.clone();
                let color = theme.method_color(m.as_str());
                listbox_option(
                    SharedString::from(format!("method-{}", m.as_str())),
                    m == self.method,
                    color,
                    cx,
                )
                .child(
                    div()
                        .font_family(MONO_FONT)
                        .font_weight(FontWeight::BOLD)
                        .text_color(color)
                        .child(m.as_str().to_string()),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_method(m.clone(), cx);
                }))
            }))
            .child(menu_separator(cx))
            .child(
                div()
                    .id("custom-method-input")
                    .debug_selector(|| "custom-method-input".to_string())
                    .m(px(4.0))
                    .h(px(sizes::INPUT_SM))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .bg(c.bg_primary)
                    .border_1()
                    .border_color(if custom_focused {
                        c.accent
                    } else {
                        c.border_control
                    })
                    .font_family(MONO_FONT)
                    .text_size(px(text::BODY))
                    .font_weight(FontWeight::BOLD)
                    .text_color(if custom.is_empty() {
                        c.text_muted
                    } else {
                        c.text_primary
                    })
                    .cursor_text()
                    .track_focus(&self.custom_method_focus)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            window.focus(&this.custom_method_focus, cx);
                            cx.notify();
                        }),
                    )
                    .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                        this.handle_custom_method_key(event, cx);
                    }))
                    .child(if custom.is_empty() {
                        "Custom method...".to_string()
                    } else {
                        custom.clone()
                    }),
            );
        self.url_menu(window, menu, cx)
    }

    fn handle_custom_method_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "enter" => {
                let val = self.custom_method_input.trim().to_uppercase();
                if val.is_empty() {
                    self.method_dropdown_open = false;
                } else {
                    self.select_method(HttpMethod::Custom(val), cx);
                }
            }
            "backspace" => {
                self.custom_method_input.pop();
            }
            k if k.chars().count() == 1
                && !event.keystroke.modifiers.control
                && !event.keystroke.modifiers.platform =>
            {
                self.custom_method_input.push_str(&k.to_uppercase());
            }
            _ => return,
        }
        cx.notify();
    }

    pub(super) fn render_more_menu(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> [AnyElement; 2] {
        let c = theme::current(cx).colors;
        // Code generates an HTTP call, which a live connection or gRPC is not.
        let offers_code = !matches!(
            self.request_mode,
            RequestMode::WebSocket | RequestMode::SocketIo | RequestMode::Grpc
        );
        let menu = menu_surface(cx)
            .id("more-menu")
            .absolute()
            .top(px(MENU_TOP))
            .right_0()
            .w(px(160.0))
            .when(offers_code, |menu| {
                menu.child(
                    menu_item("more-code", cx)
                        .debug_selector(|| "more-code".to_string())
                        .child(icon(ICON_CODE, ICON_MD, c.text_soft))
                        .child("Code")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.more_menu_open = false;
                            this.generate_code(this.codegen_language, window, cx);
                        })),
                )
            })
            .child(
                menu_item("more-import", cx)
                    .debug_selector(|| "more-import".to_string())
                    .child(icon(ICON_ARROW_DOWN, ICON_MD, c.text_soft))
                    .child("Import")
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.more_menu_open = false;
                        this.open_import_modal(window, cx);
                    })),
            );
        self.url_menu(window, menu, cx)
    }
}
