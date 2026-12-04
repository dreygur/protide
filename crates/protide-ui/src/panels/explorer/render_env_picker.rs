use super::render_env::{ENV_DOT, EnvRowPlace};
use super::*;
use crate::components::ui_kit::counted;
use crate::components::ui_kit::{menu_popup, menu_surface, select_trigger, status_dot};
use crate::theme::{sizes, text};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Role, Styled, Window, div, px};

/// Width of the environment menu.
const MENU_W: f32 = 240.0;
/// Gap between the picker and its menu.
const MENU_GAP: f32 = 6.0;
/// Rows the menu shows before it scrolls.
const MENU_ROWS: f32 = 8.0;

impl ExplorerPanel {
    /// The title bar environment picker: a 28px select with the active
    /// environment's dot, name and variable count, and its menu.
    pub fn render_env_picker(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let c = theme::current(cx).colors;
        let open = self.env_dropdown_open;
        let active = self.env_state.active();
        let name = active.map_or_else(|| "No Environment".to_string(), |e| e.name.clone());
        let vars = active.map(|e| e.variables.len());

        let label = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(match vars {
                Some(_) => status_dot(ENV_DOT, c.accent, true),
                None => status_dot(ENV_DOT, c.text_muted, false),
            })
            .child(name)
            .when_some(vars, |el, vars| {
                el.child(
                    div()
                        .text_size(px(text::META))
                        .text_color(c.text_secondary)
                        .child(counted(vars, "var")),
                )
            });

        div()
            .relative()
            .flex_none()
            .child(
                select_trigger("env-selector", "Environment", label, open, cx).on_click(
                    cx.listener(|this, _, _, cx| {
                        this.env_dropdown_open = true;
                        cx.notify();
                    }),
                ),
            )
            .when(open, |el| {
                let entity = cx.entity();
                let menu = menu_surface("env-menu", Role::ListBox, cx)
                    .absolute()
                    .top(px(sizes::INPUT_SM + MENU_GAP))
                    .right_0()
                    .w(px(MENU_W))
                    .py_0()
                    .child(
                        div()
                            .id("env-dropdown")
                            .max_h(px(MENU_ROWS * sizes::INPUT_MD))
                            .overflow_scroll()
                            .child(self.render_env_list(EnvRowPlace::Menu, cx)),
                    );
                el.children(menu_popup(window, menu, move |_, cx| {
                    entity.update(cx, |this, cx| {
                        this.env_dropdown_open = false;
                        cx.notify();
                    });
                }))
            })
            .into_any_element()
    }
}
