//! Icon helper: wraps GPUI svg() with a fixed size and color.
//! Icons are Lucide (ISC): most come from gpui-component-assets, the rest are
//! bundled in crates/protide/assets/icons and served by `ProtideAssets`.

use gpui::{
    Animation, AnimationExt, Hsla, IntoElement, Styled, Svg, Transformation, percentage, px, svg,
};
use std::time::Duration;

/// Chevrons and checks.
pub const ICON_SM: f32 = 12.0;
/// Icons in rows, menus and buttons.
pub const ICON_MD: f32 = 14.0;
/// Icon buttons.
pub const ICON_LG: f32 = 16.0;
/// Rail buttons.
pub const ICON_XL: f32 = 18.0;

/// Closes a tab, chip or panel.
pub const ICON_CLOSE: &str = "icons/close.svg";
/// A done or chosen state, such as a checked box.
pub const ICON_CHECK: &str = "icons/check.svg";
/// A failed request or test.
pub const ICON_CIRCLE_X: &str = "icons/circle-x.svg";
/// An open fold, or a menu that drops down.
pub const ICON_CHEVRON_DOWN: &str = "icons/chevron-down.svg";
/// Points up: collapsing all, or a number field stepping up.
pub const ICON_CHEVRON_UP: &str = "icons/chevron-up.svg";
/// Points left, such as a script that runs before the request.
pub const ICON_CHEVRON_LEFT: &str = "icons/chevron-left.svg";
/// A closed fold, or steps forward.
pub const ICON_CHEVRON_RIGHT: &str = "icons/chevron-right.svg";
/// Imports, and the arrow of a dropdown.
pub const ICON_ARROW_DOWN: &str = "icons/arrow-down.svg";
/// A received message.
pub const ICON_ARROW_LEFT: &str = "icons/arrow-left.svg";
/// A sent message.
pub const ICON_ARROW_RIGHT: &str = "icons/arrow-right.svg";
/// Settings, and the environment editor with nothing chosen.
pub const ICON_SETTINGS: &str = "icons/settings.svg";
/// Copies to the clipboard.
pub const ICON_COPY: &str = "icons/copy.svg";
/// A request file in the explorer.
pub const ICON_FILE: &str = "icons/file.svg";
/// A closed collection folder.
pub const ICON_FOLDER: &str = "icons/folder.svg";
/// An open collection folder, or opens a folder.
pub const ICON_FOLDER_OPEN: &str = "icons/folder-open.svg";
/// A user name, such as in Basic auth.
pub const ICON_USER: &str = "icons/user.svg";
/// An informational note or console line.
pub const ICON_INFO: &str = "icons/info.svg";
/// Starts a run or a call.
pub const ICON_PLAY: &str = "icons/play.svg";
/// Reloads, such as the explorer tree.
pub const ICON_REFRESH: &str = "icons/redo-2.svg";
/// Turned by `spinner` while something loads.
pub const ICON_LOADER: &str = "icons/loader-circle.svg";
/// Search and filter fields.
pub const ICON_SEARCH: &str = "icons/search.svg";
/// Adds a row, request or environment.
pub const ICON_PLUS: &str = "icons/plus.svg";
/// The title bar maximize button on Linux and Windows.
pub const ICON_MAXIMIZE: &str = "icons/window-maximize.svg";
/// The title bar minimize button on Linux and Windows.
pub const ICON_MINIMIZE: &str = "icons/window-minimize.svg";
/// The title bar close button on Linux and Windows.
pub const ICON_WINDOW_CLOSE: &str = "icons/window-close.svg";
/// A URL, such as importing a tRPC router from one.
pub const ICON_GLOBE: &str = "icons/globe.svg";
/// Renames or edits in place.
pub const ICON_EDIT: &str = "icons/pencil.svg";
/// Auth and secret values.
pub const ICON_KEY: &str = "icons/key-round.svg";
/// The auth type picker.
pub const ICON_FORM: &str = "icons/layout-dashboard.svg";
/// Request history.
pub const ICON_TIMER: &str = "icons/history.svg";
/// Environments and their variables.
pub const ICON_BRACES: &str = "icons/braces.svg";
/// A handle that drags a row to reorder it.
pub const ICON_GRIP: &str = "icons/grip-vertical.svg";
/// Stops a run, server or connection.
pub const ICON_STOP: &str = "icons/square.svg";
/// Deletes.
pub const ICON_TRASH: &str = "icons/trash-2.svg";
/// Opens a row's menu of more actions.
pub const ICON_ELLIPSIS: &str = "icons/ellipsis.svg";
/// Code generation.
pub const ICON_CODE: &str = "icons/square-terminal.svg";
/// A link: opening outside the app, or a file linked to a peer.
pub const ICON_LINK: &str = "icons/external-link.svg";
/// Exports, such as to Markdown.
pub const ICON_EXPORT: &str = "icons/arrow-up.svg";
/// Collaboration and peer status.
pub const ICON_NETWORK: &str = "icons/network.svg";
/// Collaboration presence.
pub const ICON_TEAM: &str = "icons/bot.svg";
/// The light theme.
pub const ICON_SUN: &str = "icons/sun.svg";
/// The dark theme.
pub const ICON_MOON: &str = "icons/moon.svg";
/// An empty list or log.
pub const ICON_INBOX: &str = "icons/inbox.svg";
/// A warning.
pub const ICON_ALERT: &str = "icons/triangle-alert.svg";
/// Hides a side panel.
pub const ICON_PANEL_CLOSE: &str = "icons/panel-right-close.svg";
/// Shows a side panel.
pub const ICON_PANEL_OPEN: &str = "icons/panel-right-open.svg";
/// API documentation.
pub const ICON_BOOK: &str = "icons/book-open.svg";

/// Render a Lucide SVG icon at the given size and color.
pub fn icon(path: &'static str, size: f32, color: Hsla) -> Svg {
    svg().path(path).size(px(size)).text_color(color)
}

/// The loader icon turning once a second, Zed's spinner pattern.
pub fn spinner(id: &'static str, size: f32, color: Hsla) -> impl IntoElement {
    icon(ICON_LOADER, size, color).with_animation(
        id,
        Animation::new(Duration::from_secs(1)).repeat(),
        |icon, delta| icon.with_transformation(Transformation::rotate(percentage(delta))),
    )
}
