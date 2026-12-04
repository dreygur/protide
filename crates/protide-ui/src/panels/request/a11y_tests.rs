//! The request panel's own controls, built outside the kit, name themselves
//! and report their state to screen readers.

use super::RequestPanel;
use super::render_auth_apikey_location::apikey_location_picker;
use super::render_socketio_helpers::{sio_chip, sio_chip_remove};
use super::render_trpc_pg_row::{kind_toggle, row_action};
use crate::panels::request_types::{ApiKeyLocation, TrpcProcKind};
use crate::panels::response::ResponsePanel;
use crate::test_support::init_theme;
use crate::theme;
use gpui::accesskit::{Action, Node};
use gpui::prelude::*;
use gpui::{Element, Role, TestAppContext, Toggled, VisualTestContext, hsla};

/// Asserts `el` is a `role` named `label` and returns its node.
pub(super) fn named(el: &impl Element, role: Role, label: &str) -> Node {
    let mut node = Node::new(Role::Unknown);
    el.write_a11y_info(&mut node);
    assert_eq!(el.a11y_role(), Some(role));
    assert_eq!(node.label(), Some(label));
    node
}

fn panel(cx: &mut TestAppContext) -> (gpui::Entity<RequestPanel>, &mut VisualTestContext) {
    init_theme(cx);
    cx.add_window_view(|window, cx| {
        let response = cx.new(|cx| ResponsePanel::new(window, cx));
        RequestPanel::new(window, cx, response)
    })
}

#[gpui::test]
fn a_sio_chip_is_an_option_only_when_it_can_be_picked(cx: &mut TestAppContext) {
    init_theme(cx);
    cx.update(|cx| {
        let theme = theme::current(cx);
        for on in [true, false] {
            let chip = sio_chip(&theme, "n".into(), "/chat", Some(on));
            let node = named(&chip, Role::ListBoxOption, "/chat");
            assert_eq!(node.is_selected(), Some(on));
        }
        named(
            &sio_chip(&theme, "r".into(), "lobby", None),
            Role::ListItem,
            "lobby",
        );
        let remove = sio_chip_remove(&theme, "x".into(), "Leave room lobby".into());
        named(&remove, Role::Button, "Leave room lobby");
    });
}

#[gpui::test]
fn trpc_kind_toggles_and_row_actions_are_named(cx: &mut TestAppContext) {
    init_theme(cx);
    cx.update(|cx| {
        for on in [true, false] {
            let toggle = kind_toggle("k", TrpcProcKind::Mutation, on, 16.0, cx);
            let node = named(&toggle, Role::RadioButton, "mutation");
            assert_eq!(node.toggled(), Some(Toggled::from(on)));
        }
        let accent = hsla(0.0, 0.0, 0.0, 1.0);
        let action =
            row_action("e".into(), "Edit procedure", "", accent, cx).on_click(|_, _, _| {});
        assert!(named(&action, Role::Button, "Edit procedure").supports_action(Action::Click));
    });
}

#[gpui::test]
fn the_api_key_location_is_a_named_radio_group(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |_, cx| {
        let picker = apikey_location_picker(ApiKeyLocation::Header, cx);
        named(&picker, Role::RadioGroup, "API key location");
    });
}

#[gpui::test]
fn the_kv_add_button_drops_its_plus_from_the_name(cx: &mut TestAppContext) {
    let (p, cx) = panel(cx);
    p.update(cx, |p, cx| {
        let add = p.render_kv_add_btn("add", "+ Add Field", cx);
        named(&add, Role::Button, "Add Field");
    });
}
