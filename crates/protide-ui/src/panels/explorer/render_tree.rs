use super::*;
use crate::components::ui_kit::{ButtonKind, button, empty_state};
use gpui::{Context, IntoElement, ParentElement, Styled, Window, div, px};

impl ExplorerPanel {
    /// The Collections view: its header, then the tree or the empty state.
    pub(super) fn render_collections_view(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let header = self
            .render_collections_header(window, cx)
            .into_any_element();
        let body = if self.collection_items.is_empty() {
            self.render_collections_empty(cx).into_any_element()
        } else {
            self.render_collections_tree(cx).into_any_element()
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(body)
    }

    fn render_collections_tree(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let flattened_items = self.flatten_collection_items(&self.collection_items, 0);
        // `min_h(0)` lets the scroll area shrink below its content so
        // `overflow_scroll` actually scrolls.
        div()
            .id("collections-tree")
            .w_full()
            .flex_1()
            .min_h(px(0.0))
            .overflow_scroll()
            .child(
                div().w_full().flex().flex_col().children(
                    flattened_items
                        .into_iter()
                        .enumerate()
                        .map(|(idx, (item, depth))| {
                            self.render_collection_item_row(item, depth, idx, cx)
                        }),
                ),
            )
    }

    fn render_collections_empty(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = theme::current(cx);
        empty_state(ICON_FOLDER, "No collections", "", None, cx)
            .h_auto()
            .px(px(16.0))
            .child(
                button(
                    "open-folder-empty-btn",
                    "Open Folder",
                    ButtonKind::Outline(Some(theme.colors.accent)),
                    cx,
                )
                .mt(px(6.0))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.open_folder(cx);
                }))
                .child("Open Folder"),
            )
    }
}
