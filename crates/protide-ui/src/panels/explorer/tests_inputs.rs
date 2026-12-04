//! The explorer's text inputs (environment cells, the new environment name
//! and the rename field). A focused `Input` panics in a headless test
//! window, so these drive the input states and their events directly; the
//! caret, selection and clipboard keys belong to gpui-component.

use super::env_input::EditEnd;
use super::{EnvEditTarget, ExplorerPanel};
use crate::main_window::SidebarView;
use crate::test_support::{TempDir, init_theme, painted};
use gpui::{AppContext as _, Entity, TestAppContext, VisualTestContext, WeakEntity, px};
use gpui_component::input::{InputEvent, InputState};
use protide_core::models::Environment;

const ENTER: InputEvent = InputEvent::PressEnter {
    secondary: false,
    shift: false,
};

/// Gives `panel` an active environment holding `base` and `token`.
fn add_test_env(panel: &mut ExplorerPanel) {
    let mut env = Environment::new("Test");
    env.set("base", "http://a.test");
    env.set("token", "abc def");
    panel.env_state.add_environment(env);
    let last = panel.env_state.environments.len() - 1;
    panel.env_state.set_active(Some(last));
}

/// A panel with the test environment, never drawn, beside an empty window
/// whose `Window` the inputs are made with.
fn env_panel(cx: &mut TestAppContext) -> (Entity<ExplorerPanel>, &mut VisualTestContext) {
    init_theme(cx);
    cx.update(gpui_component::init);
    let panel = cx.new(|cx| {
        let mut panel = ExplorerPanel::new(cx, WeakEntity::new_invalid());
        add_test_env(&mut panel);
        panel
    });
    (panel, cx.add_empty_window())
}

fn cell(
    panel: &Entity<ExplorerPanel>,
    cx: &mut VisualTestContext,
    target: EnvEditTarget,
) -> Entity<InputState> {
    cx.update(|window, cx| panel.update(cx, |p, cx| p.cell_input(target, window, cx)))
}

/// Types `text` over the selection, as a keystroke or a paste would.
fn type_into(input: &Entity<InputState>, cx: &mut VisualTestContext, text: &str) {
    let text = text.to_string();
    cx.update(|window, cx| input.update(cx, |state, cx| state.replace(text, window, cx)));
    cx.run_until_parked();
}

fn emit(input: &Entity<InputState>, cx: &mut VisualTestContext, event: InputEvent) {
    input.update(cx, |_, cx| cx.emit(event));
    cx.run_until_parked();
}

fn end_edit(panel: &Entity<ExplorerPanel>, cx: &mut VisualTestContext, end: EditEnd) -> bool {
    cx.update(|window, cx| panel.update(cx, |p, cx| p.end_edit(end, window, cx)))
}

fn text(input: &Entity<InputState>, cx: &mut VisualTestContext) -> String {
    input.read_with(cx, |state, _| state.value().to_string())
}

fn value(panel: &Entity<ExplorerPanel>, cx: &mut VisualTestContext, key: &str) -> String {
    panel.read_with(cx, |p, _| {
        let env = p.env_state.active().expect("an active environment");
        env.get(key).cloned().unwrap_or_default()
    })
}

#[gpui::test]
fn typing_in_a_cell_writes_the_environment(cx: &mut TestAppContext) {
    let (panel, cx) = env_panel(cx);
    let base = cell(&panel, cx, EnvEditTarget::VarValue(0));
    type_into(&base, cx, "/x");
    assert_eq!(value(&panel, cx, "base"), "http://a.test/x");

    let key = cell(&panel, cx, EnvEditTarget::VarKey(1));
    type_into(&key, cx, "2");
    assert_eq!(value(&panel, cx, "token2"), "abc def");
}

#[gpui::test]
fn a_cell_shows_its_row_again_after_a_reorder(cx: &mut TestAppContext) {
    let (panel, cx) = env_panel(cx);
    let first = cell(&panel, cx, EnvEditTarget::VarValue(0));
    assert_eq!(text(&first, cx), "http://a.test");
    panel.update(cx, |p, cx| p.reorder_env_var(0, 1, cx));
    let first = cell(&panel, cx, EnvEditTarget::VarValue(0));
    assert_eq!(text(&first, cx), "abc def");
}

#[gpui::test]
fn a_value_stays_on_one_line(cx: &mut TestAppContext) {
    let (panel, cx) = env_panel(cx);
    let base = cell(&panel, cx, EnvEditTarget::VarValue(0));
    type_into(&base, cx, "a\r\nb");
    assert_eq!(value(&panel, cx, "base"), "http://a.testab");
    type_into(&base, cx, "c");
    assert_eq!(
        value(&panel, cx, "base"),
        "http://a.testabc",
        "the caret stays after the pasted text"
    );
}

#[gpui::test]
fn enter_or_escape_ends_a_cell_edit(cx: &mut TestAppContext) {
    let (panel, cx) = env_panel(cx);
    let base = cell(&panel, cx, EnvEditTarget::VarValue(0));
    let editing = |cx: &mut VisualTestContext| panel.read_with(cx, |p, _| p.active_edit);

    emit(&base, cx, InputEvent::Focus);
    assert_eq!(editing(cx), Some(EnvEditTarget::VarValue(0)));
    emit(&base, cx, ENTER);
    assert_eq!(editing(cx), None);

    emit(&base, cx, InputEvent::Focus);
    assert!(end_edit(&panel, cx, EditEnd::Cancel));
    assert_eq!(editing(cx), None);
    assert!(
        !end_edit(&panel, cx, EditEnd::Cancel),
        "with nothing to end, Escape goes on to the window"
    );
}

#[gpui::test]
fn a_new_environment_is_made_with_enter_and_dropped_with_escape(cx: &mut TestAppContext) {
    let (panel, cx) = env_panel(cx);
    let start = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| panel.update(cx, |p, cx| p.start_new_env(window, cx)));
        cell(&panel, cx, EnvEditTarget::NewEnvName)
    };

    let name = start(cx);
    type_into(&name, cx, "Stage");
    emit(&name, cx, ENTER);
    panel.read_with(cx, |p, _| {
        assert_eq!(p.env_state.active().map(|e| e.name.as_str()), Some("Stage"));
        assert!(!p.show_new_env_input);
    });

    let name = start(cx);
    assert_eq!(text(&name, cx), "", "the form opens empty");
    type_into(&name, cx, "Gone");
    end_edit(&panel, cx, EditEnd::Cancel);
    panel.read_with(cx, |p, _| {
        assert!(!p.env_state.environments.iter().any(|e| e.name == "Gone"));
        assert!(!p.show_new_env_input);
    });
}

#[gpui::test]
fn rename_opens_selected_applies_on_enter_and_cancels(cx: &mut TestAppContext) {
    let tmp = TempDir::new("rename-input");
    let a = tmp.write("a.http", "GET https://a.test\n");
    init_theme(cx);
    cx.update(gpui_component::init);
    let root = tmp.path().to_path_buf();
    let panel = cx.new(|cx| {
        let mut panel = ExplorerPanel::new(cx, WeakEntity::new_invalid());
        panel.init_workspace(root, None, cx);
        panel
    });
    let cx = cx.add_empty_window();
    let rename = |cx: &mut VisualTestContext, path: &std::path::Path| {
        let path = path.to_path_buf();
        cx.update(|window, cx| panel.update(cx, |p, cx| p.start_rename_item(path, window, cx)));
        panel.read_with(cx, |p, _| p.rename_input.clone().expect("a rename input"))
    };

    let input = rename(cx, &a);
    let selected = input.read_with(cx, |state, _| state.selected_range());
    assert_eq!(selected, 0.."a.http".len());
    type_into(&input, cx, "zzz");
    end_edit(&panel, cx, EditEnd::Cancel);
    assert!(panel.read_with(cx, |p, _| p.renaming_item.is_none()));
    assert!(a.is_file(), "escape keeps the old name");

    let input = rename(cx, &a);
    type_into(&input, cx, "b.http");
    emit(&input, cx, ENTER);
    assert!(
        tmp.join("b.http").is_file(),
        "the typed name replaced the old one"
    );
    assert!(!a.exists());
}

#[gpui::test]
fn the_key_column_keeps_its_width(cx: &mut TestAppContext) {
    init_theme(cx);
    cx.update(gpui_component::init);
    let (panel, cx) = cx.add_window_view(|_, cx| {
        let mut panel = ExplorerPanel::new(cx, WeakEntity::new_invalid());
        add_test_env(&mut panel);
        panel.view = SidebarView::Environments;
        panel
    });
    cx.run_until_parked();
    let width = panel.read_with(cx, |p, _| p.env_col_key_w);
    let key = painted(cx, "var-key-0".to_string());
    assert_eq!(key.size.width, px(width));
}
