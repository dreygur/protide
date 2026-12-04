//! The Body tab's 32px sub bar: the ghost "JSON" select and its listbox of
//! body types, anchored under the select. The listbox closes on a click
//! outside it and on Escape; Up and Down move the highlight, Enter picks.

use gpui::{
    AnyElement, Context, Div, KeyDownEvent, ParentElement, Role, Stateful, Styled, Window, div,
    prelude::*, px,
};

use super::super::request_types::BodyType;
use super::RequestPanel;
use crate::components::icons::{ICON_CHECK, ICON_SM, icon};
use crate::components::ui_kit::{ghost_select, menu_item, menu_popup, menu_surface};
use crate::theme::{self, sizes};

/// Every body type, in listbox order.
pub(super) const BODY_TYPES: [(BodyType, &str); 5] = [
    (BodyType::Json, "JSON"),
    (BodyType::Raw, "Raw"),
    (BodyType::Xml, "XML"),
    (BodyType::Form, "Form"),
    (BodyType::Binary, "Binary"),
];

const LISTBOX_W: f32 = 160.0;

fn label_of(body_type: BodyType) -> &'static str {
    BODY_TYPES
        .iter()
        .find(|(bt, _)| *bt == body_type)
        .map_or("", |(_, label)| label)
}

/// The type `step` places after `from` in listbox order, stopping at the ends.
fn step(from: BodyType, step: isize) -> BodyType {
    let at = BODY_TYPES
        .iter()
        .position(|(bt, _)| *bt == from)
        .unwrap_or(0);
    let to = at.saturating_add_signed(step).min(BODY_TYPES.len() - 1);
    BODY_TYPES[to].0
}

impl RequestPanel {
    fn open_body_type_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.body_type_menu = Some(self.body_type);
        window.focus(&self.body_type_focus, cx);
        cx.notify();
    }

    /// Closes the listbox, handing focus back to the panel if it held it.
    fn close_body_type_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.body_type_menu = None;
        if self.body_type_focus.is_focused(window) {
            window.focus(&self.body_focus, cx);
        }
        cx.notify();
    }

    fn pick_body_type(&mut self, body_type: BodyType, window: &mut Window, cx: &mut Context<Self>) {
        self.close_body_type_menu(window, cx);
        self.set_body_type(body_type, cx);
    }

    fn body_type_menu_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(highlighted) = self.body_type_menu else {
            return;
        };
        match event.keystroke.key.as_str() {
            "escape" => self.close_body_type_menu(window, cx),
            "enter" => self.pick_body_type(highlighted, window, cx),
            "up" | "down" => {
                let by = if event.keystroke.key == "up" { -1 } else { 1 };
                self.body_type_menu = Some(step(highlighted, by));
                cx.notify();
            }
            _ => return,
        }
        cx.stop_propagation();
    }

    /// The 32px bar: the body type select at the left, `right` at the right.
    pub(super) fn render_body_type_bar(
        &mut self,
        window: &Window,
        right: AnyElement,
        cx: &mut Context<Self>,
    ) -> Div {
        let c = theme::current(cx).colors;
        let open = self.body_type_menu.is_some();
        let select = div()
            .relative()
            .child(
                ghost_select(
                    "body-type-select",
                    "Body type",
                    label_of(self.body_type),
                    open,
                    cx,
                )
                .debug_selector(|| "body-type-select".into())
                .pl(px(4.0))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_body_type_menu(window, cx);
                })),
            )
            .when(open, |el| {
                let entity = cx.entity();
                el.children(menu_popup(
                    window,
                    self.render_body_type_listbox(cx),
                    move |window, cx| {
                        entity.update(cx, |this, cx| this.close_body_type_menu(window, cx));
                    },
                ))
            });
        div()
            .flex_none()
            .w_full()
            .h(px(sizes::PANEL_HEADER))
            .pl(px(12.0))
            .pr(px(8.0))
            .flex()
            .items_center()
            .border_b_1()
            .border_color(c.border)
            .child(select)
            .child(div().flex_1())
            .child(right)
    }

    fn render_body_type_listbox(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = theme::current(cx).colors;
        let highlighted = self.body_type_menu;
        menu_surface("body-type-menu", Role::Menu, cx)
            .absolute()
            .top(px(sizes::INPUT_XS + 4.0))
            .left_0()
            .w(px(LISTBOX_W))
            .track_focus(&self.body_type_focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                this.body_type_menu_key(event, window, cx);
            }))
            .children(BODY_TYPES.iter().map(|&(bt, label)| {
                let selected = bt == self.body_type;
                menu_item(format!("body-type-{label}"), label, cx)
                    .debug_selector(move || format!("body-type-option-{label}"))
                    .pl(px(10.0))
                    .when(highlighted == Some(bt), |el| el.bg(c.menu_hover))
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered && this.body_type_menu.is_some() {
                            this.body_type_menu = Some(bt);
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.pick_body_type(bt, window, cx);
                    }))
                    .child(
                        div()
                            .flex_none()
                            .w(px(12.0))
                            .flex()
                            .when(selected, |el| el.child(icon(ICON_CHECK, ICON_SM, c.accent))),
                    )
                    .child(label)
            }))
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, Modifiers, TestAppContext, VisualTestContext};

    use crate::panels::request::RequestPanel;
    use crate::panels::request_types::BodyType;
    use crate::panels::response::ResponsePanel;
    use crate::test_support::init_theme;

    const BODY_TAB: usize = 2;

    fn click(cx: &mut VisualTestContext, selector: &'static str) {
        let bounds = cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} is not drawn"));
        cx.simulate_click(bounds.center(), Modifiers::none());
        cx.run_until_parked();
    }

    /// The listbox picks by click and by keys, and closes on Escape and on a
    /// click outside it (the select itself included).
    #[gpui::test]
    async fn the_body_type_listbox_picks_and_dismisses(cx: &mut TestAppContext) {
        init_theme(cx);
        let (p, cx) = cx.add_window_view(|window, cx| {
            let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
            RequestPanel::new(window, cx, response_panel)
        });
        p.update(cx, |p, cx| {
            p.active_tab = BODY_TAB;
            cx.notify();
        });
        cx.run_until_parked();
        let open = |cx: &mut VisualTestContext| p.read_with(cx, |p, _| p.body_type_menu.is_some());

        click(cx, "body-type-select");
        assert!(cx.debug_bounds("body-type-option-Raw").is_some());
        click(cx, "body-type-option-Binary");
        p.read_with(cx, |p, _| assert_eq!(p.body_type, BodyType::Binary));
        assert!(!open(cx));

        click(cx, "body-type-select");
        cx.simulate_keystrokes("escape");
        assert!(!open(cx));

        click(cx, "body-type-select");
        cx.simulate_keystrokes("up enter");
        p.read_with(cx, |p, _| assert_eq!(p.body_type, BodyType::Form));
        assert!(!open(cx));

        click(cx, "body-type-select");
        click(cx, "body-type-select");
        assert!(!open(cx));
        p.read_with(cx, |p, _| assert_eq!(p.body_type, BodyType::Form));
    }
}
