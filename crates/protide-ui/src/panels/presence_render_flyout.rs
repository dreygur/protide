use crate::components::ui_kit::counted;
use gpui::{ClipboardItem, MouseButton, ParentElement, Styled, div, prelude::*, px};

use crate::components::icons::{ICON_COPY, ICON_NETWORK, ICON_SM, icon};
use crate::components::ui_kit::{popover_shadow, status_dot};
use crate::theme::{self, MONO_FONT, text};

use super::presence::PresenceManager;

impl PresenceManager {
    /// Render the pairing flyout panel.
    /// `join_section` is the interactive "Join Peer" block built by the caller
    /// (needs MainWindow context for button handlers and TextInput entity), and
    /// so are `toggle`, the on/off switch for collaboration, `code_text`,
    /// the selectable pairing code, and `folder`, the sync folder section.
    pub fn render_pairing_flyout(
        &self,
        theme: &theme::Theme,
        code_text: gpui::AnyElement,
        join_section: gpui::AnyElement,
        folder: gpui::AnyElement,
        toggle: gpui::AnyElement,
    ) -> gpui::AnyElement {
        let code = self.pairing_code.clone();
        let has_code = !code.is_empty();
        let nearby = self.nearby_peers();

        div()
            .w(px(260.0))
            .bg(theme.colors.bg_elevated)
            .border_1()
            .border_color(theme.colors.team_accent)
            .shadow(popover_shadow(theme))
            .overflow_hidden()
            .flex()
            .flex_col()
            // ── Header ────────────────────────────────────────────────────────
            .child(
                div()
                    .h(px(32.0))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .bg(theme.colors.bg_primary)
                    .border_b_1()
                    .border_color(theme.colors.team_accent.opacity(0.3))
                    .child(icon(ICON_NETWORK, ICON_SM, theme.colors.team_accent))
                    .child(
                        div()
                            .text_size(px(text::META))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.colors.text_primary)
                            .child("Collaboration"),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .px(px(5.0))
                            .py(px(1.0))
                            .bg(theme.colors.team_accent.opacity(0.12))
                            .border_1()
                            .border_color(theme.colors.team_accent.opacity(0.25))
                            .text_size(px(text::BADGE))
                            .text_color(theme.colors.team_accent)
                            .child(counted(self.peers.len(), "peer")),
                    )
                    .child(toggle),
            )
            .when(!self.enabled, |el| {
                el.child(
                    div()
                        .px(px(12.0))
                        .py(px(10.0))
                        .text_size(px(text::HINT))
                        .line_height(px(14.5))
                        .text_color(theme.colors.text_soft)
                        .child("Collaboration is off. Nothing listens on the network until you turn it on."),
                )
            })
            .when(self.enabled, |el| {
                // ── Your Code ─────────────────────────────────────────────────────
                el.child(
                    div()
                        .px(px(12.0))
                        .pt(px(10.0))
                        .pb(px(10.0))
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        // Section label
                        .child(
                            div()
                                .text_size(px(text::BADGE))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.colors.text_muted)
                                .child("YOUR CODE"),
                        )
                        // Code display
                        .child(
                            div()
                                .w_full()
                                .h(px(40.0))
                                .bg(theme.colors.bg_primary)
                                .border_1()
                                .border_color(theme.colors.team_accent.opacity(0.3))
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    div()
                                        // 13px keeps the longest code (27
                                        // chars) inside the 260px flyout.
                                        .text_size(px(text::EMPHASIS))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .font_family(MONO_FONT)
                                        .text_color(if has_code {
                                            theme.colors.team_accent
                                        } else {
                                            theme.colors.text_muted
                                        })
                                        .when(has_code, |el| el.child(code_text))
                                        .when(!has_code, |el| el.child("------")),
                                ),
                        )
                        // Copy code button - hover/cursor/click only when a code exists
                        .child(
                            div()
                                .id("pairing-copy-btn")
                                .h(px(26.0))
                                .w_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .gap(px(6.0))
                                .bg(theme.colors.team_accent.opacity(0.12))
                                .border_1()
                                .border_color(theme.colors.team_accent.opacity(0.3))
                                .when(has_code, {
                                    let code = code.clone();
                                    let accent = theme.colors.team_accent;
                                    move |el| {
                                        let code = code.clone();
                                        el.cursor_pointer()
                                            .hover(move |s| s.bg(accent.opacity(0.2)))
                                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    code.to_string(),
                                                ));
                                            })
                                    }
                                })
                                .child(icon(ICON_COPY, ICON_SM, theme.colors.team_accent))
                                .child(
                                    div()
                                        .text_size(px(text::HINT))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.colors.team_accent)
                                        .child("Copy Code"),
                                ),
                        ),
                )
                // ── Divider ───────────────────────────────────────────────────────
                .child(
                    div()
                        .h(px(1.0))
                        .w_full()
                        .bg(theme.colors.team_accent.opacity(0.2)),
                )
                // ── Join Peer (interactive - provided by caller) ──────────────────
                .child(
                    div()
                        .px(px(12.0))
                        .pt(px(10.0))
                        .pb(px(10.0))
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .text_size(px(text::BADGE))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.colors.text_muted)
                                .child("JOIN PEER"),
                        )
                        .child(join_section),
                )
                .child(div().h(px(1.0)).w_full().bg(theme.colors.team_accent.opacity(0.2)))
                .child(folder)
            })
            // ── Peers Found Nearby (mDNS) - shown when peers visible ──────────
            .when(!nearby.is_empty(), |el| {
                el.child(
                    div()
                        .h(px(1.0))
                        .w_full()
                        .bg(theme.colors.team_accent.opacity(0.2)),
                )
                .child(
                    div()
                        .px(px(12.0))
                        .pt(px(8.0))
                        .pb(px(8.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .child(status_dot(5.0, theme.colors.sync_active, true))
                                .child(
                                    div()
                                        .text_size(px(text::BADGE))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(theme.colors.text_muted)
                                        .child("PEERS FOUND NEARBY"),
                                ),
                        )
                        .children(nearby.iter().take(5).map(|peer| {
                            div()
                                .w_full()
                                .h(px(20.0))
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .size(px(14.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .bg(theme.colors.team_accent.opacity(0.15))
                                        .child(
                                            div()
                                                .text_size(px(6.0))
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(theme.colors.team_accent)
                                                .child(peer.initials()),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .text_size(px(text::HINT))
                                        .text_color(theme.colors.text_soft)
                                        .child(peer.name.clone()),
                                )
                                .child(
                                    div()
                                        .text_size(px(8.0))
                                        .text_color(theme.colors.sync_active)
                                        .child("nearby"),
                                )
                        })),
                )
            })
            // ── Connected Peers ───────────────────────────────────────────────
            .when(!self.peers.is_empty(), |el| {
                el.child(
                    div()
                        .h(px(1.0))
                        .w_full()
                        .bg(theme.colors.team_accent.opacity(0.2)),
                )
                .child(
                    div()
                        .px(px(12.0))
                        .pt(px(8.0))
                        .pb(px(8.0))
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(text::BADGE))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.colors.text_muted)
                                .child("CONNECTED PEERS"),
                        )
                        .children(self.peers.iter().map(|peer| {
                            div()
                                .w_full()
                                .h(px(22.0))
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div()
                                        .size(px(16.0))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .bg(theme.colors.team_accent.opacity(0.15))
                                        .child(
                                            div()
                                                .text_size(px(7.0))
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(theme.colors.team_accent)
                                                .child(peer.initials()),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .text_size(px(text::META))
                                        .text_color(theme.colors.text_primary)
                                        .child(peer.name.clone()),
                                )
                                .child(status_dot(
                                    5.0,
                                    if peer.is_active {
                                        theme.colors.status_success
                                    } else {
                                        theme.colors.text_muted
                                    },
                                    true,
                                ))
                        })),
                )
            })
            .into_any_element()
    }
}
