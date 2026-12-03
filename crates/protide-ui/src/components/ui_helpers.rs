use crate::components::icons::{ICON_LG, icon};
use crate::components::ui_kit::{ButtonKind, KbdStyle, bottom_bar, button, kbd, tooltip_shadow};
use crate::theme::{self, sizes, text};
use gpui::prelude::*;
use gpui::{
    App, AppContext, Div, ElementId, Entity, MouseButton, SharedString, Stateful, Window, div, px,
};
use gpui_component::input::{Escape, Input, InputState};

/// 28px icon only button: a 16px icon in the secondary text colour that
/// turns primary on a hover ground. Caller adds `.on_click()` and labels it
/// with `.tooltip(tooltip_text(..))` or `.tooltip(tooltip_keys(..))`.
pub fn icon_btn(
    id: impl Into<ElementId>,
    icon_src: &'static str,
    cx: &impl AppContext,
) -> Stateful<Div> {
    icon_btn_sized(id, icon_src, ICON_LG, cx)
}

/// An `icon_btn` whose icon is `icon_size` px, for row actions drawn
/// smaller than the toolbar's (the 12px edit environment pencil).
pub fn icon_btn_sized(
    id: impl Into<ElementId>,
    icon_src: &'static str,
    icon_size: f32,
    cx: &impl AppContext,
) -> Stateful<Div> {
    let c = theme::current(cx).colors;
    div()
        .id(id.into())
        .group("icon-btn")
        .flex_none()
        .size(px(sizes::ICON_BUTTON))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|s| s.bg(c.hover))
        .child(
            icon(icon_src, icon_size, c.text_secondary)
                .group_hover("icon-btn", |s| s.text_color(c.text_primary)),
        )
}

/// 32px neutral outline button (Save, the "..." More menu). Caller adds
/// children for icon and label and `.on_click()`.
pub fn toolbar_btn(id: impl Into<ElementId>, cx: &impl AppContext) -> Stateful<Div> {
    button(id, ButtonKind::Outline(None), cx).h(px(sizes::INPUT_MD))
}

/// A tab in a `tab_strip` or `sub_strip`, so every tab bar looks alike: 12px
/// text, secondary until hovered, primary with a 2px accent underline when
/// active. Caller adds `.on_click()` and any count chip.
pub fn tab_item(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    is_active: bool,
    cx: &impl AppContext,
) -> Stateful<Div> {
    let c = theme::current(cx).colors;
    div()
        .id(id.into())
        .flex_none()
        .h_full()
        .px(px(12.0))
        .flex()
        .items_center()
        .gap(px(6.0))
        .text_size(px(text::BODY))
        .whitespace_nowrap()
        .cursor_pointer()
        .when(is_active, |el| {
            el.text_color(c.text_primary).shadow(bottom_bar(c.accent))
        })
        .when(!is_active, |el| {
            el.text_color(c.text_secondary)
                .hover(|s| s.text_color(c.text_primary))
        })
        .child(label.into())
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

/// Tooltip view: 28px, the label and, when the action has a shortcut, its
/// kbd chips. The text is read on every render, so a tooltip still open
/// after a click shows what the click changed.
struct TooltipText {
    text: Box<dyn Fn(&App) -> SharedString>,
    keys: Option<&'static str>,
}

impl gpui::Render for TooltipText {
    fn render(&mut self, _window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        div()
            .h(px(sizes::INPUT_SM))
            .px(px(10.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .bg(c.bg_chip)
            .border_1()
            .border_color(c.border_control)
            .shadow(tooltip_shadow())
            .text_size(px(text::BODY))
            .text_color(c.text_primary)
            .whitespace_nowrap()
            .child((self.text)(cx))
            .when_some(self.keys, |el, keys| {
                el.child(kbd(keys, KbdStyle::Normal, cx))
            })
    }
}

fn tooltip_view(
    text: impl Fn(&App) -> SharedString + Clone + 'static,
    keys: Option<&'static str>,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    move |_window, cx| {
        let text = Box::new(text.clone());
        cx.new(|_| TooltipText { text, keys }).into()
    }
}

/// A tooltip builder whose text `text` computes from app state each render.
pub fn tooltip_live(
    text: impl Fn(&App) -> SharedString + Clone + 'static,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    tooltip_view(text, None)
}

/// Returns a tooltip builder closure for use with `.tooltip(tooltip_text("..."))`.
pub fn tooltip_text(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    let text: SharedString = text.into();
    tooltip_live(move |_| text.clone())
}

/// A tooltip naming the action and showing its shortcut `keys` (a GPUI
/// binding such as `secondary-shift-c`) as kbd chips.
pub fn tooltip_keys(
    text: impl Into<SharedString>,
    keys: &'static str,
) -> impl Fn(&mut Window, &mut App) -> gpui::AnyView {
    let text: SharedString = text.into();
    tooltip_view(move |_| text.clone(), Some(keys))
}

/// "1 line", "11 lines": a count with its noun, plural unless the count is one.
pub fn counted(count: usize, noun: &str) -> String {
    let s = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{s}")
}

#[cfg(test)]
mod tests {
    use super::counted;

    /// REGRESSION: a one line response read "1 lines".
    #[test]
    fn a_count_of_one_takes_the_singular() {
        assert_eq!(counted(1, "line"), "1 line");
        assert_eq!(counted(0, "line"), "0 lines");
        assert_eq!(counted(11, "line"), "11 lines");
    }
}
