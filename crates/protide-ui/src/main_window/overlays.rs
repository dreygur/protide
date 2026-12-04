use super::select::{PAIRING_CODE, SYNC_ERROR};
use super::shortcuts::*;
use super::*;
use crate::components::ui_kit::{
    ButtonKind, KbdStyle, button, input_field, kbd, menu_item, menu_separator, menu_surface,
};
use crate::theme::{MONO_FONT, text};
use gpui::{
    Context, Div, ElementId, FontWeight, IntoElement, MouseButton, ParentElement, Role, Stateful,
    Styled, Toggled, div, hsla, prelude::*, px, relative,
};

/// A 26px flyout button with 10px text named `label`; `kind` fills it.
pub(super) fn flyout_button(
    id: impl Into<ElementId>,
    label: &'static str,
    kind: ButtonKind,
    cx: &Context<MainWindow>,
) -> Stateful<Div> {
    button(id, label, kind, cx)
        .h(px(26.0))
        .text_size(px(text::HINT))
}

impl MainWindow {
    pub(super) fn render_pairing_flyout_panel(
        &mut self,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let theme = theme::current(cx);
        let c = &theme.colors;
        let status = self.presence.connection_status.clone();
        let busy = matches!(status, ConnectionStatus::Handshaking);
        let accent = c.team_accent;
        // The handshake pulses its border between two strengths.
        let neon = hsla(120.0 / 360.0, 1.0, 0.45, 1.0);
        let pulse = if self.presence.handshake_tick {
            1.0
        } else {
            0.25
        };

        let connect = flyout_button("join-connect-btn", "Connect", ButtonKind::Outline(None), cx)
            .flex_1()
            .font_weight(FontWeight::SEMIBOLD)
            .when(busy, |el| {
                el.bg(neon.opacity(0.15))
                    .border_color(neon.opacity(pulse))
                    .text_color(neon)
                    .cursor_default()
                    .child("Connecting…")
            })
            .when(!busy, |el| {
                el.bg(accent.opacity(0.12))
                    .border_color(accent)
                    .text_color(accent)
                    .child("Connect")
                    .on_click(cx.listener(|this, _, _, cx| this.connect_peer(cx)))
            });
        let paste = flyout_button(
            "join-paste-btn",
            "Paste & Join",
            ButtonKind::Outline(None),
            cx,
        )
        .flex_1()
        .bg(c.hover)
        .child("Paste & Join")
        .when(busy, |el| el.text_color(c.text_muted).cursor_default())
        .when(!busy, |el| {
            el.on_click(cx.listener(|this, _, window, cx| this.paste_and_join(window, cx)))
        });

        let error_msg = match &status {
            ConnectionStatus::Error(msg) => Some(msg.clone()),
            _ => None,
        };
        let error = c.error;
        let join_section = div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                input_field(&self.join_input, "Pairing code")
                    .h(px(24.0))
                    .font_family(MONO_FONT)
                    .text_size(px(text::META)),
            )
            .child(div().flex().gap(px(6.0)).child(paste).child(connect))
            .child(self.render_reset_group_button(cx))
            .when_some(error_msg, |el, msg| {
                el.child(
                    div()
                        .px(px(8.0))
                        .py(px(5.0))
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .bg(error.opacity(0.08))
                        .border_1()
                        .border_color(error.opacity(0.35))
                        .child(
                            div()
                                .flex_1()
                                .text_size(px(text::HINT))
                                .text_color(error)
                                .child(self.text(SYNC_ERROR, msg, cx)),
                        )
                        .child(
                            div()
                                .id("handshake-retry-btn")
                                .role(Role::Button)
                                .aria_label("Retry")
                                .px(px(6.0))
                                .py(px(2.0))
                                .text_size(px(text::BADGE))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(error)
                                .cursor_pointer()
                                .hover(move |s| s.bg(error.opacity(0.15)))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.presence.reset_connection();
                                    this.handshake_started = None;
                                    cx.notify();
                                }))
                                .child("Retry"),
                        ),
                )
            })
            .into_any_element();

        let enabled = self.presence.enabled;
        let toggle = div()
            .id("collab-toggle")
            .role(Role::Switch)
            .aria_label("Collaboration")
            .aria_toggled(Toggled::from(enabled))
            .h(px(18.0))
            .px(px(6.0))
            .flex()
            .items_center()
            .border_1()
            .border_color(accent.opacity(0.35))
            .text_size(px(text::BADGE))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(accent)
            .cursor_pointer()
            .hover(move |s| s.bg(accent.opacity(0.15)))
            .on_click(cx.listener(move |this, _, _, cx| this.set_collaboration(!enabled, cx)))
            .child(if enabled { "Turn off" } else { "Turn on" })
            .into_any_element();

        let folder = self.render_sync_folder(cx);
        let code = self.presence.pairing_code.clone();
        let code = self.text(PAIRING_CODE, code, cx).into_any_element();
        self.presence
            .render_pairing_flyout(&theme, code, join_section, folder, toggle)
    }

    /// The open top menu, set just under its button: place it inside the
    /// button's `relative()` wrapper. Each item names its shortcut.
    pub(super) fn render_menu_dropdown(&self, cx: &Context<Self>) -> impl IntoElement {
        type ActionFn = Box<dyn Fn(&mut gpui::Window, &mut gpui::App)>;
        fn act(action: impl gpui::Action + Clone) -> ActionFn {
            Box::new(move |w, cx| w.dispatch_action(Box::new(action.clone()), cx))
        }
        let items: Vec<Option<(&str, &str, ActionFn)>> = match self.open_menu {
            Some(0) => vec![
                Some(("About Protide", ABOUT_KEYS, act(ShowAbout))),
                None,
                Some(("Quit", QUIT_KEYS, act(Quit))),
            ],
            Some(1) => vec![
                Some(("Send Request", SEND_KEYS, act(SendRequest))),
                Some(("Save Request", SAVE_KEYS, act(SaveRequest))),
            ],
            Some(2) => vec![
                Some(("Toggle Sidebar", SIDEBAR_KEYS, act(ToggleSidebar))),
                Some((
                    "Toggle Mock Server",
                    MOCK_SERVER_KEYS,
                    act(ToggleMockServer),
                )),
                Some(("Toggle Console", CONSOLE_KEYS, act(ToggleConsole))),
                Some(("Toggle API Explorer", DOCS_KEYS, act(ToggleDocs))),
            ],
            Some(3) => vec![Some(("Keyboard Shortcuts", HELP_KEYS, act(ShowHelp)))],
            _ => vec![],
        };

        menu_surface("menu-dropdown", Role::Menu, cx)
            .absolute()
            .top(relative(1.0))
            .left_0()
            .min_w(px(200.0))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .children(items.into_iter().enumerate().map(|(i, item)| {
                let Some((label, keys, action)) = item else {
                    return menu_separator(cx).into_any_element();
                };
                menu_item(("menu-item", i), label, cx)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_menu = None;
                        cx.notify();
                        action(window, cx);
                    }))
                    .child(label)
                    .child(kbd(keys, KbdStyle::Normal, cx).ml_auto().pl(px(24.0)))
                    .into_any_element()
            }))
    }
}
