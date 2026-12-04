use super::shortcuts::*;
use super::*;
use crate::components::ui_kit::{
    ButtonKind, KbdStyle, button, dialog_footer, dialog_header, dialog_surface, icon_btn_sized,
    kbd, modal_backdrop, tooltip_text,
};
use crate::theme::{sizes, text};
use gpui::{
    AnyElement, Context, Div, FontWeight, IntoElement, MouseButton, ParentElement, Styled, div,
    img, prelude::*, px, relative,
};

/// Every shortcut the Keyboard Shortcuts dialog lists: group, binding, action.
const SHORTCUTS: &[(&str, &str, &str)] = &[
    (
        "Request",
        SEND_KEYS,
        "Send request, or connect and send a message",
    ),
    ("Request", SAVE_KEYS, "Save request"),
    ("Request", FORMAT_KEYS, "Format JSON in the editor"),
    ("View", SIDEBAR_KEYS, "Toggle sidebar"),
    ("View", MOCK_SERVER_KEYS, "Toggle mock server"),
    ("View", CONSOLE_KEYS, "Toggle console"),
    ("View", DOCS_KEYS, "Toggle API explorer"),
    ("Help", HELP_KEYS, "Show keyboard shortcuts"),
    ("Help", ABOUT_KEYS, "About Protide"),
    ("General", DISMISS_KEYS, "Close dialog / overlay"),
    ("General", QUIT_KEYS, "Quit Protide"),
];

impl MainWindow {
    /// A framed dialog `width` wide titled `title` over a dimmed window. A
    /// click outside it or on its close button runs `close`.
    fn framed_dialog(
        id: &'static str,
        title: &'static str,
        width: f32,
        close: fn(&mut Self),
        cx: &Context<Self>,
    ) -> (Div, Div) {
        let backdrop = modal_backdrop(cx).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                close(this);
                cx.notify();
            }),
        );
        let close_btn = icon_btn_sized(id, "Close", ICON_CLOSE, ICON_SM, cx)
            .tooltip(tooltip_text("Close"))
            .on_click(cx.listener(move |this, _, _, cx| {
                close(this);
                cx.notify();
            }));
        let surface = dialog_surface(width, cx).child(dialog_header(title, close_btn, cx));
        (backdrop, surface)
    }

    pub(super) fn render_help_overlay(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let (backdrop, surface) = Self::framed_dialog(
            "help-close",
            "Keyboard Shortcuts",
            480.0,
            |this| this.show_help = false,
            cx,
        );
        let rows = SHORTCUTS.iter().map(|&(group, keys, desc)| {
            div()
                .py(px(5.0))
                .flex()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(c.border_control.opacity(0.4))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.0))
                        .child(
                            div()
                                .w(px(60.0))
                                .text_size(px(text::HINT))
                                .text_color(c.text_muted)
                                .child(group),
                        )
                        .child(
                            div()
                                .text_size(px(text::BODY))
                                .text_color(c.text_soft)
                                .child(desc),
                        ),
                )
                .child(kbd(keys, KbdStyle::Dialog, cx))
        });
        backdrop.child(
            surface
                .child(
                    div()
                        .px(px(20.0))
                        .py(px(12.0))
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .children(rows),
                )
                .child(
                    dialog_footer(cx)
                        .justify_start()
                        .text_size(px(text::HINT))
                        .text_color(c.text_muted)
                        .child("Press Escape or click outside to close"),
                ),
        )
    }

    pub(super) fn render_about_overlay(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let (backdrop, surface) = Self::framed_dialog(
            "about-close",
            "About",
            360.0,
            |this| this.show_about = false,
            cx,
        );
        // Lines set tight, 1.2 times their size, as the board stacks them.
        let line = |size: f32, color, weight, label: AnyElement| {
            div()
                .text_size(px(size))
                .line_height(relative(1.2))
                .text_color(color)
                .font_weight(weight)
                .child(label)
        };
        backdrop.child(
            surface
                .child(
                    div()
                        .px(px(28.0))
                        .py(px(24.0))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(14.0))
                        .child(img(crate::LOGO_ASSET_PATH).size(px(56.0)))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(4.0))
                                .child(line(
                                    text::ABOUT_TITLE,
                                    c.text_primary,
                                    FontWeight::BOLD,
                                    "Protide".into_any_element(),
                                ))
                                .child(line(
                                    text::META,
                                    c.text_muted,
                                    FontWeight::NORMAL,
                                    format!("Version {}", env!("CARGO_PKG_VERSION"))
                                        .into_any_element(),
                                )),
                        )
                        .child(line(
                            text::BODY,
                            c.text_soft,
                            FontWeight::NORMAL,
                            "Free, open source API testing tool".into_any_element(),
                        ))
                        .child(div().w_full().h(px(1.0)).bg(c.border_control))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(3.0))
                                .child(line(
                                    text::META,
                                    c.text_muted,
                                    FontWeight::NORMAL,
                                    "Developed by".into_any_element(),
                                ))
                                .child(line(
                                    text::EMPHASIS,
                                    c.text_primary,
                                    FontWeight::MEDIUM,
                                    "Rakibul Yeasin".into_any_element(),
                                )),
                        ),
                )
                .child(
                    dialog_footer(cx).child(
                        button("about-ok", "Close", ButtonKind::Primary, cx)
                            .h(px(sizes::DIALOG_BUTTON))
                            .px(px(28.0))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_about = false;
                                cx.notify();
                            }))
                            .child("Close"),
                    ),
                ),
        )
    }
}
