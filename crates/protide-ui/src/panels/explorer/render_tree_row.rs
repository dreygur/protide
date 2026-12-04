use super::*;
use crate::theme::{sizes, text};
use gpui::{
    Context, FontWeight, IntoElement, MouseDownEvent, ParentElement, Role, SharedString, Styled,
    div, px,
};

/// Method label width: four mono characters at the label size.
const METHOD_W: f32 = 34.0;
/// Left padding of a top level row, and the indent per tree level.
const ROW_PAD: f32 = 10.0;
const LEVEL_INDENT: f32 = 20.0;
/// The square marking a request with unsaved edits.
const DIRTY_DOT: f32 = 6.0;
/// Side of the hover buttons on a folder row.
const FOLDER_BUTTON: f32 = 22.0;

/// The tree's method label: the longest names shortened to fit `METHOD_W`.
fn method_label(method: &str) -> &str {
    match method {
        "DELETE" => "DEL",
        "OPTIONS" => "OPT",
        other => other,
    }
}

impl ExplorerPanel {
    /// One tree row for `item`; its children are rows of their own.
    pub(super) fn render_collection_item_row(
        &self,
        item: CollectionItem,
        depth: usize,
        idx: usize,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = theme::current(cx);
        let c = &theme.colors;
        let path = item.path.clone();
        let path_for_right_click = item.path.clone();
        let path_for_action = item.path.clone();
        let is_folder = item.is_folder;
        let is_expandable = item.is_expandable();
        let request_index = item.request_index;
        let is_request_row = request_index.is_some();
        let display_name = if is_request_row {
            item.name.clone()
        } else {
            item.name.trim_end_matches(".http").to_string()
        };
        let is_selected = self.selected_item.as_ref() == Some(&item.path)
            && self.selected_request == request_index;
        let is_renaming = !is_request_row && self.renaming_item.as_ref() == Some(&item.path);
        let is_dirty = self
            .request_panel
            .as_ref()
            .and_then(|rp| rp.read(cx).dirty_location())
            .is_some_and(|(file, i)| file == item.path && request_index.is_none_or(|r| r == i));

        let mut row = ActionRow::new(
            SharedString::from(format!("collection-item-{}", idx)),
            SharedString::from(format!("coll-row-{}", idx)),
            display_name.clone(),
            Role::TreeItem,
            &theme,
        )
        .height(px(sizes::TREE_ROW))
        .selected(is_selected)
        .when(is_expandable, |row| row.expanded(item.expanded))
        .on_click(cx.listener(move |this, _, _, cx| {
            if is_expandable {
                this.selected_item = Some(path.clone());
                this.selected_request = request_index;
                this.toggle_collection_folder(path.clone(), cx);
            } else {
                this.open_request(path.clone(), request_index, cx);
            }
        }))
        .on_right_click(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
            this.selected_item = Some(path_for_right_click.clone());
            this.selected_request = request_index;
            this.context_menu = Some((path_for_right_click.clone(), event.position));
            cx.notify();
        }));

        // `min_w(0)` lets the row shrink below its text so the name can
        // truncate instead of running past the sidebar edge.
        let content = div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .items_center()
            .gap(px(6.0))
            .pl(px(ROW_PAD + depth as f32 * LEVEL_INDENT))
            .text_size(px(text::BODY))
            .text_color(c.text_primary)
            .when(is_expandable, |el| {
                el.child(icon(
                    if item.expanded {
                        ICON_CHEVRON_DOWN
                    } else {
                        ICON_CHEVRON_RIGHT
                    },
                    ICON_SM,
                    c.text_secondary,
                ))
            })
            .when(!is_request_row, |el| {
                el.child(if is_folder {
                    let folder = if item.expanded {
                        ICON_FOLDER_OPEN
                    } else {
                        ICON_FOLDER
                    };
                    icon(folder, ICON_MD, c.text_secondary)
                } else {
                    icon(ICON_FILE, ICON_MD, c.accent)
                })
            })
            .when_some(item.method, |el, method| {
                el.child(
                    div()
                        .flex_none()
                        .w(px(METHOD_W))
                        .overflow_hidden()
                        .font_family(theme::MONO_FONT)
                        .text_size(px(text::META))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.method_color(&method))
                        .child(method_label(&method).to_string()),
                )
            })
            .when(!is_renaming, |el| {
                el.child(
                    div()
                        .flex_1()
                        .min_w(px(0.0))
                        .truncate()
                        .when(is_folder, |el| el.font_weight(FontWeight::SEMIBOLD))
                        .child(display_name),
                )
            })
            .when(is_renaming, |el| el.children(self.render_rename_input()))
            .when(is_dirty, |el| {
                el.child(
                    div()
                        .id(SharedString::from(format!("coll-dirty-{}", idx)))
                        .flex_none()
                        .mr(px(14.0))
                        .size(px(DIRTY_DOT))
                        .bg(c.warning)
                        .tooltip(tooltip_text("Unsaved changes")),
                )
            });

        // One 1px guide per ancestor level, under the centre of its chevron.
        for level in 0..depth {
            row = row.child(
                div()
                    .absolute()
                    .top_0()
                    .left(px(ROW_PAD + level as f32 * LEVEL_INDENT + ICON_SM / 2.0))
                    .h_full()
                    .w(px(1.0))
                    .bg(c.border),
            );
        }
        row = row.child(content);

        // Revealed on hover like the "+" action, not shown permanently.
        if is_folder && self.workspace_watcher.is_some() {
            row = row.action(
                div()
                    .id(SharedString::from(format!("watched-{}", idx)))
                    .size(px(FOLDER_BUTTON))
                    .flex()
                    .items_center()
                    .justify_center()
                    .tooltip(tooltip_text("Watched for changes"))
                    .child(icon(ICON_LINK, ICON_MD, c.team_accent)),
            );
        }

        if is_folder {
            row = row.action(
                icon_btn(
                    SharedString::from(format!("new-in-folder-{}", idx)),
                    "New request in folder",
                    ICON_PLUS,
                    cx,
                )
                .size(px(FOLDER_BUTTON))
                .tooltip(tooltip_text("New request in folder"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.create_new_file_in_folder(path_for_action.clone(), cx);
                })),
            );
        }

        row
    }
}
