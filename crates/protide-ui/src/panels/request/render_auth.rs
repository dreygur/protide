//! Auth tab rendering for RequestPanel: the 32px auth type strip over the
//! card of the chosen type.

use gpui::{Context, IntoElement, ParentElement, SharedString, Styled, div, prelude::*, px};

use super::super::request_types::{AuthType, EditTarget};
use super::RequestPanel;
use super::render_kv_input::AUTH_FRAME;
use crate::components::ui_kit::{sub_strip, tab_item, tab_row};
use crate::theme::{self, text};

/// Auth fields grow with the card but stop at this width.
const AUTH_FIELD_MAX_W: f32 = 400.0;
/// Auth fields cut idle text at this many characters.
const AUTH_FIELD_CHARS: usize = 50;

const AUTH_TYPES: [(AuthType, &str); 4] = [
    (AuthType::None, "None"),
    (AuthType::Bearer, "Bearer"),
    (AuthType::Basic, "Basic"),
    (AuthType::ApiKey, "API Key"),
];

impl RequestPanel {
    pub(super) fn render_auth_tab(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let auth_type = self.auth_type;
        div()
            .w_full()
            .flex()
            .flex_col()
            .track_focus(&self.edit_focus)
            .child(
                sub_strip(cx)
                    .px(px(4.0))
                    .child(
                        tab_row("auth-types", "Auth type").children(AUTH_TYPES.iter().map(
                            |&(at, label)| {
                                tab_item(
                                    SharedString::from(format!("auth-type-{at:?}")),
                                    label,
                                    at == auth_type,
                                    cx,
                                )
                                .px(px(14.0))
                                .on_click(
                                    cx.listener(move |this, _, _, cx| this.set_auth_type(at, cx)),
                                )
                            },
                        )),
                    ),
            )
            .child(
                div()
                    .p(px(12.0))
                    .child(self.render_auth_content(auth_type, cx)),
            )
            .into_any_element()
    }

    /// An auth field under its 11px uppercase `label`, bound to `target`.
    /// `masked` draws the text as dots (passwords, key values).
    pub(super) fn render_auth_field(
        &mut self,
        label: &'static str,
        id: &str,
        target: EditTarget,
        placeholder: &'static str,
        masked: bool,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let c = theme::current(cx).colors;
        let text = self.get_edit_text(target);
        let shown = if masked {
            "●".repeat(text.chars().count())
        } else {
            text.to_string()
        };
        let editing = self.active_edit == Some(target);
        let selection = if editing {
            self.edit_selection.clone()
        } else {
            0..0
        };
        div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .text_size(px(text::META))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(c.text_secondary)
                    .child(label),
            )
            .child(
                self.render_edit_box(
                    id.to_string(),
                    target,
                    &shown,
                    placeholder,
                    editing,
                    selection,
                    AUTH_FRAME,
                    Some(AUTH_FIELD_CHARS),
                    cx,
                )
                .w_full()
                .max_w(px(AUTH_FIELD_MAX_W)),
            )
    }
}
