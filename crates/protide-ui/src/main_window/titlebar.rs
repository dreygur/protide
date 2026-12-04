use super::*;
use crate::components::icons::{
    ICON_MAXIMIZE, ICON_MINIMIZE, ICON_MOON, ICON_SUN, ICON_WINDOW_CLOSE,
};
use crate::components::ui_kit::{icon_btn, menu_popup, tooltip_live};
use crate::theme::{sizes, text};
use gpui::{
    App, Context, ElementId, IntoElement, MouseButton, ParentElement, Role, Styled, Window,
    deferred, div, img, prelude::*, px, relative,
};

/// The theme toggle shows the theme in effect; in system mode that is the
/// palette the OS appearance resolved to. The tooltip names the mode.
fn theme_icon(theme: &theme::Theme) -> &'static str {
    if theme.is_dark { ICON_MOON } else { ICON_SUN }
}

/// The theme toggle's name: the mode it shows.
fn theme_label(theme: &theme::Theme) -> &'static str {
    match theme.mode {
        theme::ThemeMode::Light => "Theme: light",
        theme::ThemeMode::Dark => "Theme: dark",
        theme::ThemeMode::System => "Theme: follow system",
    }
}

/// Left room for the macOS traffic lights, which overlay the title bar.
const TRAFFIC_LIGHTS_W: f32 = 80.0;

impl MainWindow {
    pub(super) fn render_title_bar(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = theme::current(cx);
        let c = theme.colors.clone();
        // macOS overlays its traffic lights on our titlebar, so reserve room for
        // them and let the native buttons stand in for our own window controls.
        let is_macos = cfg!(target_os = "macos");
        let maximize_label = if window.is_maximized() {
            "Restore"
        } else {
            "Maximize"
        };
        let drag_area = |id: &'static str| {
            div()
                .id(id)
                .on_mouse_down(MouseButton::Left, |_, window, _cx: &mut App| {
                    window.start_window_move();
                })
        };

        let menus =
            [(0u8, "Protide"), (1, "Request"), (2, "View"), (3, "Help")].map(|(id, label)| {
                let is_open = self.open_menu == Some(id);
                let this = cx.entity().downgrade();
                div()
                    .relative()
                    .h_full()
                    .child(
                        div()
                            .id(("menu-btn", id as usize))
                            .role(Role::MenuItem)
                            .aria_label(label)
                            .aria_expanded(is_open)
                            .h_full()
                            .px(px(10.0))
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .text_size(px(text::BODY))
                            .when(is_open, |el| el.bg(c.bg_chip).text_color(c.text_primary))
                            .when(!is_open, |el| {
                                el.text_color(c.text_secondary)
                                    .hover(|s| s.bg(c.hover).text_color(c.text_primary))
                            })
                            .child(label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.close_all_overlays();
                                this.open_menu = Some(id);
                                cx.notify();
                            })),
                    )
                    .when(is_open, |el| {
                        el.children(menu_popup(
                            window,
                            self.render_menu_dropdown(cx),
                            move |_, cx| {
                                this.update(cx, |this, cx| {
                                    this.open_menu = None;
                                    cx.notify();
                                })
                                .ok();
                            },
                        ))
                    })
            });

        let presence = div()
            .relative()
            .h_full()
            .child(
                div()
                    .id("presence-bar")
                    .role(Role::Button)
                    .aria_label("Collaboration")
                    .aria_expanded(self.presence.show_pairing)
                    .h_full()
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        let opening = !this.presence.show_pairing;
                        this.close_all_overlays();
                        this.presence.show_pairing = opening;
                        cx.notify();
                    }))
                    .child(self.presence.render_presence_bar(&theme)),
            )
            .when(self.presence.show_pairing, |el| {
                let flyout = self.render_pairing_flyout_panel(cx);
                el.child(
                    deferred(
                        div()
                            .occlude()
                            .absolute()
                            .top(relative(1.0))
                            .left_0()
                            .child(flyout),
                    )
                    .with_priority(10),
                )
            });

        let env_picker = self
            .explorer
            .update(cx, |e, cx| e.render_env_picker(window, cx));

        div()
            .id("titlebar")
            .h(px(sizes::TITLE_BAR))
            .w_full()
            .flex_none()
            .flex()
            .items_stretch()
            .bg(c.bg_primary)
            .border_b_1()
            .border_color(c.border)
            .when(is_macos, |el| el.pl(px(TRAFFIC_LIGHTS_W)).pr(px(10.0)))
            .child(
                drag_area("titlebar-drag")
                    .flex()
                    .items_center()
                    .px(px(8.0))
                    .child(img(crate::LOGO_ASSET_PATH).size(px(18.0))),
            )
            .child(
                div()
                    .id("menu-bar")
                    .role(Role::MenuBar)
                    .aria_label("Menu")
                    .flex()
                    .h_full()
                    .children(menus),
            )
            .child(presence)
            .child(drag_area("titlebar-space").flex_1())
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(env_picker)
                    .child(
                        icon_btn(
                            "btn-theme-toggle",
                            theme_label(&theme),
                            theme_icon(&theme),
                            cx,
                        )
                        .on_click(cx.listener(|_, _, window, cx| {
                            theme::toggle(window, cx);
                            cx.notify();
                        }))
                        // Read at render, not here: the tooltip stays open across
                        // the click and must show the mode the click selected.
                        .tooltip(tooltip_live(|cx| theme_label(&theme::current(cx)).into())),
                    ),
            )
            .when(!is_macos, |el| {
                el.child(
                    div()
                        .ml(px(10.0))
                        .flex()
                        .h_full()
                        .border_l_1()
                        .border_color(c.border)
                        .child(
                            window_button("btn-minimize", "Minimize", ICON_MINIMIZE, cx)
                                .hover(|s| s.bg(c.hover))
                                .on_click(|_, window, _| window.minimize_window()),
                        )
                        .child(
                            window_button("btn-maximize", maximize_label, ICON_MAXIMIZE, cx)
                                .hover(|s| s.bg(c.hover))
                                .on_click(|_, window, _| window.zoom_window()),
                        )
                        .child(
                            window_button("btn-close", "Close", ICON_WINDOW_CLOSE, cx)
                                .hover(|s| s.bg(c.error))
                                .on_click(|_, _, cx| cx.quit()),
                        ),
                )
            })
    }
}

/// A 36px wide Windows and Linux window control named `label`.
fn window_button(
    id: &'static str,
    label: &'static str,
    icon_path: &'static str,
    cx: &App,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(ElementId::from(id))
        .role(Role::Button)
        .aria_label(label)
        .w(px(36.0))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(icon(
            icon_path,
            ICON_SM,
            theme::current(cx).colors.text_secondary,
        ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// REGRESSION: system mode drew a sun and a moon side by side. The
    /// toggle shows one icon, for the theme actually in effect.
    #[test]
    fn the_toggle_shows_one_icon_for_the_resolved_theme() {
        let mut dark = theme::Theme::dark();
        dark.mode = theme::ThemeMode::System;
        let mut light = theme::Theme::light();
        light.mode = theme::ThemeMode::System;

        assert_eq!(theme_icon(&dark), ICON_MOON);
        assert_eq!(theme_icon(&light), ICON_SUN);
    }

    #[gpui::test]
    fn a_window_control_is_a_named_button(cx: &mut gpui::TestAppContext) {
        crate::test_support::init_theme(cx);
        cx.update(|cx| {
            let el = window_button("b", "Minimize", ICON_MINIMIZE, cx);
            let mut node = gpui::accesskit::Node::new(Role::Unknown);
            gpui::Element::write_a11y_info(&el, &mut node);
            assert_eq!(gpui::Element::a11y_role(&el), Some(Role::Button));
            assert_eq!(node.label(), Some("Minimize"));
        });
    }
}
