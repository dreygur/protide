use super::*;

use gpui::{ClipboardItem, FontWeight, Stateful, div, prelude::*, px};

use crate::components::icons::{ICON_COPY, ICON_ELLIPSIS, ICON_MD, icon};
use crate::components::ui_kit::{menu_item, menu_popup, menu_separator, menu_surface};
use crate::theme::{self, text};

/// A menu row named `label` that copies `text` and closes the menu.
fn copy_item(
    id: &'static str,
    label: &'static str,
    text: String,
    cx: &mut gpui::Context<ConsolePanel>,
) -> Stateful<gpui::Div> {
    menu_item(id, label, cx)
        .debug_selector(move || id.to_string())
        .on_click(cx.listener(move |this, _, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
            this.context_menu = None;
            cx.notify();
        }))
}

/// A copy row with a 14px icon and a label.
fn labelled_item(
    id: &'static str,
    icon_name: &'static str,
    label: &'static str,
    text: String,
    cx: &mut gpui::Context<ConsolePanel>,
) -> Stateful<gpui::Div> {
    let muted = theme::current(cx).colors.text_secondary;
    copy_item(id, label, text, cx)
        .child(icon(icon_name, ICON_MD, muted))
        .child(label)
}

/// The row menu for `entry`, led by Copy when `selected` holds the
/// selection it opened over. Copy URL keeps what a double click on the URL
/// once did, now that a double click selects a word.
pub(super) fn render_context_menu(
    entry: ConsoleEntry,
    pos: gpui::Point<gpui::Pixels>,
    selected: Option<String>,
    window: &gpui::Window,
    cx: &mut gpui::Context<ConsolePanel>,
) -> [gpui::AnyElement; 2] {
    let c = theme::current(cx).colors;
    let hint = entry.troubleshoot_hint.clone();
    let error_detail = entry.error.is_some().then(|| entry.error_details());

    let menu = gpui::anchored().position(pos).child(
        menu_surface("console-ctx-menu", gpui::Role::Menu, cx)
            .w(px(210.0))
            .when_some(selected, |el, text| {
                el.child(labelled_item(
                    "console-ctx-copy",
                    ICON_COPY,
                    "Copy",
                    text,
                    cx,
                ))
            })
            .child(labelled_item(
                "console-ctx-url",
                ICON_COPY,
                "Copy URL",
                entry.url.clone(),
                cx,
            ))
            .child(labelled_item(
                "console-ctx-curl",
                ICON_COPY,
                "Copy as cURL",
                entry.as_curl(),
                cx,
            ))
            .child(labelled_item(
                "console-ctx-body",
                ICON_ELLIPSIS,
                "Copy Response",
                entry.response_body.clone(),
                cx,
            ))
            .when_some(error_detail, |el, detail| {
                el.child(labelled_item(
                    "console-ctx-err-detail",
                    ICON_COPY,
                    "Copy Error Details",
                    detail,
                    cx,
                ))
            })
            .when_some(hint, |el, hint| {
                el.child(menu_separator(cx)).child(
                    copy_item("console-ctx-troubleshoot", "Troubleshoot", hint, cx)
                        .h_auto()
                        .py(px(6.0))
                        .flex_col()
                        .items_start()
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(c.warning)
                                .child(
                                    div()
                                        .size(px(14.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .bg(c.warning.opacity(0.2))
                                        .text_size(px(text::META))
                                        .child("?"),
                                )
                                .child("Troubleshoot"),
                        )
                        .child(
                            div()
                                .text_size(px(text::META))
                                .text_color(c.text_muted)
                                .child("Click to copy steps to clipboard"),
                        ),
                )
            }),
    );
    let panel = cx.entity().downgrade();
    menu_popup(window, menu, move |_, cx| {
        panel
            .update(cx, |this, cx| {
                this.context_menu = None;
                cx.notify();
            })
            .ok();
    })
}
