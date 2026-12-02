//! What a WebSocket message card shows in its header.

use gpui::Hsla;

use crate::components::icons::{ICON_ARROW_LEFT, ICON_ARROW_RIGHT};
use crate::components::message_log::{LogEntry, direction_label, meta_label};
use crate::theme::Theme;
use protide_core::execution::ws::{WsDirection, WsMessage};

impl LogEntry for WsMessage {
    fn body(&self) -> &str {
        &self.content
    }

    fn header(&self, theme: &Theme) -> Vec<gpui::AnyElement> {
        let (arrow, label, color) = match self.direction {
            WsDirection::Sent => (ICON_ARROW_RIGHT, "Sent", theme.colors.accent),
            WsDirection::Received => (ICON_ARROW_LEFT, "Received", theme.colors.method_get),
        };
        vec![
            direction_label(arrow, color, label.to_string(), color),
            meta_label(self.timestamp.format("%H:%M:%S").to_string(), theme),
        ]
    }

    fn card_bg(&self, theme: &Theme) -> Hsla {
        match self.direction {
            WsDirection::Sent => theme.colors.accent.opacity(0.08),
            WsDirection::Received => theme.colors.bg_secondary,
        }
    }
}
