use super::*;
use crate::components::ui_kit::{menu_item, menu_surface};
use crate::theme::sizes;
use gpui::{
    Context, Hsla, IntoElement, MouseButton, ParentElement, Pixels, Point, Stateful, Styled,
    Window, px,
};

/// Width of the tree's context menus.
const MENU_W: f32 = 158.0;
/// The menu surface's padding above and below its items.
const MENU_PAD: f32 = 8.0;

impl ExplorerPanel {
    /// The context menu of a tree row: Run Collection, Export OpenAPI, Rename
    /// and Delete Folder for a folder; Duplicate, Rename and Delete for a file.
    pub(super) fn render_context_menu(
        &self,
        path: PathBuf,
        position: Point<Pixels>,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let c = theme::current(cx).colors;
        let is_folder = path.is_dir();
        let item = |id: &'static str,
                    icon_path: &'static str,
                    label: &'static str,
                    tone: Hsla,
                    action: fn(&mut Self, PathBuf, &mut Window, &mut Context<Self>)|
         -> Stateful<gpui::Div> {
            let path = path.clone();
            menu_item(id, cx)
                .when(tone == c.error, |el| el.text_color(tone))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        action(this, path.clone(), window, cx);
                    }),
                )
                .child(icon(icon_path, ICON_MD, tone))
                .child(label)
        };

        let rows = if is_folder { 4.0 } else { 3.0 };
        let menu_h = rows * sizes::MENU_ROW + MENU_PAD;
        let x = f32::from(position.x) - f32::from(self.panel_bounds.origin.x);
        let y = f32::from(position.y) - f32::from(self.panel_bounds.origin.y);
        let panel_w = f32::from(self.panel_bounds.size.width);
        let panel_h = f32::from(self.panel_bounds.size.height);
        let left = if x + MENU_W > panel_w {
            (x - MENU_W).max(0.0)
        } else {
            x
        };
        let top = if y + menu_h > panel_h {
            (y - menu_h).max(0.0)
        } else {
            y
        };

        menu_surface(cx)
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(MENU_W))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _, _, cx| {
                    cx.stop_propagation();
                }),
            )
            .when(is_folder, |el| {
                el.child(item(
                    "context-menu-run",
                    ICON_PLAY,
                    "Run Collection",
                    c.accent,
                    |this, path, _, cx| this.run_collection_folder(path, cx),
                ))
                .child(item(
                    "context-menu-export-oas",
                    ICON_LINK,
                    "Export OpenAPI",
                    c.accent,
                    |this, path, _, cx| this.export_openapi_folder(path, cx),
                ))
            })
            .when(!is_folder, |el| {
                el.child(item(
                    "context-menu-clone",
                    ICON_COPY,
                    "Duplicate",
                    c.text_secondary,
                    |this, path, _, cx| {
                        this.context_menu = None;
                        this.clone_file(path, cx);
                    },
                ))
            })
            .child(item(
                "context-menu-rename",
                ICON_EDIT,
                "Rename",
                c.text_secondary,
                |this, path, window, cx| {
                    this.start_rename_item(path, cx);
                    this.edit_focus.focus(window, cx);
                },
            ))
            .child(item(
                "context-menu-delete",
                ICON_TRASH,
                if is_folder { "Delete Folder" } else { "Delete" },
                c.error,
                |this, path, _, cx| this.delete_collection_item(path, cx),
            ))
    }
}
