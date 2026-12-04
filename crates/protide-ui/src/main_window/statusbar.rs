use super::shortcuts::CONSOLE_KEYS;
use super::*;
use crate::components::ui_kit::{count_chip, status_dot, tooltip_keys};
use crate::panels::format_size;
use crate::theme::{MONO_FONT, sizes, text};
use gpui::{
    Context, FontWeight, IntoElement, ParentElement, Role, SharedString, Styled, Toggled, div,
    prelude::*, px,
};

impl MainWindow {
    /// The 26px status bar: environment, protocol, last response and the
    /// console toggle.
    pub(super) fn render_status_bar(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::current(cx);
        let c = &theme.colors;

        let request = self.request_panel.read(cx);
        let protocol = request.mode_label();
        let response = self.response_panel.read(cx);
        let (summary, failed) = response_summary(
            request.shows_response_panel(),
            response.is_loading(),
            response.last_error().is_some(),
            response
                .last_response_summary()
                .map(|(status, _, time_ms, size)| (status, time_ms, size)),
        );
        let tone = if failed { c.error } else { c.text_secondary };
        let env = self.explorer.read(cx).env_state().active();
        let env_dot = status_dot(6.0, c.accent, env.is_some());
        let env_name: SharedString = env.map_or("No Environment".into(), |e| e.name.clone().into());

        let console_on = self.dock_open && self.dock_tab == DockTab::Console;
        let count = self.console_panel.read(cx).entry_count();

        div()
            .id("status-bar")
            .h(px(sizes::STATUS_BAR))
            .w_full()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.0))
            .pl(px(12.0))
            .pr(px(6.0))
            .border_t_1()
            .border_color(c.border)
            .text_size(px(text::META))
            .text_color(c.text_secondary)
            .whitespace_nowrap()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(env_dot)
                    .child(env_name),
            )
            .child(div().w(px(1.0)).h(px(10.0)).bg(c.border_control))
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.method_color(protocol))
                    .child(protocol),
            )
            .child(
                div()
                    .font_family(MONO_FONT)
                    .text_color(tone)
                    .child(SharedString::from(summary)),
            )
            .child(div().flex_1())
            .child(
                div()
                    .id("toggle-console-btn")
                    .role(Role::Switch)
                    .aria_label("Console")
                    .aria_toggled(Toggled::from(console_on))
                    .debug_selector(|| "toggle-console-btn".to_string())
                    .h(px(22.0))
                    .px(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .cursor_pointer()
                    .when(console_on, |el| {
                        el.text_color(c.accent).bg(c.accent.opacity(0.12))
                    })
                    .when(!console_on, |el| el.hover(|s| s.bg(c.hover)))
                    .tooltip(tooltip_keys("Toggle console", CONSOLE_KEYS))
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_dock(DockTab::Console, cx)))
                    .child("Console")
                    .when(count > 0, |el| {
                        el.child(count_chip(
                            count.to_string(),
                            console_on.then_some(c.accent),
                            cx,
                        ))
                    }),
            )
    }
}

/// The status bar's response summary and whether it reports a failure. A
/// WebSocket or Socket.IO request has no response panel, so an HTTP
/// response left from before the protocol changed is not summarised.
fn response_summary(
    shows_response: bool,
    loading: bool,
    failed: bool,
    last: Option<(u16, u64, usize)>,
) -> (String, bool) {
    if !shows_response {
        return ("Ready".into(), false);
    }
    if loading {
        return ("Sending…".into(), false);
    }
    if failed {
        return ("Request failed".into(), true);
    }
    match last {
        Some((status, time_ms, size)) => (
            format!("{status} · {time_ms}ms · {}", format_size(size)),
            false,
        ),
        None => ("Ready".into(), false),
    }
}

#[cfg(test)]
mod tests {
    use super::response_summary;

    /// REGRESSION: switching an answered HTTP request to WebSocket kept
    /// "404 · 2ms · 22 B" in the status bar though no response is shown.
    #[test]
    fn a_protocol_without_a_response_panel_reads_ready() {
        let last = Some((404, 2, 22));
        assert_eq!(response_summary(false, false, false, last).0, "Ready");
        assert_eq!(
            response_summary(true, false, false, last).0,
            "404 · 2ms · 22 B"
        );
    }
}
