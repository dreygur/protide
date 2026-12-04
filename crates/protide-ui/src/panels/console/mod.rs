//! Unified request/response console: tiered logging with Info, Debug, and Error levels.

mod entry;
pub use entry::*;

mod context_menu;
mod render;
mod rows;
mod select;

use gpui::{Context, FocusHandle, FollowMode, ListAlignment, ListState, px};
use std::collections::VecDeque;

use crate::components::selection::TextSelection;
use select::CONSOLE_SURFACE;

pub(crate) const MAX_ENTRIES: usize = 500;
/// Pixels of rows laid out beyond the viewport, so scrolling does not pop
/// rows in.
const LIST_OVERDRAW: f32 = 512.0;

pub struct ConsolePanel {
    pub(super) entries: VecDeque<ConsoleEntry>,
    /// One row per entry, those the filters hide drawn empty, so row `i` is
    /// always entry `i`.
    pub(super) list: ListState,
    pub(super) focus: FocusHandle,
    /// Context menu state: (entry index, cursor position, the selection
    /// when it opened)
    pub(super) context_menu: Option<(usize, gpui::Point<gpui::Pixels>, Option<String>)>,
    /// Whether to show team/sync events
    pub(super) show_team: bool,
    /// Whether to show internal P2P diagnostic events
    pub(super) show_system: bool,
    /// Over the entry rows, line `i` being entry `i`
    pub(super) selection: TextSelection,
}

impl ConsolePanel {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let list = ListState::new(0, ListAlignment::Top, px(LIST_OVERDRAW));
        list.set_follow_mode(FollowMode::Tail);
        Self {
            entries: VecDeque::with_capacity(MAX_ENTRIES),
            list,
            focus: cx.focus_handle(),
            context_menu: None,
            show_team: true,
            show_system: true,
            selection: TextSelection::new(Some(CONSOLE_SURFACE), cx),
        }
    }

    /// Whether the filters show `entry`.
    pub(super) fn shows(&self, entry: &ConsoleEntry) -> bool {
        (self.show_team || entry.source != ConsoleEntrySource::Team)
            && (self.show_system || entry.source != ConsoleEntrySource::System)
    }

    /// Append a new entry, evicting the oldest when the buffer is full.
    /// Entries are named by place, so an eviction moves the selection and
    /// the menu up with theirs.
    pub fn log(&mut self, entry: ConsoleEntry, cx: &mut Context<Self>) {
        if self.entries.len() >= MAX_ENTRIES {
            self.entries.pop_front();
            self.list.splice(0..1, 0);
            self.selection.lines_replaced(CONSOLE_SURFACE, 0, 1, 0);
            self.context_menu = self
                .context_menu
                .take()
                .and_then(|(i, at, selected)| Some((i.checked_sub(1)?, at, selected)));
        }
        self.entries.push_back(entry);
        let last = self.entries.len() - 1;
        self.list.splice(last..last, 1);
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        self.entries.clear();
        self.list.reset(0);
        self.context_menu = None;
        self.selection.clear();
        cx.notify();
    }

    pub fn entry_count(&self) -> usize {
        self.entries.len()
    }

    /// A filter changes which rows have height, so every row measures again.
    fn refilter(&mut self, cx: &mut Context<Self>) {
        self.list.reset(self.entries.len());
        cx.notify();
    }

    pub fn toggle_team(&mut self, cx: &mut Context<Self>) {
        self.show_team = !self.show_team;
        self.refilter(cx);
    }

    pub fn toggle_system(&mut self, cx: &mut Context<Self>) {
        self.show_system = !self.show_system;
        self.refilter(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext as _, TestAppContext};

    fn entries(n: usize) -> Vec<ConsoleEntry> {
        (0..n)
            .map(|i| ConsoleEntry::team(format!("m{i}")))
            .collect()
    }

    #[gpui::test]
    async fn a_new_console_is_empty_with_every_filter_on(cx: &mut TestAppContext) {
        let panel = cx.new(ConsolePanel::new);
        panel.read_with(cx, |p, _| {
            assert_eq!(p.entry_count(), 0);
            assert!(p.show_team, "team events are visible by default");
            assert!(p.show_system, "system diagnostics are visible by default");
            assert!(p.context_menu.is_none());
        });
    }

    #[gpui::test]
    async fn entries_are_appended_in_arrival_order(cx: &mut TestAppContext) {
        let panel = cx.new(ConsolePanel::new);
        panel.update(cx, |p, cx| {
            for e in entries(3) {
                p.log(e, cx);
            }
        });
        panel.read_with(cx, |p, _| {
            assert_eq!(p.entry_count(), 3);
            assert_eq!(p.entries.front().unwrap().url, "m0");
            assert_eq!(p.entries.back().unwrap().url, "m2");
        });
    }

    #[gpui::test]
    async fn clearing_drops_the_entries_and_any_state_pointing_at_them(cx: &mut TestAppContext) {
        // A context menu left behind after a clear would index entries that
        // no longer exist.
        let panel = cx.new(ConsolePanel::new);
        panel.update(cx, |p, cx| {
            for e in entries(3) {
                p.log(e, cx);
            }
            p.context_menu = Some((2, gpui::point(gpui::px(1.0), gpui::px(1.0)), None));
            p.clear(cx);
        });
        panel.read_with(cx, |p, _| {
            assert_eq!(p.entry_count(), 0);
            assert!(
                p.context_menu.is_none(),
                "stale context menu survived clear"
            );
        });
    }

    #[gpui::test]
    async fn the_buffer_never_grows_past_its_cap(cx: &mut TestAppContext) {
        let panel = cx.new(ConsolePanel::new);
        panel.update(cx, |p, cx| {
            for e in entries(MAX_ENTRIES * 2) {
                p.log(e, cx);
                assert!(
                    p.entry_count() <= MAX_ENTRIES,
                    "cap exceeded during the run"
                );
            }
        });
        panel.read_with(cx, |p, _| {
            assert_eq!(p.entry_count(), MAX_ENTRIES);
            let front = &p.entries.front().expect("entries").url;
            assert_eq!(front, &format!("m{MAX_ENTRIES}"), "the oldest are dropped");
        });
    }

    // FIXED: the selection and the row menu named entries by index, so an
    // eviction moved both onto the next entry.
    #[gpui::test]
    async fn an_eviction_leaves_the_selection_and_menu_on_their_entry(cx: &mut TestAppContext) {
        use crate::test_support::{bind_text_keys, init_theme, painted};
        use gpui::{Modifiers, MouseButton, MouseDownEvent};

        init_theme(cx);
        bind_text_keys(cx);
        let (panel, cx) = cx.add_window_view(|_, cx| ConsolePanel::new(cx));
        panel.update(cx, |p, cx| {
            for e in entries(MAX_ENTRIES) {
                p.log(e, cx);
            }
        });
        cx.run_until_parked();
        panel.update(cx, |p, cx| {
            p.list.scroll_to(gpui::ListOffset::default());
            cx.notify();
        });
        cx.run_until_parked();
        let url = painted(cx, "console-url-1".to_string());
        let at = gpui::point(url.left() + gpui::px(2.0), url.center().y);
        cx.simulate_event(MouseDownEvent {
            position: at,
            button: MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count: 2,
            first_mouse: false,
        });
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
        cx.write_to_clipboard(gpui::ClipboardItem::new_string(String::new()));

        panel.update(cx, |p, cx| p.log(ConsoleEntry::team("new"), cx));
        cx.run_until_parked();
        panel.read_with(cx, |p, _| {
            let menu = p
                .context_menu
                .as_ref()
                .map(|(i, ..)| p.entries[*i].url.as_str());
            assert_eq!(menu, Some("m1"));
        });
        cx.simulate_keystrokes("secondary-c");
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("m1"));
    }

    #[gpui::test]
    async fn rows_copy_their_columns_by_key_and_by_menu(cx: &mut TestAppContext) {
        use crate::test_support::{bind_text_keys, drag, init_theme, painted};
        use chrono::TimeZone;
        use gpui::{Modifiers, MouseButton, px};

        init_theme(cx);
        bind_text_keys(cx);
        let (panel, cx) = cx.add_window_view(|_, cx| ConsolePanel::new(cx));
        let at = chrono::Local
            .with_ymd_and_hms(2026, 1, 2, 12, 0, 1)
            .unwrap();
        let request = |url: &str, status| ConsoleEntry {
            timestamp: at,
            protocol: "HTTP".to_string(),
            method: "GET".to_string(),
            status,
            duration_ms: 12,
            ..ConsoleEntry::extraction_error(url)
        };
        panel.update(cx, |p, cx| {
            p.log(request("https://x.test/a", 200), cx);
            p.log(
                ConsoleEntry {
                    timestamp: at,
                    ..ConsoleEntry::team("peer joined")
                },
                cx,
            );
        });
        cx.run_until_parked();

        let first = painted(cx, "console-row-0".to_string());
        let last = painted(cx, "console-url-1".to_string());
        drag(
            cx,
            gpui::point(first.left() + px(1.0), first.center().y),
            gpui::point(last.right() - px(1.0), last.center().y),
        );
        cx.simulate_keystrokes("secondary-c");
        let want = "12:00:01 HTTP GET https://x.test/a 200 12ms\n12:00:01 peer joined";
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some(want));

        cx.simulate_mouse_down(first.center(), MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        panel.read_with(cx, |p, _| {
            let selected = p
                .context_menu
                .as_ref()
                .and_then(|(_, _, text)| text.as_deref());
            assert_eq!(selected, Some(want), "the menu offers Copy");
        });
    }

    #[gpui::test]
    async fn only_the_rows_in_view_lay_out(cx: &mut TestAppContext) {
        crate::test_support::init_theme(cx);
        let (panel, cx) = cx.add_window_view(|_, cx| ConsolePanel::new(cx));
        panel.update(cx, |p, cx| {
            for e in entries(MAX_ENTRIES) {
                p.log(e, cx);
            }
        });
        cx.run_until_parked();
        let last = format!("console-row-{}", MAX_ENTRIES - 1);
        let last: &'static str = Box::leak(last.into_boxed_str());
        assert!(cx.debug_bounds(last).is_some(), "the list follows the tail");
        assert!(cx.debug_bounds("console-row-0").is_none());
    }

    // A double click on the URL used to copy it whole; it selects a word now.
    #[gpui::test]
    async fn the_row_menu_copies_the_url(cx: &mut TestAppContext) {
        use crate::test_support::{init_theme, painted};
        use gpui::{Modifiers, MouseButton};

        init_theme(cx);
        let (panel, cx) = cx.add_window_view(|_, cx| ConsolePanel::new(cx));
        panel.update(cx, |p, cx| {
            p.log(ConsoleEntry::extraction_error("https://x.test/a"), cx)
        });
        cx.run_until_parked();
        let row = painted(cx, "console-row-0".to_string());
        cx.simulate_mouse_down(row.center(), MouseButton::Right, Modifiers::none());
        cx.run_until_parked();
        let item = painted(cx, "console-ctx-url".to_string());
        cx.simulate_click(item.center(), Modifiers::none());
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(copied.as_deref(), Some("https://x.test/a"));
    }

    #[gpui::test]
    async fn the_visibility_filters_are_independent_toggles(cx: &mut TestAppContext) {
        let panel = cx.new(ConsolePanel::new);
        panel.update(cx, |p, cx| {
            p.toggle_team(cx);
            assert!(!p.show_team);
            assert!(p.show_system, "toggling team must not affect system");
            p.toggle_system(cx);
            assert!(!p.show_system);
            p.toggle_team(cx);
            assert!(p.show_team);
            assert!(!p.show_system);
        });
    }
}
