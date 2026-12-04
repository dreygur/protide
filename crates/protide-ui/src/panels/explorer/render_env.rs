use super::render::aside_header;
use super::*;
use crate::components::ui_kit::{count_chip, counted, icon_btn_sized, status_dot};
use crate::theme::{sizes, text};
use gpui::{
    Context, Div, FontWeight, IntoElement, MouseButton, ParentElement, Role, SharedString,
    Stateful, Styled, Window, div, px,
};

/// Side of the environment dot.
pub(super) const ENV_DOT: f32 = 6.0;

/// Where an environment row is drawn, which sets its spacing and marks.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EnvRowPlace {
    /// The Environments view: "N vars" in a chip, a 24px edit button.
    View,
    /// The title bar picker's menu: plain "N vars", a faint 20px edit button.
    Menu,
}

impl ExplorerPanel {
    /// The Environments view: the list, then the create form or the active
    /// environment's editor, then the `{{var}}` hint.
    pub(super) fn render_environments_view(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = theme::current(cx);
        let body = if self.show_new_env_input {
            self.render_new_env_form(window, cx).into_any_element()
        } else if self.env_state.active_index.is_some() {
            self.render_env_editor(window, cx).into_any_element()
        } else {
            self.render_env_no_selection_hint(cx).into_any_element()
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .child(aside_header(cx).child(SidebarView::Environments.label()))
            .child(
                div()
                    .id("env-editor")
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_scroll()
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .child(self.render_env_list(EnvRowPlace::View, cx).pb(px(4.0)))
                            .child(div().h(px(1.0)).bg(theme.colors.border))
                            .child(body),
                    ),
            )
            .child(self.render_env_usage_hint(cx))
    }

    /// "No Environment", one row per environment and "New Environment".
    pub(super) fn render_env_list(&self, place: EnvRowPlace, cx: &Context<Self>) -> Stateful<Div> {
        let c = theme::current(cx).colors;
        let rows: Vec<_> = self
            .env_state
            .environments
            .iter()
            .enumerate()
            .map(|(i, env)| (Some(i), env.name.clone().into(), Some(env.variables.len())))
            .collect();
        let last = rows.len();
        let in_menu = place == EnvRowPlace::Menu;

        // In the picker the menu surface around it is the listbox already.
        div()
            .id(match place {
                EnvRowPlace::View => "env-list",
                EnvRowPlace::Menu => "env-picker-list",
            })
            .when(!in_menu, |el| {
                el.role(Role::ListBox).aria_label("Environments")
            })
            .flex()
            .flex_col()
            .child(self.env_row(None, "No Environment".into(), None, place, cx))
            .children(rows.into_iter().map(|(index, name, vars)| {
                self.env_row(index, name, vars, place, cx)
                    .when(in_menu && index == Some(last - 1), |el| el.border_b_0())
            }))
            .child(
                div()
                    .id(match place {
                        EnvRowPlace::View => "env-add-btn",
                        EnvRowPlace::Menu => "env-picker-add-btn",
                    })
                    .role(Role::Button)
                    .aria_label("New Environment")
                    .h(px(sizes::INPUT_MD))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .px(px(12.0))
                    .text_size(px(text::BODY))
                    .text_color(c.accent)
                    .cursor_pointer()
                    .when(in_menu, |el| {
                        el.border_t_1()
                            .border_color(c.border_control)
                            .bg(c.menu_hover.opacity(0.4))
                    })
                    .hover(|s| s.bg(c.menu_hover))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.env_dropdown_open = false;
                        this.start_new_env(window, cx);
                        this.show_view(SidebarView::Environments, cx);
                    }))
                    .child(icon(ICON_PLUS, ICON_MD, c.accent))
                    .child("New Environment"),
            )
    }

    /// One 32px environment row; `index` `None` is "No Environment". A click
    /// makes it active; its edit button opens its editor.
    fn env_row(
        &self,
        index: Option<usize>,
        name: SharedString,
        vars: Option<usize>,
        place: EnvRowPlace,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let c = theme::current(cx).colors;
        let in_menu = place == EnvRowPlace::Menu;
        let is_active = self.env_state.active_index == index;
        let prefix = if in_menu { "env-picker" } else { "env" };
        let id = match index {
            Some(i) => SharedString::from(format!("{prefix}-option-{i}")),
            None => SharedString::from(format!("{prefix}-option-none")),
        };
        let dot = match index {
            Some(_) => c.accent,
            None => c.text_muted.opacity(0.4),
        };
        let name_color = match (index, is_active) {
            (None, _) => c.text_muted,
            (_, true) => c.text_primary,
            (_, false) if in_menu => c.text_soft,
            (_, false) => c.text_primary,
        };

        div()
            .id(id)
            .role(Role::ListBoxOption)
            .aria_label(name.clone())
            .aria_selected(is_active)
            .flex_none()
            .h(px(sizes::INPUT_MD))
            .flex()
            .items_center()
            .gap(px(8.0))
            .pl(px(12.0))
            .pr(px(if in_menu { 8.0 } else { 6.0 }))
            .text_size(px(text::BODY))
            .cursor_pointer()
            .when(in_menu, |el| {
                el.border_b_1().border_color(c.border_control.opacity(0.5))
            })
            .when(is_active, |el| el.bg(c.accent.opacity(0.08)))
            .when(!is_active, |el| el.hover(|s| s.bg(c.menu_hover)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.select_environment(index, cx);
            }))
            .child(status_dot(ENV_DOT, dot, true))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .text_color(name_color)
                    .when(is_active && index.is_some(), |el| {
                        el.font_weight(FontWeight::MEDIUM)
                    })
                    .child(name),
            )
            .when_some(vars, |el, vars| {
                let label = counted(vars, "var");
                el.child(if in_menu {
                    div()
                        .text_size(px(text::META))
                        .text_color(c.text_muted)
                        .child(label)
                } else {
                    count_chip(label, None, cx)
                })
            })
            .when_some(index, |el, i| {
                let size = if in_menu { 20.0 } else { 24.0 };
                el.child(
                    icon_btn_sized(
                        SharedString::from(format!("{prefix}-edit-{i}")),
                        "Edit environment",
                        ICON_EDIT,
                        ICON_SM,
                        cx,
                    )
                    .size(px(size))
                    .when(in_menu, |el| el.opacity(0.4).hover(|s| s.opacity(1.0)))
                    .tooltip(tooltip_text("Edit environment"))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.open_env_editor_for(i, cx);
                        }),
                    ),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::accesskit::Node;
    use gpui::{Element, TestAppContext, WeakEntity};
    use protide_core::models::Environment;

    #[gpui::test]
    fn an_environment_row_is_an_option_selected_while_active(cx: &mut TestAppContext) {
        crate::test_support::init_theme(cx);
        let panel = cx.new(|cx| ExplorerPanel::new(cx, WeakEntity::new_invalid()));
        panel.update(cx, |p, cx| {
            p.env_state.add_environment(Environment::new("Staging"));
            let last = p.env_state.environments.len() - 1;
            p.env_state.set_active(Some(last));
            for (index, selected) in [(Some(last), true), (None, false)] {
                let row = p.env_row(index, "Staging".into(), None, EnvRowPlace::View, cx);
                let mut node = Node::new(Role::Unknown);
                row.write_a11y_info(&mut node);
                assert_eq!(row.a11y_role(), Some(Role::ListBoxOption));
                assert_eq!(node.label(), Some("Staging"));
                assert_eq!(node.is_selected(), Some(selected));
            }
            let list = p.render_env_list(EnvRowPlace::View, cx);
            assert_eq!(list.a11y_role(), Some(Role::ListBox));
        });
    }
}
