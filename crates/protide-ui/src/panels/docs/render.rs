use super::DocsPanel;
use super::select::LIST_NAME;
use crate::components::icons::{ICON_CHEVRON_RIGHT, ICON_FILE, ICON_FOLDER, ICON_SM, icon};
use crate::components::selection::{plain_click, selectable, selection_root, surface_of};
use crate::main_window::SidebarView;
use crate::panels::explorer::CollectionItem;
use crate::theme::{self, sizes, text};
use gpui::{
    ClickEvent, Context, Div, FontWeight, IntoElement, ParentElement, Render, Role, Stateful,
    Styled, Window, div, prelude::*, px,
};
use std::path::PathBuf;

/// Height of a list row; a long name is cut with an ellipsis, not wrapped.
const ROW_H: f32 = 28.0;
/// The list's method badges, the smallest text in the app.
const BADGE_TEXT: f32 = 8.0;
/// Width of the endpoint list beside the detail.
const LIST_W: f32 = 160.0;

impl DocsPanel {
    fn render_list_row(
        &self,
        item: &CollectionItem,
        depth: usize,
        idx: usize,
        selected: Option<(&PathBuf, usize)>,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let theme = theme::current(cx);
        let c = &theme.colors;
        let is_folder = item.is_folder;
        let indent = px((depth * 12 + 8) as f32);
        let index = item.request_index.unwrap_or(0);
        // A file listing its requests is highlighted through the request row.
        let is_selected = !is_folder
            && (item.children.is_empty() || item.request_index.is_some())
            && selected == Some((&item.path, index));
        let name = item.name.trim_end_matches(".http").to_string();
        let method = item.method.clone();
        let path = item.path.clone();
        let row_index = item.request_index;

        div()
            .id(("docs-row", idx))
            .w_full()
            .h(px(ROW_H))
            .flex()
            .items_center()
            .gap(px(4.0))
            .pl(indent)
            .pr(px(6.0))
            .text_size(px(text::META))
            .when(!is_folder, |el| {
                let label = match &method {
                    Some(m) => format!("{m} {name}"),
                    None => name.clone(),
                };
                el.role(Role::ListBoxOption)
                    .aria_label(label)
                    .aria_selected(is_selected)
                    .cursor_pointer()
                    .when(is_selected, |el| el.bg(c.accent.opacity(0.15)))
                    .when(!is_selected, |el| el.hover(|s| s.bg(c.row_hover)))
                    // On the click, not the press, so a drag over the name
                    // selects it instead of opening the endpoint.
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        if !plain_click(this, event) {
                            return;
                        }
                        this.select(path.clone(), index);
                        if let Some(exp) = &this.explorer {
                            exp.update(cx, |panel, cx| {
                                panel.open_request(path.clone(), row_index, cx);
                            });
                        }
                        cx.notify();
                    }))
            })
            .when(is_folder, |el| {
                el.child(icon(ICON_CHEVRON_RIGHT, ICON_SM, c.text_muted))
                    .child(icon(ICON_FOLDER, ICON_SM, c.text_muted))
            })
            .when(!is_folder, |el| {
                el.child(div().flex_none().w(px(ICON_SM)))
                    .child(icon(ICON_FILE, ICON_SM, c.accent))
            })
            .when_some(method, |el, m| {
                let color = theme.method_color(&m);
                el.child(
                    div()
                        .flex_none()
                        .min_w(px(28.0))
                        .h(px(14.0))
                        .px(px(4.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(color.opacity(0.12))
                        .border_1()
                        .border_color(color.opacity(0.6))
                        .text_size(px(BADGE_TEXT))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_family(theme::MONO_FONT)
                        .text_color(color)
                        .child(m),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .text_color(if is_folder {
                        c.text_soft
                    } else {
                        c.text_primary
                    })
                    .when(is_folder, |el| el.font_weight(FontWeight::MEDIUM))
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
            // Every row, so each request of a multi request file is listed.
            CollectionItem::flatten(exp.collection_items(), 0, |_| true)
        } else {
            Vec::new()
        };
        self.refresh_detail();
        let selected = self.detail.as_ref().map(|d| (&d.path, d.index));

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.colors.bg_secondary)
            .child(
                div()
                    .flex_none()
                    .h(px(sizes::TOOLBAR))
                    .w_full()
                    .flex()
                    .items_center()
                    .px(px(14.0))
                    .border_b_1()
                    .border_color(theme.colors.border)
                    .text_size(px(text::BODY))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.colors.text_primary)
                    .child(SidebarView::ApiExplorer.label()),
            )
            .child(
                selection_root(&self.selection, cx)
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .flex()
                    .child(
                        div()
                            .id("docs-list")
                            .role(Role::ListBox)
                            .aria_label("Endpoints")
                            .w(px(LIST_W))
                            .h_full()
                            .flex_shrink_0()
                            .border_r_1()
                            .border_color(theme.colors.border)
                            .overflow_scroll()
                            .track_scroll(&self.list_scroll)
                            .child(div().w_full().flex().flex_col().pt(px(4.0)).children(
                                flat_items.iter().enumerate().map(|(idx, (item, depth))| {
                                    self.render_list_row(item, *depth, idx, selected, cx)
                                }),
                            )),
                    )
                    .child(
                        div()
                            .id("docs-detail")
                            .flex_1()
                            .min_w(px(0.0))
                            .h_full()
                            .overflow_scroll()
                            .track_scroll(&self.detail_scroll)
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .when_some(self.detail.as_ref(), |el, detail| {
                                        el.child(self.render_detail_inner(detail, cx))
                                    })
                                    .when(self.detail.is_none(), |el| {
                                        el.size_full().flex().items_center().justify_center().child(
                                            div()
                                                .text_size(px(text::BODY))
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
            assert!(docs.detail.is_none(), "a drag selects, not opens");
        });

        cx.simulate_click(name.center(), Modifiers::none());
        cx.run_until_parked();
        docs.read_with(cx, |docs, _| {
            assert_eq!(docs.detail.as_ref().map(|d| &d.path), Some(&path));
        });
    }

    #[gpui::test]
    fn an_endpoint_row_is_an_option_named_by_method_and_name(cx: &mut TestAppContext) {
        use gpui::accesskit::Node;
        use gpui::{Element, Role};
        init_theme(cx);
        let item = CollectionItem {
            name: "users.http".to_string(),
            path: "users.http".into(),
            is_folder: false,
            children: Vec::new(),
            method: Some("GET".to_string()),
            expanded: false,
            request_index: None,
        };
        let docs = cx.new(DocsPanel::new);
        docs.update(cx, |docs, cx| {
            for (selected, expected) in [(Some((&item.path, 0)), true), (None, false)] {
                let row = docs.render_list_row(&item, 0, 0, selected, cx);
                let mut node = Node::new(Role::Unknown);
                row.write_a11y_info(&mut node);
                assert_eq!(row.a11y_role(), Some(Role::ListBoxOption));
                assert_eq!(node.label(), Some("GET users"));
                assert_eq!(node.is_selected(), Some(expected));
            }
        });
    }

    // FIXED: a file of several requests showed only its first; each request
    // now has a row of its own that shows that request.
    #[gpui::test]
    async fn every_request_of_a_file_has_its_own_row(cx: &mut TestAppContext) {
        init_theme(cx);
        let tmp = TempDir::new("docs-multi");
        let path = tmp.write(
            "users.http",
            "### list\nGET https://x.test/users\n\n### create\nPOST https://x.test/users\n",
        );
        let (docs, cx) = cx.add_window_view(|_, cx| {
            let explorer = cx.new(|cx| {
                let mut explorer = ExplorerPanel::new(cx, WeakEntity::new_invalid());
                explorer.init_workspace(tmp.path().to_path_buf(), None, cx);
                explorer
            });
            let mut docs = DocsPanel::new(cx);
            docs.set_explorer(explorer);
            docs
        });
        cx.run_until_parked();

        let row = painted(cx, format!("selectable-{}", surface_of(LIST_NAME, 2)));
        cx.simulate_click(row.center(), Modifiers::none());
        cx.run_until_parked();
        docs.read_with(cx, |docs, _| {
            let detail = docs.detail.as_ref().expect("a selection");
            assert_eq!((&detail.path, detail.index), (&path, 1));
            let request = detail.request.as_ref().expect("the request");
            assert_eq!(request.method.as_str(), "POST");
        });
    }
}
