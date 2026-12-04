//! Socket.IO helpers: field labels, the namespace and room chips, and what
//! an event card's header shows.

use gpui::{ParentElement, Role, SharedString, Styled, div, prelude::*, px};

use crate::components::icons::{ICON_ARROW_LEFT, ICON_ARROW_RIGHT, ICON_CLOSE, ICON_SM, icon};
use crate::components::message_log::{HeaderItem, LogEntry, Tint, direction_label, meta_label};
use crate::theme::{Theme, space, text};
use protide_core::execution::sio::{SioDirection, SioEvent};

/// Small field label ("Namespace", "Event"); every labelled field uses it.
pub(super) fn sio_section_label(theme: &Theme, text: &'static str) -> gpui::Div {
    div()
        .text_size(px(text::META))
        .text_color(theme.colors.text_secondary)
        .child(text)
}

/// A 24px namespace or room chip named `label`. `selected` is None for a
/// chip that cannot be picked (a list item), else whether it is the picked
/// option.
pub(super) fn sio_chip(
    theme: &Theme,
    id: SharedString,
    label: &str,
    selected: Option<bool>,
) -> gpui::Stateful<gpui::Div> {
    let c = &theme.colors;
    let active = selected == Some(true);
    div()
        .id(id)
        .aria_label(label.to_string())
        .map(|el| match selected {
            Some(on) => el.role(Role::ListBoxOption).aria_selected(on),
            None => el.role(Role::ListItem),
        })
        .h(px(24.0))
        .flex()
        .items_center()
        .gap(px(space::SM))
        .pl(px(space::MD))
        .pr(px(space::XS))
        .text_size(px(text::BODY))
        .border_1()
        .when(active, |el| {
            el.border_color(c.accent)
                .bg(c.accent.opacity(0.1))
                .text_color(c.text_primary)
        })
        .when(!active, |el| {
            el.border_color(c.border_control).text_color(c.text_soft)
        })
        .child(label.to_string())
}

/// The 18px X on a chip that leaves the room or closes the namespace, named `label`.
pub(super) fn sio_chip_remove(
    theme: &Theme,
    id: SharedString,
    label: String,
) -> gpui::Stateful<gpui::Div> {
    let c = &theme.colors;
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .size(px(18.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(c.hover))
        .child(icon(ICON_CLOSE, ICON_SM, c.text_secondary))
}

impl LogEntry for SioEvent {
    const EMPTY: &'static str = "No events yet. Connect to start.";
    const NO_MATCH: &'static str = "No events match the filter.";

    fn body(&self) -> &str {
        &self.payload
    }

    fn header(&self) -> Vec<HeaderItem> {
        let arrow = match self.direction {
            SioDirection::Sent => ICON_ARROW_RIGHT,
            SioDirection::Received => ICON_ARROW_LEFT,
        };
        let text_tint: Tint = match (self.direction, self.is_ack) {
            (SioDirection::Received, true) => |c| c.info,
            _ => |c| c.accent,
        };
        let ack_label = self
            .ack_id
            .map(|id| format!(" ack#{}", id))
            .unwrap_or_default();
        vec![
            direction_label(
                arrow,
                |c| c.accent,
                format!("{}{}", self.event_name, ack_label),
                text_tint,
            ),
            meta_label(self.timestamp.format("%H:%M:%S").to_string()),
            meta_label(format!("ns:{}", self.namespace)),
        ]
    }

    fn card_tint(&self) -> Option<Tint> {
        match (self.direction, self.is_ack) {
            (SioDirection::Sent, _) => Some(|c| c.accent),
            (SioDirection::Received, true) => Some(|c| c.info),
            (SioDirection::Received, false) => None,
        }
    }

    fn matches(&self, filter: &str) -> bool {
        SioEvent::matches(self, filter)
    }
}
