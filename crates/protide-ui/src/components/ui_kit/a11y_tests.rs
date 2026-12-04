//! Every interactive builder in the kit names itself and reports its state
//! to screen readers.

use super::*;
use crate::components::ui_helpers::toolbar_btn;
use gpui::accesskit::{Action, Node};
use gpui::prelude::*;
use gpui::{Axis, Element, Role, TestAppContext, Toggled, div, hsla};

/// The role `el` reports and the node it writes.
fn a11y(el: &impl Element) -> (Option<Role>, Node) {
    let mut node = Node::new(Role::Unknown);
    el.write_a11y_info(&mut node);
    (el.a11y_role(), node)
}

/// Asserts `el` is a `role` named `label` and returns its node.
fn named(el: &impl Element, role: Role, label: &str) -> Node {
    let (got, node) = a11y(el);
    assert_eq!(got, Some(role));
    assert_eq!(node.label(), Some(label));
    node
}

fn themed(cx: &mut TestAppContext) -> &mut TestAppContext {
    crate::test_support::init_theme(cx);
    cx
}

#[gpui::test]
fn a_button_is_a_named_clickable_button(cx: &mut TestAppContext) {
    themed(cx).update(|cx| {
        let el = button("b", "Send", ButtonKind::Primary, cx).on_click(|_, _, _| {});
        assert!(named(&el, Role::Button, "Send").supports_action(Action::Click));
    });
}

#[gpui::test]
fn a_checkbox_reports_whether_it_is_checked(cx: &mut TestAppContext) {
    themed(cx).update(|cx| {
        let on = named(
            &checkbox("c", "Verify SSL", true, cx),
            Role::CheckBox,
            "Verify SSL",
        );
        assert_eq!(on.toggled(), Some(Toggled::True));
        let off = named(
            &checkbox("c", "Verify SSL", false, cx),
            Role::CheckBox,
            "Verify SSL",
        );
        assert_eq!(off.toggled(), Some(Toggled::False));
    });
}

#[gpui::test]
fn a_bare_checkbox_box_stays_out_of_the_tree(cx: &mut TestAppContext) {
    themed(cx).update(|cx| {
        assert_eq!(checkbox_box(true, cx).a11y_role(), None);
    });
}

#[gpui::test]
fn icon_and_toolbar_buttons_are_named_buttons(cx: &mut TestAppContext) {
    themed(cx).update(|cx| {
        named(&icon_btn("i", "Close", "", cx), Role::Button, "Close");
        named(
            &icon_btn_sized("s", "Edit", "", 12.0, cx),
            Role::Button,
            "Edit",
        );
        named(
            &toolbar_btn("t", "More actions", cx),
            Role::Button,
            "More actions",
        );
    });
}

#[gpui::test]
fn a_tab_reports_whether_it_is_selected(cx: &mut TestAppContext) {
    themed(cx).update(|cx| {
        let on = named(&tab_item("t", "Body", true, cx), Role::Tab, "Body");
        assert_eq!(on.is_selected(), Some(true));
        let off = named(&tab_item("t", "Body", false, cx), Role::Tab, "Body");
        assert_eq!(off.is_selected(), Some(false));
    });
    named(&tab_row("r", "Request"), Role::TabList, "Request");
}

#[gpui::test]
fn menus_and_listboxes_name_their_items(cx: &mut TestAppContext) {
    themed(cx).update(|cx| {
        assert_eq!(a11y(&menu_surface("m", Role::Menu, cx)).0, Some(Role::Menu));
        assert_eq!(
            a11y(&menu_surface("l", Role::ListBox, cx)).0,
            Some(Role::ListBox)
        );
        named(&menu_item("i", "Import", cx), Role::MenuItem, "Import");
        let accent = hsla(0.0, 0.0, 0.0, 1.0);
        let on = named(
            &listbox_option("o", "GET", true, accent, cx),
            Role::ListBoxOption,
            "GET",
        );
        assert_eq!(on.is_selected(), Some(true));
        let off = named(
            &listbox_option("o", "GET", false, accent, cx),
            Role::ListBoxOption,
            "GET",
        );
        assert_eq!(off.is_selected(), Some(false));
    });
}

#[gpui::test]
fn a_select_reports_whether_it_is_open(cx: &mut TestAppContext) {
    themed(cx).update(|cx| {
        for open in [true, false] {
            let framed = select_trigger("s", "Method", div(), open, cx);
            assert_eq!(
                named(&framed, Role::ComboBox, "Method").is_expanded(),
                Some(open)
            );
            let ghost = ghost_select("g", "Body type", div(), open, cx);
            assert_eq!(
                named(&ghost, Role::ComboBox, "Body type").is_expanded(),
                Some(open)
            );
        }
    });
}

#[gpui::test]
fn an_input_group_names_the_field(cx: &mut TestAppContext) {
    themed(cx).update(|cx| {
        named(
            &input_group(field(false, cx), "f", "Port"),
            Role::Group,
            "Port",
        );
    });
}

#[gpui::test]
fn table_controls_are_named(cx: &mut TestAppContext) {
    themed(cx).update(|cx| {
        named(
            &remove_btn("r", "Remove header", cx),
            Role::Button,
            "Remove header",
        );
        named(
            &danger_remove_btn("d", "Remove route", cx),
            Role::Button,
            "Remove route",
        );
        named(
            &add_row("a", "Add variable", cx),
            Role::Button,
            "Add variable",
        );
        let handle = resize_handle("h", "Resize column", Axis::Horizontal, false, cx);
        named(&handle, Role::Splitter, "Resize column");
    });
}

#[gpui::test]
fn an_alert_button_is_a_named_button(cx: &mut TestAppContext) {
    themed(cx).update(|cx| {
        named(
            &alert_button("a", "Discard", ButtonKind::Danger, cx),
            Role::Button,
            "Discard",
        );
    });
}
