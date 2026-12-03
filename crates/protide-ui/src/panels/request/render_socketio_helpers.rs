//! Socket.IO helpers: the status bar and what an event card's header shows.

use gpui::{Hsla, ParentElement, SharedString, Styled, div, prelude::*, px};

use super::super::request_types::SioConnectionState;
use crate::components::icons::{ICON_ARROW_LEFT, ICON_ARROW_RIGHT, ICON_MD, ICON_PLAY, icon};
use crate::components::message_log::{HeaderItem, LogEntry, Tint, direction_label, meta_label};
use crate::theme::Theme;
use protide_core::execution::sio::{SioDirection, SioEvent};

pub(super) fn sio_section_label(theme: &crate::theme::Theme, text: &'static str) -> gpui::Div {
    div()
        .text_size(px(10.0))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme.colors.text_muted)
        .child(text)
}

/// Small action button next to an input; muted and inert looking when disabled.
pub(super) fn sio_action_button(
    theme: &crate::theme::Theme,
    id: &'static str,
    label: &'static str,
    enabled: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px(px(10.0))
        .py(px(5.0))
        .text_size(px(11.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .cursor_pointer()
        .when(enabled, |el| {
            el.bg(theme.colors.accent.opacity(0.15))
                .text_color(theme.colors.accent)
                .hover(|s| s.bg(theme.colors.accent.opacity(0.25)))
        })
        .when(!enabled, |el| {
            el.bg(theme.colors.text_muted.opacity(0.1))
                .text_color(theme.colors.text_muted)
                .cursor(gpui::CursorStyle::Arrow)
        })
        .child(label)
}

/// A room or namespace chip; `active` marks the selected one.
pub(super) fn sio_chip(
    theme: &crate::theme::Theme,
    id: SharedString,
    label: &str,
    active: bool,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(4.0))
        .px(px(8.0))
        .py(px(2.0))
        .bg(theme.colors.accent.opacity(if active { 0.3 } else { 0.1 }))
        .child(
            div()
                .text_size(px(11.0))
                .text_color(theme.colors.accent)
                .child(label.to_string()),
        )
}

pub(super) fn sio_chip_remove(
    theme: &crate::theme::Theme,
    id: SharedString,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .text_size(px(10.0))
        .text_color(theme.colors.text_muted)
        .cursor_pointer()
        .hover(|s| s.text_color(theme.colors.error))
        .child("✕")
}

pub(super) fn render_sio_status_bar(
    theme: &crate::theme::Theme,
    sio_state: SioConnectionState,
    is_connected: bool,
    is_connecting: bool,
) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(4.0))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    div()
                        .size(px(20.0))
                        .bg(if is_connected {
                            theme.colors.method_get.opacity(0.15)
                        } else {
                            theme.colors.text_muted.opacity(0.15)
                        })
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(
                            ICON_PLAY,
                            ICON_MD,
                            if is_connected {
                                theme.colors.method_get
                            } else {
                                theme.colors.text_muted
                            },
                        )),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.colors.text_primary)
                        .child("Socket.IO"),
                )
                .child(
                    div()
                        .px(px(8.0))
                        .py(px(2.0))
                        .bg(if is_connected {
                            theme.colors.method_get.opacity(0.15)
                        } else if is_connecting {
                            theme.colors.accent.opacity(0.15)
                        } else {
                            theme.colors.text_muted.opacity(0.15)
                        })
                        .text_size(px(10.0))
                        .text_color(if is_connected {
                            theme.colors.method_get
                        } else if is_connecting {
                            theme.colors.accent
                        } else {
                            theme.colors.text_muted
                        })
                        .child(match sio_state {
                            SioConnectionState::Connected => "Connected",
                            SioConnectionState::Connecting => "Connecting...",
                            SioConnectionState::Disconnected => "Disconnected",
                        }),
                ),
        )
}

impl LogEntry for SioEvent {
    fn body(&self) -> &str {
        &self.payload
    }

    fn header(&self) -> Vec<HeaderItem> {
        let (arrow, arrow_tint): (_, Tint) = match self.direction {
            SioDirection::Sent => (ICON_ARROW_RIGHT, |c| c.accent),
            SioDirection::Received => (ICON_ARROW_LEFT, |c| c.method_get),
        };
        let text_tint: Tint = match (self.direction, self.is_ack) {
            (SioDirection::Received, true) => |c| c.method_post,
            _ => arrow_tint,
        };
        let ack_label = self
            .ack_id
            .map(|id| format!(" ack#{}", id))
            .unwrap_or_default();
        vec![
            direction_label(
                arrow,
                arrow_tint,
                format!("{}{}", self.event_name, ack_label),
                text_tint,
            ),
            meta_label(self.timestamp.format("%H:%M:%S").to_string()),
            meta_label(format!("ns:{}", self.namespace)),
        ]
    }

    fn card_bg(&self, theme: &Theme) -> Hsla {
        match (self.direction, self.is_ack) {
            (SioDirection::Sent, _) => theme.colors.accent.opacity(0.08),
            (SioDirection::Received, true) => theme.colors.method_post.opacity(0.08),
            (SioDirection::Received, false) => theme.colors.bg_secondary,
        }
    }

    fn matches(&self, filter: &str) -> bool {
        SioEvent::matches(self, filter)
    }
}
