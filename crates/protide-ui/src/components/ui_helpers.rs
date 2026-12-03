use crate::components::icons::{ICON_MD, ICON_SM, icon};
use crate::theme;
use gpui::prelude::*;
use gpui::{
    App, AppContext, Div, ElementId, Entity, MouseButton, SharedString, Stateful, Window, div, px,
};
use gpui_component::input::{Escape, Input, InputState};

/// 22px icon-only button. Icon is dim text colour normally, full on hover.
/// Caller adds .on_click() and optionally .tooltip().
pub fn icon_btn(
    id: impl Into<ElementId>,
    icon_src: &'static str,
    cx: &impl AppContext,
) -> Stateful<Div> {
    let theme = theme::current(cx);
    div()
        .id(id.into())
        .size(px(22.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(theme.colors.bg_tertiary))
        .child(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.45)
                .hover(|s| s.opacity(1.0))
                .child(icon(icon_src, ICON_MD, theme.colors.text_primary)),
        )
}

/// 18×18px ghost icon button for use inside ActionRow actions.
/// Caller adds .on_click().
pub fn ghost_action_btn(
    id: impl Into<ElementId>,
    icon_src: &'static str,
    cx: &impl AppContext,
) -> Stateful<Div> {
    let theme = theme::current(cx);
    div()
        .id(id.into())
        .size(px(18.0))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(theme.colors.bg_elevated))
        .child(
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.45)
                .hover(|s| s.opacity(1.0))
                .child(icon(icon_src, ICON_SM, theme.colors.text_primary)),
        )
}

/// Compact labeled toolbar button (border, 11px text, subtle hover).
/// Caller adds .child() for icon/label and .on_click().
pub fn toolbar_btn(id: impl Into<ElementId>, cx: &impl AppContext) -> Stateful<Div> {
    let theme = theme::current(cx);
    div()
        .id(id.into())
        .h(px(32.0))
        .px(px(10.0))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(4.0))
        .text_size(px(11.0))
        .text_color(theme.colors.text_secondary)
        .border_1()
        .border_color(theme.colors.border)
        .cursor_pointer()
        .hover(|s| {
            s.bg(theme.colors.bg_tertiary)
                .border_color(theme.colors.text_muted)
        })
}

/// Underlined tab used by every tab bar, so request and response tabs look alike.
/// Caller adds .on_click() and any badge.
pub fn tab_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_active: bool,
    cx: &impl AppContext,
) -> Stateful<Div> {
    let theme = theme::current(cx);
    div()
        .id(id.into())
        .h_full()
        .px(px(16.0))
        .flex()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .border_b_2()
        .when(is_active, |el| el.border_color(theme.colors.accent))
        .when(!is_active, |el| {
            el.border_color(gpui::transparent_black())
                .hover(|s| s.bg(theme.colors.hover_overlay))
        })
        .child(
            div()
                .text_size(px(13.0))
                .font_weight(if is_active {
                    gpui::FontWeight::MEDIUM
                } else {
                    gpui::FontWeight::NORMAL
                })
                .text_color(if is_active {
                    theme.colors.text_primary
                } else {
                    theme.colors.text_secondary
                })
                .child(label.into()),
        )
}

/// Input set in the mono font, for every code editor and text body view.
pub fn code_input(state: &Entity<InputState>) -> Input {
    Input::new(state)
        .font_family(theme::MONO_FONT)
        .text_size(px(theme::CODE_FONT_SIZE))
}

/// A read only viewer of `state`. A disabled input drops the I-beam and
/// lets Escape pass its selection by, so both come back here. Its right
/// click opens the input's own menu, which offers Copy, and goes no
/// further so no menu around it opens too.
pub fn read_only_input(state: &Entity<InputState>) -> Div {
    let escaped = state.clone();
    div()
        .debug_selector(|| "read-only-input".to_string())
        .size_full()
        .cursor_text()
        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
        .on_action(move |_: &Escape, window, cx| {
            escaped.update(cx, |state, cx| {
                if state.selected_range().is_empty() {
                    cx.propagate();
                } else {
                    state.unselect(window, cx);
                }
            });
        })
        .child(code_input(state).disabled(true).appearance(false).h_full())
}

/// Simple text tooltip view. The text is read on every render, so a tooltip
/// still open after a click shows what the click changed.
struct TooltipText(Box<dyn Fn(&App) -> SharedString>);

impl gpui::Render for TooltipText {
    fn render(&mut self, _window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let theme = theme::current(cx);
        let text = (self.0)(cx);
        div()
            .px(px(8.0))
            .py(px(3.0))
            .bg(theme.colors.bg_elevated)
            .border_1()
            .border_color(theme.colors.border)
            .text_size(px(11.0))
            .text_color(theme.colors.text_primary)
            .child(text)
    }
}

/// A tooltip builder whose text `text` computes from app state each render.
pub fn tooltip_live(
    text: impl Fn(&App) -> SharedString + Clone + 'static,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    move |_window, cx| {
        let text = text.clone();
        cx.new(|_| TooltipText(Box::new(text))).into()
    }
}

/// Returns a tooltip builder closure for use with `.tooltip(tooltip_text("..."))`.
pub fn tooltip_text(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    let text: SharedString = text.into();
    tooltip_live(move |_| text.clone())
}
