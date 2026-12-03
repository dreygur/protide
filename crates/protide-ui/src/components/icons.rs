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

// ── Path constants ─────────────────────────────────────────────────────────
pub const ICON_CLOSE: &str = "icons/close.svg";
pub const ICON_CHECK: &str = "icons/check.svg";
pub const ICON_CIRCLE_X: &str = "icons/circle-x.svg";
pub const ICON_CHEVRON_DOWN: &str = "icons/chevron-down.svg";
pub const ICON_CHEVRON_UP: &str = "icons/chevron-up.svg";
pub const ICON_CHEVRON_LEFT: &str = "icons/chevron-left.svg";
pub const ICON_CHEVRON_RIGHT: &str = "icons/chevron-right.svg";
pub const ICON_ARROW_DOWN: &str = "icons/arrow-down.svg";
pub const ICON_ARROW_LEFT: &str = "icons/arrow-left.svg";
pub const ICON_ARROW_RIGHT: &str = "icons/arrow-right.svg";
pub const ICON_SETTINGS: &str = "icons/settings.svg";
pub const ICON_COPY: &str = "icons/copy.svg";
pub const ICON_FILE: &str = "icons/file.svg";
pub const ICON_FOLDER: &str = "icons/folder.svg";
pub const ICON_FOLDER_OPEN: &str = "icons/folder-open.svg";
pub const ICON_USER: &str = "icons/user.svg";
pub const ICON_INFO: &str = "icons/info.svg";
pub const ICON_PLAY: &str = "icons/play.svg";
pub const ICON_REFRESH: &str = "icons/redo-2.svg";
pub const ICON_LOADER: &str = "icons/loader-circle.svg";
pub const ICON_SEARCH: &str = "icons/search.svg";
pub const ICON_PLUS: &str = "icons/plus.svg";
pub const ICON_MAXIMIZE: &str = "icons/window-maximize.svg";
pub const ICON_MINIMIZE: &str = "icons/window-minimize.svg";
pub const ICON_WINDOW_CLOSE: &str = "icons/window-close.svg";
pub const ICON_GLOBE: &str = "icons/globe.svg";
pub const ICON_EDIT: &str = "icons/pencil.svg";
pub const ICON_KEY: &str = "icons/key-round.svg";
pub const ICON_FORM: &str = "icons/layout-dashboard.svg";
pub const ICON_TIMER: &str = "icons/history.svg";
pub const ICON_BRACES: &str = "icons/braces.svg";
pub const ICON_GRIP: &str = "icons/grip-vertical.svg";
pub const ICON_STOP: &str = "icons/square.svg";
pub const ICON_TRASH: &str = "icons/trash-2.svg";
pub const ICON_ELLIPSIS: &str = "icons/ellipsis.svg";
pub const ICON_CODE: &str = "icons/square-terminal.svg";
pub const ICON_LINK: &str = "icons/external-link.svg";
pub const ICON_EXPORT: &str = "icons/arrow-up.svg";
pub const ICON_NETWORK: &str = "icons/network.svg";
pub const ICON_TEAM: &str = "icons/bot.svg";
pub const ICON_SUN: &str = "icons/sun.svg";
pub const ICON_MOON: &str = "icons/moon.svg";
pub const ICON_INBOX: &str = "icons/inbox.svg";
pub const ICON_ALERT: &str = "icons/triangle-alert.svg";
pub const ICON_PANEL_CLOSE: &str = "icons/panel-right-close.svg";
pub const ICON_PANEL_OPEN: &str = "icons/panel-right-open.svg";
pub const ICON_BOOK: &str = "icons/book-open.svg";
