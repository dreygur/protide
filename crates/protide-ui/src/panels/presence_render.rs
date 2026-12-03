use gpui::{FontWeight, ParentElement, SharedString, Styled, div, prelude::*, px};

use crate::components::icons::{ICON_SM, ICON_TEAM, icon};
use crate::components::ui_kit::status_dot;
use crate::theme::{self, MONO_FONT, text};

use super::presence::PresenceManager;

/// Height of a title bar avatar and of the name badge.
const AVATAR: f32 = 22.0;

impl PresenceManager {
    /// Render the presence bar: peer avatars + pairing code badge.
    /// Used in the title bar area of main_window.
    pub fn render_presence_bar(&self, theme: &theme::Theme) -> gpui::AnyElement {
        let c = &theme.colors;
        let count = self.peers.len();

        div()
            .h_full()
            .px(px(12.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            // Network status indicator
            .child(status_dot(
                6.0,
                if self.enabled {
                    c.sync_active
                } else {
                    c.text_muted
                },
                true,
            ))
            // Peer avatars, alternating the two avatar colours
            .when(count > 0, |el| {
                el.child(div().flex().gap(px(2.0)).children(
                    self.peers.iter().take(3).enumerate().map(|(i, peer)| {
                        let (bg, fg) = if i % 2 == 0 {
                            (c.avatar_a_bg, c.avatar_a_fg)
                        } else {
                            (c.avatar_b_bg, c.avatar_b_fg)
                        };
                        div()
                            .size(px(AVATAR))
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(bg)
                            .text_size(px(text::META))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(fg)
                            .child(peer.initials())
                    }),
                ))
            })
            // "+N more" badge if more than 3 peers
            .when(count > 3, |el| {
                el.child(
                    div()
                        .h(px(20.0))
                        .px(px(4.0))
                        .flex()
                        .items_center()
                        .bg(c.bg_chip)
                        .border_1()
                        .border_color(c.border_control)
                        .text_size(px(text::HINT))
                        .text_color(c.text_soft)
                        .child(format!("+{}", count - 3)),
                )
            })
            .child(self.render_name_badge(theme))
            .into_any_element()
    }

    /// Render this node's name badge. The pairing code is a secret, so it
    /// only appears inside the pairing flyout.
    pub(super) fn render_name_badge(&self, theme: &theme::Theme) -> gpui::AnyElement {
        let c = &theme.colors;
        let accent = c.team_accent;
        let name = self.display_name.clone();
        let has_name = !name.is_empty();

        div()
            .h(px(AVATAR))
            .px(px(6.0))
            .flex()
            .items_center()
            .gap(px(4.0))
            .border_1()
            .when(self.show_pairing, |el| {
                el.bg(accent.opacity(0.15)).border_color(accent)
            })
            .when(!self.show_pairing, |el| {
                el.bg(c.bg_chip).border_color(accent.opacity(0.35))
            })
            .hover(|s| s.border_color(accent))
            .child(icon(ICON_TEAM, ICON_SM, accent))
            .child(
                div()
                    .font_family(MONO_FONT)
                    .text_size(px(text::META))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(if has_name && self.enabled {
                        accent
                    } else {
                        c.text_muted
                    })
                    .child(if !self.enabled {
                        SharedString::from("OFF")
                    } else if has_name {
                        name
                    } else {
                        SharedString::from("PAIR")
                    }),
            )
            .into_any_element()
    }
}
