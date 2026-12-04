//! What a WebSocket message card shows in its header.

use crate::components::icons::{ICON_ARROW_LEFT, ICON_ARROW_RIGHT};
use crate::components::message_log::{HeaderItem, LogEntry, Tint, direction_label, meta_label};
use protide_core::execution::ws::{WsDirection, WsMessage};

impl LogEntry for WsMessage {
    const EMPTY: &'static str = "No messages yet. Connect to start.";
    const NO_MATCH: &'static str = "No messages match the filter.";

    fn body(&self) -> &str {
        &self.content
    }

    fn header(&self) -> Vec<HeaderItem> {
        let (arrow, label, tint): (_, _, Tint) = match self.direction {
            WsDirection::Sent => (ICON_ARROW_RIGHT, "Sent", |c| c.accent),
            WsDirection::Received => (ICON_ARROW_LEFT, "Received", |c| c.accent),
        };
        vec![
            direction_label(arrow, tint, label.to_string(), tint),
            meta_label(self.timestamp.format("%H:%M:%S").to_string()),
        ]
    }

    fn card_tint(&self) -> Option<Tint> {
        match self.direction {
            WsDirection::Sent => Some(|c| c.accent),
            WsDirection::Received => None,
        }
    }

    /// A message matches when its text holds the filter, case ignored.
    fn matches(&self, filter: &str) -> bool {
        let needle = filter.trim().to_lowercase();
        needle.is_empty() || self.content.to_lowercase().contains(&needle)
    }
}
