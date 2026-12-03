use super::DocsPanel;
use super::select::LIST_NAME;
use crate::components::icons::{ICON_CHEVRON_RIGHT, ICON_FILE, ICON_FOLDER, ICON_SM, icon};
use crate::components::selection::{plain_click, selectable, selection_root, surface_of};
use crate::theme;
use gpui::{
    ClickEvent, Context, FontWeight, IntoElement, ParentElement, Render, Styled, Window, div,
    prelude::*, px,
};
use std::path::PathBuf;

impl DocsPanel {
    fn render_list_row(
        &self,
        item: &crate::panels::explorer::CollectionItem,
        depth: usize,
        idx: usize,
        selected: &Option<PathBuf>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = theme::current(cx);
        let is_folder = item.is_folder;
        let indent = px((depth * 12 + 8) as f32);
        let is_selected = !is_folder && selected.as_ref() == Some(&item.path);
        let name = item.name.trim_end_matches(".http").to_string();
        let method = item.method.clone();
        let path = item.path.clone();
        let path_for_try = item.path.clone();

        div()
            .id(("docs-row", idx))
            .w_full()
            .min_h(px(24.0))
            .flex()
            .items_center()
            .pl(indent)
            .pr(px(6.0))
            .py(px(2.0))
            .when(!is_folder, |el| {
                el.cursor_pointer()
                    .when(is_selected, |el| el.bg(theme.colors.accent.opacity(0.15)))
                    .when(!is_selected, |el| {
                        el.hover(|s| s.bg(theme.colors.bg_tertiary))
                    })
                    // On the click, not the press, so a drag over the name
                    // selects it instead of opening the endpoint.
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        if !plain_click(this, event) {
                            return;
                        }
                        this.selected_path = Some(path.clone());
                        if let Some(exp) = &this.explorer {
                            exp.update(cx, |panel, cx| {
                                panel.open_request(path_for_try.clone(), None, cx);
                            });
                        }
                        cx.notify();
                    }))
            })
            .when(is_folder, |el| {
                el.child(icon(ICON_CHEVRON_RIGHT, ICON_SM, theme.colors.text_muted))
                    .child(div().w(px(3.0)))
                    .child(icon(ICON_FOLDER, ICON_SM, theme.colors.text_muted))
                    .child(div().w(px(4.0)))
            })
            .when(!is_folder, |el| {
                el.child(div().w(px(12.0)))
                    .child(icon(ICON_FILE, ICON_SM, theme.colors.accent))
                    .child(div().w(px(4.0)))
            })
            .when_some(method, |el, m| {
                let color = theme.method_color(&m);
                el.child(
                    div()
                        .min_w(px(28.0))
                        .h(px(13.0))
                        .px(px(3.0))
                        .flex()
                        .items_center()
                        .bg(color.opacity(0.12))
                        .border_1()
                        .border_color(color.opacity(0.6))
                        .child(
                            div()
                                .text_size(px(8.0))
                                .font_weight(FontWeight::BOLD)
                                .font_family("JetBrains Mono")
                                .text_color(color)
                                .child(m),
                        ),
                )
                .child(div().w(px(3.0)))
            })
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .overflow_hidden()
                    .text_size(px(11.0))
                    .text_color(if is_folder {
                        theme.colors.text_secondary
                    } else {
                        theme.colors.text_primary
                    })
                    .font_weight(if is_folder {
                        FontWeight::MEDIUM
                    } else {
                        FontWeight::NORMAL
                    })
                    .child(selectable(
                        &self.selection,
                        surface_of(LIST_NAME, idx),
                        name,
                        cx,
                    )),
            )
    }
}

impl Render for DocsPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::current(cx);
        let flat_items = if let Some(explorer) = &self.explorer {
            let exp = explorer.read(cx);
            DocsPanel::flatten(exp.collection_items(), 0)
        } else {
            Vec::new()
        };
        let selected = self.selected_path.clone();

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.colors.bg_secondary)
            .child(
                div()
                    .h(px(40.0))
                    .w_full()
                    .flex()
                    .items_center()
                    .px(px(14.0))
                    .border_b_1()
                    .border_color(theme.colors.border)
                    .child(
                        div()
                            .text_size(px(12.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.colors.text_primary)
                            .child("API Explorer"),
                    ),
            )
            .child(
                selection_root(&self.selection, cx)
                    .flex_1()
                    .w_full()
                    .flex()
                    .child(
                        div()
                            .id("docs-list")
                            .w(px(160.0))
                            .h_full()
                            .flex_shrink_0()
                            .border_r_1()
                            .border_color(theme.colors.border)
                            .overflow_scroll()
                            .track_scroll(&self.list_scroll)
                            .child(div().w_full().flex().flex_col().pt(px(4.0)).children(
                                flat_items.iter().enumerate().map(|(idx, (item, depth))| {
                                    self.render_list_row(item, *depth, idx, &selected, cx)
                                }),
                            )),
                    )
                    .child(
                        div()
                            .id("docs-detail")
                            .flex_1()
                            .h_full()
                            .overflow_scroll()
                            .track_scroll(&self.detail_scroll)
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .when_some(selected.clone(), |el, path| {
                                        el.child(self.render_detail_inner(&path, cx))
                                    })
                                    .when(selected.is_none(), |el| {
                                        el.size_full().flex().items_center().justify_center().child(
                                            div()
                                                .text_size(px(12.0))
                                                .text_color(theme.colors.text_muted)
                                                .child("Select an endpoint"),
                                        )
                                    }),
                            ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, Modifiers, TestAppContext, WeakEntity, px};

    use super::super::DocsPanel;
    use super::super::select::LIST_NAME;
    use crate::components::selection::{selection_text, surface_of};
    use crate::panels::explorer::{CollectionItem, ExplorerPanel};
    use crate::test_support::{TempDir, drag, init_theme, painted};

    #[gpui::test]
    async fn a_drag_over_a_name_selects_and_a_plain_click_opens_it(cx: &mut TestAppContext) {
        init_theme(cx);
        let tmp = TempDir::new("docs-row");
        let path = tmp.write("users.http", "GET https://x.test/users\n");
        let item = CollectionItem {
            name: "users.http".to_string(),
            path: path.clone(),
            is_folder: false,
            children: Vec::new(),
            method: Some("GET".to_string()),
            expanded: false,
            request_index: None,
        };
        let (docs, cx) = cx.add_window_view(|_, cx| {
            let explorer = cx.new(|cx| {
                let mut explorer = ExplorerPanel::new(cx, WeakEntity::new_invalid());
                explorer.collection_items = vec![item];
                explorer
            });
            let mut docs = DocsPanel::new(cx);
            docs.set_explorer(explorer);
            docs
        });
        cx.run_until_parked();

        let name = painted(cx, format!("selectable-{}", surface_of(LIST_NAME, 0)));
        let y = name.center().y;
        drag(
            cx,
            gpui::point(name.left() + px(1.0), y),
            gpui::point(name.right() - px(1.0), y),
        );
        docs.read_with(cx, |docs, _| {
            assert_eq!(selection_text(docs).as_deref(), Some("users"));
            assert_eq!(docs.selected_path, None, "a drag selects, not opens");
        });

        cx.simulate_click(name.center(), Modifiers::none());
        cx.run_until_parked();
        docs.read_with(cx, |docs, _| {
            assert_eq!(docs.selected_path.as_ref(), Some(&path));
        });
    }
}
