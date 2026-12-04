//! Scripts tab rendering for RequestPanel

use crate::components::code_editor;
use gpui::{
    App, Axis, Context, Div, Entity, FontWeight, Hsla, IntoElement, MouseDownEvent, MouseMoveEvent,
    ParentElement, Role, Stateful, Styled, div, prelude::*, px,
};
use gpui_component::input::InputState;

use super::RequestPanel;
use crate::components::icons::{
    ICON_CHECK, ICON_CHEVRON_DOWN, ICON_CHEVRON_LEFT, ICON_CHEVRON_RIGHT, ICON_SM, icon,
};
use crate::components::ui_kit::{resize_handle, tooltip_text};
use crate::theme::{self, text};

/// Smallest editor height that still shows a few lines when every section is open.
const SCRIPT_MIN_H: f32 = 120.0;

/// Collapsible header shared by the three script sections. Caller adds .on_click().
fn script_header(
    id: &'static str,
    open: bool,
    (badge_icon, badge_color): (&'static str, Hsla),
    title: &'static str,
    hint: &'static str,
    cx: &App,
) -> Stateful<Div> {
    let c = theme::current(cx).colors;
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(title)
        .aria_expanded(open)
        .h(px(36.0))
        .flex_shrink_0()
        .w_full()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .border_b_1()
        .border_color(c.border_control.opacity(0.6))
        .cursor_pointer()
        .hover(|s| s.bg(c.hover))
        .child(icon(
            if open {
                ICON_CHEVRON_DOWN
            } else {
                ICON_CHEVRON_RIGHT
            },
            ICON_SM,
            c.text_muted,
        ))
        .child(
            div()
                .flex_none()
                .size(px(18.0))
                .bg(badge_color.opacity(0.15))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(badge_icon, ICON_SM, badge_color)),
        )
        .child(
            div()
                .text_size(px(text::BODY))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.text_primary)
                .child(title),
        )
        .child(
            div()
                .text_size(px(text::META))
                .text_color(c.text_muted)
                .child(hint),
        )
}

/// An editor that fills the free space (`height` None) or keeps `height`.
fn script_editor(state: &Entity<InputState>, label: &'static str, height: Option<f32>) -> Div {
    div()
        .w_full()
        .overflow_hidden()
        .map(|el| match height {
            Some(h) => el.h(px(h)).flex_shrink_0(),
            None => el.flex_1().min_h(px(SCRIPT_MIN_H)),
        })
        .child(code_editor(state, label))
}

/// The two script sections whose height a drag can change.
#[derive(Clone, Copy)]
enum Resizable {
    Pre,
    Post,
}

impl Resizable {
    fn id(self) -> &'static str {
        match self {
            Self::Pre => "drag-script-pre",
            Self::Post => "drag-script-post",
        }
    }

    fn overlay_id(self) -> &'static str {
        match self {
            Self::Pre => "drag-script-pre-overlay",
            Self::Post => "drag-script-post-overlay",
        }
    }

    fn pref(self) -> &'static str {
        match self {
            Self::Pre => "request.script_pre_h",
            Self::Post => "request.script_post_h",
        }
    }

    /// The drag in progress (start y, start height) and the section height.
    fn state(self, p: &mut RequestPanel) -> (&mut Option<(f32, f32)>, &mut f32) {
        match self {
            Self::Pre => (&mut p.drag_script_pre, &mut p.script_pre_h),
            Self::Post => (&mut p.drag_script_post, &mut p.script_post_h),
        }
    }
}

impl RequestPanel {
    pub(super) fn render_scripts_tab(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let c = theme::current(cx).colors;
        let open_count = self.script_pre_open as usize
            + self.script_post_open as usize
            + self.script_tests_open as usize;
        let single_open = open_count == 1;
        let height = |h: f32| (!single_open).then_some(h);

        div()
            .id("scripts-tab")
            .w_full()
            .min_h_full()
            .relative()
            .flex()
            .flex_col()
            .child(
                script_header(
                    "script-pre-header",
                    self.script_pre_open,
                    (ICON_CHEVRON_RIGHT, c.info),
                    "Pre Script",
                    "Runs before sending the request",
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.script_pre_open = !this.script_pre_open;
                    cx.notify();
                })),
            )
            .when(self.script_pre_open, |el| {
                el.child(script_editor(
                    &self.pre_script_editor,
                    "Pre Script",
                    height(self.script_pre_h),
                ))
                .when(!single_open, |el| {
                    el.child(self.script_resize_handle(Resizable::Pre, cx))
                })
            })
            .child(
                script_header(
                    "script-post-header",
                    self.script_post_open,
                    (ICON_CHEVRON_LEFT, c.success),
                    "Post Script",
                    "Runs after receiving response",
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.script_post_open = !this.script_post_open;
                    cx.notify();
                })),
            )
            .when(self.script_post_open, |el| {
                el.child(script_editor(
                    &self.post_script_editor,
                    "Post Script",
                    height(self.script_post_h),
                ))
                .when(!single_open, |el| {
                    el.child(self.script_resize_handle(Resizable::Post, cx))
                })
            })
            .child(
                script_header(
                    "script-tests-header",
                    self.script_tests_open,
                    (ICON_CHECK, c.accent),
                    "Tests",
                    "Test assertions using expect()",
                    cx,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.script_tests_open = !this.script_tests_open;
                    cx.notify();
                })),
            )
            .when(self.script_tests_open, |el| {
                el.child(script_editor(&self.tests_editor, "Tests", None))
            })
            .when(self.drag_script_pre.is_some(), |el| {
                el.child(Self::script_drag_overlay(Resizable::Pre, cx))
            })
            .when(self.drag_script_post.is_some(), |el| {
                el.child(Self::script_drag_overlay(Resizable::Post, cx))
            })
            .into_any_element()
    }

    /// The 4px handle under a section's editor; a press starts a resize.
    fn script_resize_handle(&mut self, pane: Resizable, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = theme::current(cx).colors;
        let active = pane.state(self).0.is_some();
        resize_handle(pane.id(), "Resize script", Axis::Vertical, active, cx)
            .when(!active, |el| el.bg(c.bg_tertiary))
            .tooltip(tooltip_text("Drag to resize"))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, _| {
                    let (drag, h) = pane.state(this);
                    *drag = Some((f32::from(event.position.y), *h));
                }),
            )
    }

    /// Covers the tab while a resize is under way so the pointer never
    /// escapes into an editor; releasing saves the height.
    fn script_drag_overlay(pane: Resizable, cx: &mut Context<Self>) -> impl IntoElement {
        gpui::deferred(
            div()
                .id(pane.overlay_id())
                .absolute()
                .inset_0()
                .cursor_row_resize()
                .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                    let (drag, h) = pane.state(this);
                    if let Some((start_y, start_h)) = *drag {
                        let delta = f32::from(event.position.y) - start_y;
                        *h = (start_h + delta).clamp(60.0, 600.0);
                        cx.notify();
                    }
                }))
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        let (drag, h) = pane.state(this);
                        *drag = None;
                        crate::prefs::set_f32(pane.pref(), *h);
                        cx.notify();
                    }),
                ),
        )
        .with_priority(2)
    }
}

#[cfg(test)]
mod tests {
    use super::super::a11y_tests::named;
    use super::script_header;
    use gpui::{Role, TestAppContext, hsla};

    #[gpui::test]
    fn a_script_header_reports_whether_it_is_open(cx: &mut TestAppContext) {
        crate::test_support::init_theme(cx);
        cx.update(|cx| {
            let badge = ("", hsla(0.0, 0.0, 0.0, 1.0));
            for open in [true, false] {
                let header = script_header("h", open, badge, "Tests", "", cx);
                assert_eq!(
                    named(&header, Role::Button, "Tests").is_expanded(),
                    Some(open)
                );
            }
        });
    }
}
