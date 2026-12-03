//! The baseline once, on a plain text host: every surface built on the
//! engine inherits it.

use std::borrow::Cow;
use std::time::Duration;

use gpui::{
    Context, Entity, IntoElement, Modifiers, MouseButton, MouseDownEvent, ParentElement, Pixels,
    Point, Render, ScrollHandle, Styled, TestAppContext, TextLayout, VisualTestContext, Window,
    div, prelude::*, px,
};

use super::{
    Scroller, SelectableLines, SelectionHost, TextSelection, on_press, selection_root,
    selection_text,
};
use crate::test_support::{bind_text_keys, drag, init_theme, painted};

const LINE_H: f32 = 20.0;
const VIEW_H: f32 = 100.0;

struct PlainLines<'a>(&'a [String]);

impl SelectableLines for PlainLines<'_> {
    fn line_count(&self) -> usize {
        self.0.len()
    }

    fn line_text(&self, line: usize) -> Cow<'_, str> {
        Cow::Borrowed(&self.0[line])
    }
}

struct MockHost {
    selection: TextSelection,
    lines: Vec<String>,
    scroll: ScrollHandle,
    layouts: Vec<TextLayout>,
}

impl SelectionHost for MockHost {
    fn text_selection(&self) -> &TextSelection {
        &self.selection
    }

    fn text_selection_mut(&mut self) -> &mut TextSelection {
        &mut self.selection
    }

    fn lines(&self, _surface: usize) -> Option<Box<dyn SelectableLines + '_>> {
        Some(Box::new(PlainLines(&self.lines)))
    }

    fn scroller(&self, _surface: usize) -> Scroller {
        Scroller::Div(self.scroll.clone())
    }
}

impl Render for MockHost {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = crate::theme::current(cx).colors.clone();
        let mut layouts = Vec::new();
        let lines: Vec<_> = self
            .lines
            .iter()
            .enumerate()
            .map(|(i, line)| {
                let paint = self.selection.paint(0, i, &colors);
                let text = paint.text(line.clone(), 0);
                layouts.push(text.layout().clone());
                paint
                    .track(div())
                    .debug_selector(move || format!("line-{i}"))
                    .h(px(LINE_H))
                    .child(text)
            })
            .collect();
        self.layouts = layouts;
        selection_root(&self.selection, cx).size_full().child(
            div()
                .id("lines")
                .debug_selector(|| "lines".to_string())
                .w_full()
                .h(px(VIEW_H))
                .overflow_scroll()
                .track_scroll(&self.scroll)
                .on_mouse_down(MouseButton::Left, on_press(0, cx))
                .children(lines),
        )
    }
}

fn host<'a>(
    cx: &'a mut TestAppContext,
    lines: &[&str],
) -> (Entity<MockHost>, &'a mut VisualTestContext) {
    init_theme(cx);
    bind_text_keys(cx);
    let lines = lines.iter().map(|line| line.to_string()).collect();
    let (host, cx) = cx.add_window_view(|_, cx| MockHost {
        selection: TextSelection::new(Some(0), cx),
        lines,
        scroll: ScrollHandle::new(),
        layouts: Vec::new(),
    });
    cx.run_until_parked();
    (host, cx)
}

fn start(cx: &mut VisualTestContext, line: usize) -> Point<Pixels> {
    let bounds = painted(cx, format!("line-{line}"));
    gpui::point(bounds.left() + px(1.0), bounds.center().y)
}

fn end(cx: &mut VisualTestContext, line: usize) -> Point<Pixels> {
    let bounds = painted(cx, format!("line-{line}"));
    gpui::point(bounds.right() - px(1.0), bounds.center().y)
}

/// A point `fraction` of the way across the last character of `line`, as
/// painted.
fn in_last_char(
    host: &Entity<MockHost>,
    cx: &mut VisualTestContext,
    line: usize,
    fraction: f32,
) -> Point<Pixels> {
    host.read_with(cx, |host, _| {
        let (text, layout) = (&host.lines[line], &host.layouts[line]);
        let last = text.char_indices().last().map_or(0, |(at, _)| at);
        let from = layout.position_for_index(last).expect("painted");
        let to = layout.position_for_index(text.len()).expect("painted");
        let y = from.y + layout.line_height() / 2.0;
        gpui::point(from.x + (to.x - from.x) * fraction, y)
    })
}

fn press(cx: &mut VisualTestContext, at: Point<Pixels>, clicks: usize, modifiers: Modifiers) {
    cx.simulate_event(MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        modifiers,
        click_count: clicks,
        first_mouse: false,
    });
    cx.simulate_mouse_up(at, MouseButton::Left, modifiers);
    cx.run_until_parked();
}

fn selected(host: &Entity<MockHost>, cx: &mut VisualTestContext) -> Option<String> {
    host.read_with(cx, |host, _| selection_text(host))
}

const TEXT: [&str; 4] = ["zero", "one two", "alpha beta_gamma", "three"];

#[gpui::test]
async fn a_drag_selects_across_lines(cx: &mut TestAppContext) {
    let (host, cx) = host(cx, &TEXT);
    let (from, to) = (start(cx, 1), end(cx, 2));
    drag(cx, from, to);
    assert_eq!(
        selected(&host, cx).as_deref(),
        Some("one two\nalpha beta_gamma")
    );
}

// FIXED: hit testing took the character under the pointer, so a drag
// ending over the right half of the last character left it out.
#[gpui::test]
async fn a_drag_ends_on_the_nearest_character_boundary(cx: &mut TestAppContext) {
    let (host, cx) = host(cx, &["one two", "名前"]);
    for (line, past, before) in [(0, "one two", "one tw"), (1, "名前", "名")] {
        for (fraction, want) in [(0.75, past), (0.25, before)] {
            let (from, to) = (start(cx, line), in_last_char(&host, cx, line, fraction));
            drag(cx, from, to);
            let got = selected(&host, cx);
            assert_eq!(got.as_deref(), Some(want), "line {line} at {fraction}");
        }
    }
}

#[gpui::test]
async fn a_click_clears_the_selection(cx: &mut TestAppContext) {
    let (host, cx) = host(cx, &TEXT);
    let (from, to) = (start(cx, 1), end(cx, 2));
    drag(cx, from, to);
    let at = start(cx, 3);
    press(cx, at, 1, Modifiers::none());
    assert_eq!(selected(&host, cx), None);
}

#[gpui::test]
async fn a_shift_click_extends_from_the_click_before_it(cx: &mut TestAppContext) {
    let (host, cx) = host(cx, &TEXT);
    let at = start(cx, 1);
    press(cx, at, 1, Modifiers::none());
    let to = end(cx, 3);
    press(cx, to, 1, Modifiers::shift());
    assert_eq!(
        selected(&host, cx).as_deref(),
        Some("one two\nalpha beta_gamma\nthree")
    );
}

#[gpui::test]
async fn a_double_click_selects_the_word_under_it(cx: &mut TestAppContext) {
    let (host, cx) = host(cx, &TEXT);
    let at = end(cx, 2);
    press(cx, at, 2, Modifiers::none());
    assert_eq!(selected(&host, cx).as_deref(), Some("beta_gamma"));
}

#[gpui::test]
async fn a_triple_click_selects_the_line_and_a_drag_extends_by_lines(cx: &mut TestAppContext) {
    let (host, cx) = host(cx, &TEXT);
    let at = end(cx, 1);
    press(cx, at, 3, Modifiers::none());
    assert_eq!(selected(&host, cx).as_deref(), Some("one two"));

    cx.simulate_event(MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        modifiers: Modifiers::none(),
        click_count: 3,
        first_mouse: false,
    });
    let to = start(cx, 2);
    cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        selected(&host, cx).as_deref(),
        Some("one two\nalpha beta_gamma")
    );
}

#[gpui::test]
async fn a_drag_past_the_bottom_edge_scrolls(cx: &mut TestAppContext) {
    let many: Vec<String> = (0..30).map(|i| format!("line {i}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let (host, cx) = host(cx, &many);
    let view = cx.debug_bounds("lines").expect("the scroll view");
    let from = start(cx, 1);
    drag(cx, from, gpui::point(from.x, view.bottom() + px(LINE_H)));
    let offset = host.read_with(cx, |host, _| host.scroll.offset().y);
    assert!(offset < px(0.0), "the view scrolled: {offset:?}");
}

// FIXED: autoscroll ran only on mouse moves, so a mouse held still past
// the edge stopped scrolling.
#[gpui::test]
async fn a_drag_held_still_past_the_edge_keeps_scrolling(cx: &mut TestAppContext) {
    let many: Vec<String> = (0..30).map(|i| format!("line {i}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    let (host, cx) = host(cx, &many);
    let view = cx.debug_bounds("lines").expect("the scroll view");
    let from = start(cx, 1);
    let past = gpui::point(from.x, view.bottom() + px(LINE_H));
    let offset = |cx: &mut VisualTestContext| host.read_with(cx, |host, _| host.scroll.offset().y);

    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(past, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
    let moved = offset(cx);
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    let held = offset(cx);
    assert!(
        held < moved,
        "held still, it kept scrolling: {held:?} vs {moved:?}"
    );

    cx.simulate_mouse_up(past, MouseButton::Left, Modifiers::none());
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert_eq!(offset(cx), held, "the release stopped it");
}

#[gpui::test]
async fn select_all_copy_and_escape_work_from_the_keyboard(cx: &mut TestAppContext) {
    let (host, cx) = host(cx, &TEXT);
    let at = start(cx, 0);
    press(cx, at, 1, Modifiers::none());

    cx.simulate_keystrokes("secondary-a");
    let all = TEXT.join("\n");
    assert_eq!(selected(&host, cx).as_deref(), Some(all.as_str()));

    cx.simulate_keystrokes("secondary-c");
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some(all.as_str()));

    cx.simulate_keystrokes("escape");
    assert_eq!(selected(&host, cx), None);
}

#[gpui::test]
async fn a_selection_survives_lines_added_below_it(cx: &mut TestAppContext) {
    let (host, cx) = host(cx, &TEXT);
    let (from, to) = (start(cx, 0), end(cx, 1));
    drag(cx, from, to);
    host.update(cx, |host, cx| {
        host.lines.push("four".to_string());
        cx.notify();
    });
    cx.run_until_parked();
    assert_eq!(selected(&host, cx).as_deref(), Some("zero\none two"));
}
