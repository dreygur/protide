use super::select::{BODY, DESCRIPTION, HEADER_KEY, HEADER_VALUE, NAME, URL};
use super::{Detail, DocsPanel, NO_REQUESTS};
use crate::components::selection::{selectable, surface_of};
use crate::theme::{self, text as type_scale};
use gpui::{Context, FontWeight, ParentElement, Styled, div, prelude::*, px};

impl DocsPanel {
    pub(super) fn render_detail_inner(
        &self,
        detail: &Detail,
        cx: &Context<Self>,
    ) -> gpui::AnyElement {
        let theme = theme::current(cx);
        let c = &theme.colors;
        let req = match &detail.request {
            Ok(req) => req,
            Err(message) => {
                let color = match *message {
                    NO_REQUESTS => c.text_muted,
                    _ => c.error,
                };
                return div()
                    .p(px(16.0))
                    .text_size(px(type_scale::BODY))
                    .text_color(color)
                    .child(*message)
                    .into_any();
            }
        };
        let path = &detail.path;
        let name = req.meta.name.clone().unwrap_or_else(|| {
            path.file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default()
        });
        let method = req.method.as_str().to_string();
        let method_color = theme.method_color(&method);
        let headers: Vec<_> = req.headers.iter().filter(|h| h.enabled).collect();
        let section_label = |label: &'static str| {
            div()
                .text_size(px(type_scale::META))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(c.text_soft)
                .child(label)
        };
        let text = |site: u8, row: usize, value: String| {
            selectable(&self.selection, surface_of(site, row), value, cx)
        };

        div()
            .w_full()
            .flex()
            .flex_col()
            .p(px(16.0))
            .gap(px(12.0))
            .child(
                div()
                    .text_size(px(type_scale::ALERT_TITLE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(c.text_primary)
                    .child(text(NAME, 0, name)),
            )
            .when_some(req.meta.description.clone(), |el, desc| {
                el.child(
                    div()
                        .text_size(px(type_scale::BODY))
                        .text_color(c.text_soft)
                        .child(text(DESCRIPTION, 0, desc)),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .p(px(10.0))
                    .bg(c.bg_chip)
                    .border_1()
                    .border_color(c.border_control)
                    .child(
                        div()
                            .px(px(8.0))
                            .py(px(3.0))
                            .bg(method_color.opacity(0.15))
                            .border_1()
                            .border_color(method_color.opacity(0.5))
                            .text_size(px(type_scale::HINT))
                            .font_weight(FontWeight::BOLD)
                            .font_family(theme::MONO_FONT)
                            .text_color(method_color)
                            .child(method),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .overflow_hidden()
                            .text_size(px(type_scale::META))
                            .font_family(theme::MONO_FONT)
                            .text_color(c.text_primary)
                            .child(text(URL, 0, req.url.clone())),
                    ),
            )
            .when(!headers.is_empty(), |el| {
                el.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(section_label("Headers"))
                        .children(headers.iter().enumerate().map(|(i, h)| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .py(px(3.0))
                                .border_b_1()
                                .border_color(c.border.opacity(0.9))
                                .text_size(px(type_scale::META))
                                .child(
                                    div()
                                        .w(px(110.0))
                                        .flex_shrink_0()
                                        .font_family(theme::MONO_FONT)
                                        .text_color(c.text_soft)
                                        .child(text(HEADER_KEY, i, h.key.clone())),
                                )
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .overflow_hidden()
                                        .text_color(c.text_primary)
                                        .child(text(HEADER_VALUE, i, h.value.clone())),
                                )
                        })),
                )
            })
            .when_some(
                req.body.clone().filter(|b| !b.trim().is_empty()),
                |el, body| {
                    el.child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(section_label("Body"))
                            .child(
                                div()
                                    .p(px(8.0))
                                    .bg(c.bg_primary)
                                    .border_1()
                                    .border_color(c.border_control)
                                    .text_size(px(type_scale::META))
                                    .font_family(theme::MONO_FONT)
                                    .text_color(c.text_primary)
                                    .child(text(BODY, 0, body)),
                            ),
                    )
                },
            )
            .into_any()
    }
}
