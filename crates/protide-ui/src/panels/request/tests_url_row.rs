//! The URL row (contract C1) is drawn by the window above the panel, so these
//! tests host it the same way: `render_url_row` over the panel itself.

use super::RequestPanel;
use crate::panels::request_types::HttpMethod;
use crate::panels::response::ResponsePanel;
use crate::test_support::init_theme;
use gpui::{
    AppContext, Context, Entity, IntoElement, Modifiers, ParentElement, Render, Styled,
    TestAppContext, VisualTestContext, Window, div,
};
use protide_core::execution::CancelToken;
use protide_core::execution::ws::TungsteniteExecutor;

type TestPanel = RequestPanel<TungsteniteExecutor>;

/// Draws the URL row above the panel, as the main window does.
struct UrlRowHost(Entity<TestPanel>);

impl Render for UrlRowHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row = self.0.update(cx, |p, cx| p.render_url_row(window, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(row)
            .child(self.0.clone())
    }
}

/// A window holding a panel under its URL row.
pub(super) fn with_url_row(cx: &mut TestAppContext) -> (Entity<TestPanel>, &mut VisualTestContext) {
    init_theme(cx);
    let (host, cx) = cx.add_window_view(|window, cx| {
        let response_panel = cx.new(|cx| ResponsePanel::new(window, cx));
        UrlRowHost(cx.new(|cx| TestPanel::new(window, cx, response_panel)))
    });
    cx.run_until_parked();
    let panel = host.read_with(cx, |h, _| h.0.clone());
    (panel, cx)
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"));
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.run_until_parked();
}

#[gpui::test]
async fn the_more_menu_opens_import_and_closes(cx: &mut TestAppContext) {
    let (panel, cx) = with_url_row(cx);
    click(cx, "more-button");
    panel.read_with(cx, |p, _| assert!(p.more_menu_open));
    click(cx, "more-import");
    panel.read_with(cx, |p, _| {
        assert!(p.import_modal_open, "Import moved into the More menu");
        assert!(!p.more_menu_open);
    });
}

#[gpui::test]
async fn a_click_outside_an_open_menu_closes_it_and_goes_no_further(cx: &mut TestAppContext) {
    let (panel, cx) = with_url_row(cx);
    click(cx, "mode-selector");
    click(cx, "send-button");
    panel.read_with(cx, |p, _| {
        assert!(!p.mode_dropdown_open);
        assert!(!p.is_loading(), "the click only closed the menu");
    });
}

/// REGRESSION: the custom method field matched the key "return", which GPUI
/// never sends, so Enter did nothing.
#[gpui::test]
async fn enter_in_the_custom_method_field_selects_it(cx: &mut TestAppContext) {
    let (panel, cx) = with_url_row(cx);
    click(cx, "method-selector");
    click(cx, "custom-method-input");
    cx.simulate_keystrokes("p u r g e enter");
    panel.read_with(cx, |p, _| {
        assert_eq!(p.method, HttpMethod::Custom("PURGE".into()));
        assert!(!p.method_dropdown_open);
    });
}

#[gpui::test]
async fn send_turns_into_cancel_while_busy_and_cancels(cx: &mut TestAppContext) {
    let (panel, cx) = with_url_row(cx);
    panel.update(cx, |p, cx| {
        p.in_flight = Some(CancelToken::default());
        cx.notify();
    });
    cx.run_until_parked();
    click(cx, "send-button");
    panel.read_with(cx, |p, _| assert!(!p.is_loading()));
}
