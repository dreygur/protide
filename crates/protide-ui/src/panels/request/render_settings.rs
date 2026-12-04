use gpui::{
    App, Context, Div, IntoElement, MouseButton, ParentElement, SharedString, Styled, div,
    prelude::*, px,
};

use super::RequestPanel;
use crate::components::ui_kit::{checkbox, input_field};
use crate::theme::{self, MONO_FONT, text};
use protide_core::collection_runner::RunSettings;
use protide_core::execution::ws::WebSocketExecutor;

/// Wide enough that the Browser Profile hint stays on one line.
const LABEL_W: f32 = 220.0;

impl<E: WebSocketExecutor> RequestPanel<E> {
    /// The transport settings this tab sets: the timeout in seconds (the
    /// default when the field is not a number) and certificate checking.
    pub fn run_settings(&self, cx: &App) -> RunSettings {
        let default = RunSettings::default();
        let timeout = self.timeout_input.read(cx).value().trim().parse();
        RunSettings {
            timeout_secs: timeout.unwrap_or(default.timeout_secs),
            verify_ssl: self.verify_ssl,
        }
    }
}

/// One settings row: the 220px label (with an optional note under it), the
/// control, and an 11px hint after it.
fn setting_row(
    label: &'static str,
    note: Option<&'static str>,
    control: impl IntoElement,
    hint: impl Into<SharedString>,
    cx: &App,
) -> Div {
    let c = theme::current(cx).colors;
    div()
        .flex()
        .items_center()
        .gap(px(12.0))
        .child(
            div()
                .w(px(LABEL_W))
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(text::EMPHASIS))
                        .text_color(c.text_primary)
                        .child(label),
                )
                .children(note.map(|note| {
                    div()
                        .text_size(px(text::META))
                        .text_color(c.text_muted)
                        .child(note)
                })),
        )
        .child(control)
        .child(
            div()
                .text_size(px(text::META))
                .text_color(c.text_muted)
                .whitespace_nowrap()
                .child(hint.into()),
        )
}

impl<E: WebSocketExecutor> RequestPanel<E> {
    pub(super) fn render_settings_tab(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let verify_ssl = self.verify_ssl;
        let impersonate = self.impersonate_browser;

        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .p(px(16.0))
            .child(setting_row(
                "Request Timeout (s)",
                None,
                input_field(&self.timeout_input)
                    .w(px(100.0))
                    .h(px(30.0))
                    .flex_none()
                    .overflow_hidden()
                    .font_family(MONO_FONT),
                "seconds (0 = no timeout)",
                cx,
            ))
            .child(setting_row(
                "Verify SSL Certificate",
                None,
                checkbox("ssl-toggle", verify_ssl, cx).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.verify_ssl = !this.verify_ssl;
                        cx.notify();
                    }),
                ),
                if verify_ssl {
                    "enabled"
                } else {
                    "disabled - unsafe"
                },
                cx,
            ))
            .child(setting_row(
                "Browser Profile",
                Some("Chrome 131 headers + sec-fetch-*"),
                checkbox("impersonate-toggle", impersonate, cx).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.impersonate_browser = !this.impersonate_browser;
                        cx.notify();
                    }),
                ),
                if impersonate {
                    "enabled: UA + sec-ch-ua + sec-fetch"
                } else {
                    "disabled"
                },
                cx,
            ))
            .into_any_element()
    }
}
