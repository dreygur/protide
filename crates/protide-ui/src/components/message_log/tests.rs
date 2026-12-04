//! The log on its own, with entries that are only a body.

use gpui::{
    Entity, Modifiers, MouseButton, MouseDownEvent, Pixels, Point, ScrollDelta, ScrollWheelEvent,
    TestAppContext, VisualTestContext, px,
};

use super::{HeaderItem, LogEntry, MessageLog, Tint, meta_label};
use crate::components::selection::selection_text;
use crate::test_support::{bind_text_keys, drag, init_theme, painted};

/// Ahead of every selector this log draws.
const PREFIX: &str = "log";

struct MockEntry(String);

impl LogEntry for MockEntry {
    const EMPTY: &'static str = "Nothing yet.";

    fn body(&self) -> &str {
        &self.0
    }

    fn header(&self) -> Vec<HeaderItem> {
        vec![meta_label("Received".to_string())]
    }

    fn card_tint(&self) -> Option<Tint> {
        None
    }
}

type Log = Entity<MessageLog<MockEntry>>;

fn log_with<'a>(cx: &'a mut TestAppContext, body: &str) -> (Log, &'a mut VisualTestContext) {
    init_theme(cx);
    bind_text_keys(cx);
    let body = body.to_string();
    let (log, cx) = cx.add_window_view(|_, cx| MessageLog::new(PREFIX, cx));
    log.update(cx, |log, cx| log.push(vec![MockEntry(body)], cx));
    cx.run_until_parked();
    (log, cx)
}

fn press(cx: &mut VisualTestContext, at: Point<Pixels>, clicks: usize) {
    cx.simulate_event(MouseDownEvent {
        position: at,
        button: MouseButton::Left,
        modifiers: Modifiers::none(),
        click_count: clicks,
        first_mouse: false,
    });
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    cx.run_until_parked();
}

fn selected(log: &Log, cx: &mut VisualTestContext) -> Option<String> {
    log.read_with(cx, |log, _| selection_text(log))
}

// FIXED: a fold row folded on every click, so the second click of a double
// click and the end of a drag folded the block and cleared what they had
// just selected.
#[gpui::test]
async fn a_double_click_or_drag_on_a_fold_row_never_folds(cx: &mut TestAppContext) {
    // Rows: { / "user": { / "id": 1 / } / }
    let (log, cx) = log_with(cx, r#"{"user":{"id":1}}"#);
    let row = painted(cx, format!("{PREFIX}-json-0-2"));
    // Past the one indent guide and the chevron, inside "user".
    let at = gpui::point(row.left() + px(52.0), row.center().y);
    let open = |cx: &mut VisualTestContext| cx.debug_bounds("log-json-0-3").is_some();

    press(cx, at, 2);
    assert_eq!(selected(&log, cx).as_deref(), Some("user"));
    assert!(open(cx), "a double click left the block open");

    drag(cx, at, gpui::point(row.right() - px(1.0), row.center().y));
    assert!(selected(&log, cx).is_some());
    assert!(open(cx), "a drag left the block open");
}

// FIXED: a long text body copied the clipped text drawn on screen, with
// its "bytes hidden" line, instead of the message received.
#[gpui::test]
async fn select_all_on_a_long_text_body_copies_all_of_it(cx: &mut TestAppContext) {
    let body = "a".repeat(20_000);
    let (log, cx) = log_with(cx, &body);
    let line = painted(cx, format!("{PREFIX}-text-0-0"));

    press(cx, gpui::point(line.left() + px(1.0), line.center().y), 1);
    cx.simulate_keystrokes("secondary-a");
    assert_eq!(selected(&log, cx).map(|text| text.len()), Some(body.len()));
}

/// Baseline: a selection survives the list scrolling its rows away and back.
#[gpui::test]
async fn a_selection_survives_scrolling_the_log(cx: &mut TestAppContext) {
    let (log, cx) = log_with(cx, "first message");
    let last = 200;
    log.update(cx, |log, cx| {
        let more = (0..last)
            .map(|i| MockEntry(format!("message {i}")))
            .collect();
        log.push(more, cx);
    });
    cx.run_until_parked();
    let selector = format!("{PREFIX}-text-{last}-0");
    let line = painted(cx, selector.clone());
    press(cx, gpui::point(line.left() + px(1.0), line.center().y), 2);
    let before = selected(&log, cx);
    assert!(before.is_some());

    let wheel = |cx: &mut VisualTestContext, dy: f32| {
        cx.simulate_event(ScrollWheelEvent {
            position: line.center(),
            delta: ScrollDelta::Pixels(gpui::point(px(0.0), px(dy))),
            ..Default::default()
        });
        cx.run_until_parked();
    };

    wheel(cx, 100_000.0);
    let gone = cx.debug_bounds(Box::leak(selector.into_boxed_str()));
    assert!(gone.is_none(), "the selected row scrolled away");
    wheel(cx, -100_000.0);
    assert_eq!(selected(&log, cx), before);
}
