//! The body's right click menu, on the shared context menu (D3): Copy for a
//! selection, otherwise Copy Response and Clear. JSON rows carry their own
//! copy menu, which answers first.

use super::*;
use crate::components::selection::selection_text;
use crate::components::ui_kit::{MenuAction, copy_action, menu_action};

/// What a right click on the body offers, read when it opens.
pub(super) fn body_menu(weak: WeakEntity<ResponsePanel>) -> impl Fn(&gpui::App) -> Vec<MenuAction> {
    move |cx| {
        let Some(panel) = weak.upgrade() else {
            return Vec::new();
        };
        let this = panel.read(cx);
        if let Some(text) = selection_text(this) {
            return vec![copy_action("Copy", text)];
        }
        let Some(response) = &this.response else {
            return Vec::new();
        };
        let body = response.body.clone();
        let weak = weak.clone();
        vec![
            menu_action("Copy Response", Some(ICON_COPY), move |_, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(body.clone()))
            }),
            menu_action("Clear", Some(ICON_CLOSE), move |_, cx| {
                weak.update(cx, |this, cx| {
                    this.response = None;
                    cx.notify();
                })
                .ok();
            }),
        ]
    }
}
