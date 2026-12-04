use super::render::aside_header;
use super::*;
use crate::components::ui_kit::{menu_item, menu_popup, menu_separator, menu_surface};
use crate::theme::sizes;
use gpui::{Context, Hsla, IntoElement, ParentElement, Role, Styled, Window, div, px};

/// Width of the Collections "..." menu.
const MENU_W: f32 = 180.0;
/// Gap between the "..." button and its menu.
const MENU_GAP: f32 = 4.0;

impl ExplorerPanel {
    /// The Collections header: project name, New request and the "..." menu button.
    pub(super) fn render_collections_header(
        &self,
        window: &Window,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = theme::current(cx);
        let open = self.collections_menu_open;
        let name = self
            .workspace_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| SidebarView::Collections.label().to_string());

        aside_header(cx)
            .gap(px(2.0))
            .pr(px(6.0))
            .child(div().flex_1().min_w(px(0.0)).truncate().child(name))
            .child(
                icon_btn("new-request-btn", "New request", ICON_PLUS, cx)
                    .tooltip(tooltip_text("New request"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.create_new_request(cx);
                    })),
            )
            .child(
                div()
                    .relative()
                    .child(
                        icon_btn("collections-menu-btn", "More actions", ICON_ELLIPSIS, cx)
                            .debug_selector(|| "collections-menu-btn".into())
                            .when(open, |el| el.bg(theme.colors.bg_chip))
                            .when(!open, |el| el.tooltip(tooltip_text("More actions")))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.collections_menu_open = true;
                                cx.notify();
                            })),
                    )
                    .when(open, |el| {
                        let entity = cx.entity();
                        el.children(menu_popup(
                            window,
                            self.render_collections_menu(cx),
                            move |_, cx| {
                                entity.update(cx, |this, cx| {
                                    this.collections_menu_open = false;
                                    cx.notify();
                                });
                            },
                        ))
                    }),
            )
    }

    /// The "..." menu: Refresh, Collapse all, Open folder, Import, Export API
    /// docs and Close project.
    fn render_collections_menu(&self, cx: &Context<Self>) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let has_workspace = self.workspace_path.is_some();
        let has_collections = !self.collection_items.is_empty();
        let item = |id: &'static str,
                    icon_path: &'static str,
                    label: &'static str,
                    tone: Hsla,
                    action: fn(&mut Self, &mut Context<Self>)| {
            menu_item(id, label, cx)
                .debug_selector(move || id.to_string())
                .text_color(if tone == c.error {
                    tone
                } else {
                    c.text_primary
                })
                .child(icon(icon_path, ICON_MD, tone))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.collections_menu_open = false;
                    action(this, cx);
                    cx.notify();
                }))
        };

        menu_surface("collections-menu", Role::Menu, cx)
            .absolute()
            .top(px(sizes::ICON_BUTTON + MENU_GAP))
            .right_0()
            .w(px(MENU_W))
            .when(has_workspace, |el| {
                el.child(item(
                    "refresh-collections-btn",
                    ICON_REFRESH,
                    "Refresh",
                    c.text_secondary,
                    Self::refresh_collections,
                ))
                .when(has_collections, |el| {
                    el.child(item(
                        "collapse-all-btn",
                        ICON_CHEVRON_UP,
                        "Collapse all",
                        c.text_secondary,
                        Self::collapse_all_folders,
                    ))
                })
            })
            .child(item(
                "open-folder-btn",
                ICON_FOLDER_OPEN,
                "Open folder",
                c.text_secondary,
                Self::open_folder,
            ))
            .child(item(
                "import-collection-btn",
                ICON_ARROW_DOWN,
                "Import",
                c.text_secondary,
                Self::import_collection,
            ))
            .when(has_workspace, |el| {
                el.child(item(
                    "export-docs-btn",
                    ICON_EXPORT,
                    "Export API docs",
                    c.text_secondary,
                    Self::export_docs,
                ))
                .child(menu_separator(cx))
                .child(item(
                    "close-project-btn",
                    ICON_CLOSE,
                    "Close project",
                    c.error,
                    Self::close_project,
                ))
            })
    }
}
