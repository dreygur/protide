use super::*;
use crate::components::read_only_code;
use crate::components::ui_kit::{ButtonKind, button, icon_btn, tooltip_text};
use crate::theme::{sizes, text};
use gpui::{
    Context, FontWeight, IntoElement, ParentElement, Role, SharedString, Styled, div, prelude::*,
    px,
};
use protide_core::codegen::Language;

impl MainWindow {
    pub(super) fn render_codegen_panel(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::current(cx);
        let panel = self.request_panel.read(cx);
        let editor = read_only_code(&panel.codegen_editor, "Generated code");
        let current_lang = panel.codegen_language;
        let width = self.codegen_panel_width;

        div()
            .id("codegen-panel")
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .bg(theme.colors.bg_secondary)
            .border_l_1()
            .border_color(theme.colors.border)
            .child(
                div()
                    .h(px(sizes::TOOLBAR))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(theme.colors.border)
                    .child(
                        div()
                            .id("codegen-tabs")
                            .role(Role::TabList)
                            .aria_label("Language")
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .flex_1()
                            .children(Language::all().iter().map(|&lang| {
                                let label = lang.name();
                                let is_active = lang == current_lang;
                                div()
                                    .id(SharedString::from(format!("codegen-tab-{}", label)))
                                    .role(Role::Tab)
                                    .aria_label(label)
                                    .aria_selected(is_active)
                                    .px(px(8.0))
                                    .py(px(3.0))
                                    .text_size(px(text::META))
                                    .font_weight(FontWeight::MEDIUM)
                                    .cursor_pointer()
                                    .when(is_active, |el| {
                                        el.bg(theme.colors.accent.opacity(0.15))
                                            .text_color(theme.colors.accent)
                                            .border_1()
                                            .border_color(theme.colors.accent.opacity(0.3))
                                    })
                                    .when(!is_active, |el| {
                                        el.text_color(theme.colors.text_secondary)
                                            .border_1()
                                            .border_color(gpui::transparent_black())
                                            .hover(|s| {
                                                s.bg(theme.colors.hover)
                                                    .text_color(theme.colors.text_primary)
                                            })
                                    })
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.request_panel.update(cx, |panel, cx| {
                                            panel.generate_code(lang, window, cx)
                                        });
                                    }))
                                    .child(label)
                            })),
                    )
                    .child(
                        button("codegen-copy", "Copy code", ButtonKind::Secondary, cx)
                            .px(px(10.0))
                            .gap(px(4.0))
                            .text_size(px(text::META))
                            .text_color(theme.colors.text_secondary)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.request_panel
                                    .update(cx, |panel, cx| panel.copy_generated_code(cx));
                            }))
                            .child(icon(ICON_COPY, ICON_SM, theme.colors.text_secondary))
                            .child("Copy"),
                    )
                    .child(
                        icon_btn("codegen-close", "Close code panel", ICON_CLOSE, cx)
                            .tooltip(tooltip_text("Close code panel"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.request_panel
                                    .update(cx, |panel, cx| panel.close_codegen_panel(cx));
                            })),
                    ),
            )
            .child(div().flex_1().overflow_hidden().child(editor))
    }
}
