/// Opacity of a disabled control.
pub const DISABLED_OPACITY: f32 = 0.4;

/// Raw dimension constants, usable where no `cx` is at hand.
/// All interactive components of the same tier share these values.
pub mod sizes {
    pub const INPUT_XS: f32 = 24.0; // inline / extra small input
    pub const INPUT_SM: f32 = 28.0; // text field, small button, select
    pub const INPUT_MD: f32 = 32.0; // URL row controls, listbox option
    /// Buttons in a dialog footer.
    pub const DIALOG_BUTTON: f32 = 30.0;
    /// Sub bars, sub strips and the response status row.
    pub const PANEL_HEADER: f32 = 32.0;
    /// Every tab strip.
    pub const TAB_STRIP: f32 = 36.0;
    /// Column headers such as the code generation panel's.
    pub const TOOLBAR: f32 = 40.0;
    pub const TITLE_BAR: f32 = 44.0;
    pub const URL_BAR: f32 = 56.0;
    pub const STATUS_BAR: f32 = 26.0;
    /// The left rail and its buttons.
    pub const RAIL: f32 = 48.0;
    pub const RAIL_BUTTON: f32 = 36.0;
    /// Aside width per rail view.
    pub const ASIDE: f32 = 256.0;
    pub const ASIDE_HISTORY: f32 = 360.0;
    pub const ASIDE_ENVIRONMENTS: f32 = 340.0;
    pub const ASIDE_API_EXPLORER: f32 = 480.0;
    /// Dock height per dock tab.
    pub const DOCK: f32 = 196.0;
    pub const DOCK_MOCK_SERVER: f32 = 380.0;
    pub const DOCK_RUNNER: f32 = 400.0;
    pub const TREE_ROW: f32 = 28.0;
    pub const KV_ROW: f32 = 36.0;
    pub const MENU_ROW: f32 = 28.0;
    pub const ICON_BUTTON: f32 = 28.0;
    /// Every drag handle between resizable sections.
    pub const RESIZE_HANDLE: f32 = 4.0;
}

/// Spacing scale for gaps and padding.
pub mod space {
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 6.0;
    pub const MD: f32 = 8.0;
    pub const LG: f32 = 12.0;
    pub const XL: f32 = 16.0;
    pub const XXL: f32 = 20.0;
}

/// Type scale. Code views use `CODE_FONT_SIZE`.
pub mod text {
    /// Badges only: history method badge, collaboration flyout labels, mock field labels.
    pub const BADGE: f32 = 9.0;
    /// Dialog kbd keys and the search hint.
    pub const HINT: f32 = 10.0;
    /// Counts, chips, column labels, the status bar.
    pub const META: f32 = 11.0;
    pub const BODY: f32 = 12.0;
    /// URL, Send and emphasis.
    pub const EMPHASIS: f32 = 13.0;
    pub const DIALOG_TITLE: f32 = 14.0;
    pub const ALERT_TITLE: f32 = 15.0;
    pub const ABOUT_TITLE: f32 = 20.0;
}
