//! Helpers for tests only, shared across `protide-ui` panel tests.

use gpui::{
    Bounds, KeyBinding, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext,
};
use std::path::{Path, PathBuf};

/// Install the globals every rendered panel reads from.
///
/// `gpui_component::Theme` and `crate::theme` are globals of the process on the
/// `TestAppContext`, so each `#[gpui::test]` must seed them before building a
/// window or `render()` panics on a missing global.
pub fn init_theme(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.set_global(gpui_component::Theme::default());
        crate::theme::init(cx);
    });
}

/// Binds copy the way `gpui_component::Root` binds it for the whole window,
/// and Escape the way the main window does. Tests cannot build a Root: on
/// macOS it needs a real window.
pub fn bind_text_keys(cx: &mut TestAppContext) {
    cx.update(|cx| {
        cx.bind_keys([
            KeyBinding::new("secondary-c", gpui_component::input::Copy, None),
            KeyBinding::new("escape", crate::DismissOverlay, None),
        ]);
        crate::components::ui_kit::close_popups_on_escape(cx);
    });
}

/// Where the element tagged `selector` painted. `debug_bounds` wants a
/// static name, so a built one is leaked: a few bytes per test.
pub fn painted(cx: &mut VisualTestContext, selector: String) -> Bounds<Pixels> {
    let name: &'static str = Box::leak(selector.into_boxed_str());
    cx.debug_bounds(name)
        .unwrap_or_else(|| panic!("nothing painted as {name}"))
}

/// Presses the left button at `from`, drags to `to` and lets go.
pub fn drag(cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

/// What the clipboard holds, emptied first so a copy that does nothing
/// reads as `None`.
fn copied(cx: &mut VisualTestContext, copy: impl FnOnce(&mut VisualTestContext)) -> Option<String> {
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));
    copy(cx);
    cx.run_until_parked();
    cx.read_from_clipboard()
        .and_then(|item| item.text())
        .filter(|text| !text.is_empty())
}

/// Whether the open right click menu has an item `label`.
pub fn menu_has(cx: &mut VisualTestContext, label: &str) -> bool {
    cx.debug_bounds(Box::leak(format!("menu-item-{label}").into_boxed_str()))
        .is_some()
}

/// Clicks the open menu's item `label` and says what it copied; `None` when
/// the menu has no such item or it copied nothing.
pub fn copy_from_menu(cx: &mut VisualTestContext, label: &str) -> Option<String> {
    if !menu_has(cx, label) {
        return None;
    }
    let item = painted(cx, format!("menu-item-{label}"));
    copied(cx, |cx| cx.simulate_click(item.center(), Modifiers::none()))
}

/// Drags across the plain text painted as `surface` and copies it with
/// Cmd+C, then again from its right click menu, whose first item is Copy.
/// Says what each copy yielded.
pub fn copy_selectable(
    cx: &mut VisualTestContext,
    surface: usize,
) -> (Option<String>, Option<String>) {
    let text = painted(cx, format!("selectable-{surface}"));
    let y = text.center().y;
    drag(
        cx,
        gpui::point(text.left() + gpui::px(1.0), y),
        gpui::point(text.right() - gpui::px(1.0), y),
    );
    let keyed = copied(cx, |cx| cx.simulate_keystrokes("secondary-c"));
    let menu = copied(cx, |cx| {
        cx.simulate_mouse_down(text.center(), MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        cx.simulate_keystrokes("down enter");
    });
    (keyed, menu)
}

/// A scratch directory with a unique name that deletes itself on drop.
///
/// The name is derived from the pid, a monotonic counter and the wall clock so
/// tests running at the same time (and concurrent `cargo test` invocations) never
/// collide on a fixed path.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(tag: &str) -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "protide-ui-test-{tag}-{}-{nanos}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Path to `name` inside this directory (the file need not exist).
    pub fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Write `contents` to `name` inside this directory and return its path.
    pub fn write(&self, name: &str, contents: &str) -> PathBuf {
        let path = self.join(name);
        std::fs::write(&path, contents).expect("write temp file");
        path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
