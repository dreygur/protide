//! What a WebSocket message card shows in its header.

use gpui::Hsla;

use crate::components::icons::{ICON_ARROW_LEFT, ICON_ARROW_RIGHT};
use crate::components::message_log::{HeaderItem, LogEntry, Tint, direction_label, meta_label};
use crate::theme::Theme;
use protide_core::execution::ws::{WsDirection, WsMessage};

impl LogEntry for WsMessage {
    fn body(&self) -> &str {
        &self.content
    }

    fn header(&self) -> Vec<HeaderItem> {
        let (arrow, label, tint): (_, _, Tint) = match self.direction {
            WsDirection::Sent => (ICON_ARROW_RIGHT, "Sent", |c| c.accent),
            WsDirection::Received => (ICON_ARROW_LEFT, "Received", |c| c.method_get),
        };
        vec![
            direction_label(arrow, tint, label.to_string(), tint),
            meta_label(self.timestamp.format("%H:%M:%S").to_string()),
        ]
    }

    fn card_bg(&self, theme: &Theme) -> Hsla {
        match self.direction {
            WsDirection::Sent => theme.colors.accent.opacity(0.08),
            WsDirection::Received => theme.colors.bg_secondary,
        }
    }
}
