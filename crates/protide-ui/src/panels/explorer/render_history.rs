use super::render::aside_header;
use super::*;
use crate::components::selection::{
    Scroller, SelectionHost, TextSelection, plain_click, selectable, selection_root, surface_of,
};
use crate::components::ui_kit::{count_chip, empty_state};
use crate::theme::{sizes, text};
use gpui::{
    ClickEvent, Context, FontWeight, IntoElement, ParentElement, Role, SharedString, Styled, div,
    px,
};

/// Text sites of a history row, each keyed by row through `surface_of`.
const METHOD: u8 = 0;
pub(super) const URL: u8 = 1;
const SUMMARY: u8 = 2;

impl SelectionHost for ExplorerPanel {
    fn text_selection(&self) -> &TextSelection {
        &self.history_selection
    }

    fn text_selection_mut(&mut self) -> &mut TextSelection {
        &mut self.history_selection
    }

    fn scroller(&self, _surface: usize) -> Scroller {
        Scroller::Div(self.history_scroll.clone())
    }
}

impl ExplorerPanel {
    /// The History view: a header with the entry count over the entries,
    /// newest first, or the empty state.
    pub(super) fn render_history_view(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = theme::current(cx);
        let c = &theme.colors;
        let entries = self.get_history_entries(cx);
        let entry_count = entries.len();

        selection_root(&self.history_selection, cx)
            .size_full()
            .flex()
            .flex_col()
            .child(
                aside_header(cx)
                    .child(icon(ICON_TIMER, ICON_LG, c.text_secondary))
                    .child(div().flex_1().child("History"))
                    .when(entry_count > 0, |el| {
                        el.child(count_chip(entry_count.to_string(), Some(c.accent), cx))
                    }),
            )
            .when(entries.is_empty(), |el| {
                el.child(
                    empty_state(
                        ICON_TIMER,
                        "No history yet",
                        "Requests will appear here after sending",
                        None,
                        cx,
                    )
                    .h_auto()
                    .px(px(16.0)),
                )
            })
            .child(
                div()
                    .id("explorer-history-area")
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .overflow_scroll()
                    .track_scroll(&self.history_scroll)
                    .child(div().w_full().flex().flex_col().px(px(4.0)).children(
                        entries.into_iter().enumerate().map(|(entry_idx, entry)| {
                            let entry_id = entry.id;
                            let method = entry.method.clone();
                            let url = entry.url.clone();
                            let method_color = theme.method_color(&method);
                            let summary = entry.summary();
                            let status_color = entry.status.map(|s| theme.status_color(s));
                            // Keyed by id, so a new entry above leaves a
                            // selection on the row it was made on.
                            let text = |site: u8, value: String| {
                                let surface = surface_of(site, entry_id as usize);
                                selectable(&self.history_selection, surface, value, cx)
                            };

                            ActionRow::new(
                                SharedString::from(format!("history-{}", entry_id)),
                                SharedString::from(format!("hist-row-{}", entry_idx)),
                                format!("{method} {url}"),
                                Role::ListItem,
                                &theme,
                            )
                            .height(px(sizes::INPUT_MD))
                            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                                if plain_click(this, event) {
                                    this.load_history_item(entry_id, cx);
                                }
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .flex()
                                    .items_center()
                                    .px(px(8.0))
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .flex_none()
                                            .min_w(px(36.0))
                                            .h(px(16.0))
                                            .px(px(4.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .bg(method_color.opacity(0.12))
                                            .border_1()
                                            .border_color(method_color.opacity(0.6))
                                            .text_size(px(text::BADGE))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .font_family(theme::MONO_FONT)
                                            .text_color(method_color)
                                            .child(text(METHOD, method)),
                                    )
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.0))
                                            .overflow_hidden()
                                            .whitespace_nowrap()
                                            .text_size(px(text::BODY))
                                            .text_color(c.text_primary)
                                            .child(text(URL, url)),
                                    )
                                    .when_some(summary.zip(status_color), |el, (sum, color)| {
                                        el.child(
                                            div()
                                                .flex_none()
                                                .text_size(px(text::HINT))
                                                .font_family(theme::MONO_FONT)
                                                .text_color(color)
                                                .child(text(SUMMARY, sum)),
                                        )
                                    }),
                            )
                        }),
                    )),
            )
    }
}
