//! Theme configuration, following the system preference.
//!
//! Design tokens: colours (`Colors`), component dimensions (`sizes`), spacing
//! (`space`) and the type scale (`text`). Corners are square everywhere, so
//! there is no radius scale.

mod colors;
mod tokens;

pub use colors::Colors;
pub use tokens::{DISABLED_OPACITY, sizes, space, text};

use gpui::{App, Hsla};

/// Bundled monospace font, registered at startup from crates/protide/assets/fonts.
pub const MONO_FONT: &str = "JetBrains Mono";
/// Text size of every code view, so editors, text bodies and the JSON tree line up.
pub const CODE_FONT_SIZE: f32 = 12.5;
/// Prefs key the chosen mode is saved under.
const THEME_MODE_PREF_KEY: &str = "theme.mode";
/// Opacity of the error colour on a hovered or pressed danger button.
const DANGER_HOVER_OPACITY: f32 = 0.85;

/// Theme mode the user picks. `System` tracks the OS light/dark setting;
/// `Light`/`Dark` pin the theme regardless of OS setting.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeMode {
    /// Follows the OS, live.
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

impl ThemeMode {
    fn as_str(self) -> &'static str {
        match self {
            ThemeMode::System => "system",
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }

    fn from_str(s: &str) -> Self {
        match s {
            "light" => ThemeMode::Light,
            "dark" => ThemeMode::Dark,
            _ => ThemeMode::System,
        }
    }

    fn load() -> Self {
        crate::prefs::get_string(THEME_MODE_PREF_KEY)
            .map(|s| Self::from_str(&s))
            .unwrap_or(ThemeMode::System)
    }

    fn save(self) {
        crate::prefs::set_string(THEME_MODE_PREF_KEY, self.as_str());
    }

    /// Cycle System -> Light -> Dark -> System.
    fn next(self) -> Self {
        match self {
            ThemeMode::System => ThemeMode::Light,
            ThemeMode::Light => ThemeMode::Dark,
            ThemeMode::Dark => ThemeMode::System,
        }
    }
}

/// The app global every view reads its colours from (`current`). It is
/// replaced whole when the mode or the OS appearance changes.
#[derive(Clone)]
pub struct Theme {
    /// The resolved palette.
    pub colors: Colors,
    /// Whether `colors` is the dark palette, whatever `mode` says.
    pub is_dark: bool,
    /// The mode that produced `colors`, which the theme toggle shows.
    pub mode: ThemeMode,
}

impl Theme {
    /// The dark palette, as `System` resolves it on a dark OS.
    pub fn dark() -> Self {
        Self {
            colors: Colors::dark(),
            is_dark: true,
            mode: ThemeMode::System,
        }
    }

    /// The light palette, as `System` resolves it on a light OS.
    pub fn light() -> Self {
        Self {
            colors: Colors::light(),
            is_dark: false,
            mode: ThemeMode::System,
        }
    }

    /// The colour of an HTTP method or protocol label, in any case. An
    /// unknown label (they come from user files) gets the neutral text colour.
    pub fn method_color(&self, method: &str) -> Hsla {
        match method.to_uppercase().as_str() {
            "GET" => self.colors.method_get,
            "POST" => self.colors.method_post,
            "PUT" => self.colors.method_put,
            "PATCH" => self.colors.method_patch,
            "DELETE" => self.colors.method_delete,
            "HEAD" => self.colors.method_head,
            "OPTIONS" => self.colors.method_options,
            "WS" | "WEBSOCKET" | "SIO" | "SOCKET.IO" => self.colors.protocol_ws,
            "GRPC" | "TRPC" => self.colors.protocol_grpc,
            "GQL" | "GRAPHQL" => self.colors.protocol_graphql,
            _ => self.colors.text_secondary,
        }
    }

    /// The colour of a status code's class; a code outside 2xx to 5xx gets
    /// the neutral text colour.
    pub fn status_color(&self, status: u16) -> Hsla {
        match status {
            200..=299 => self.colors.status_success,
            300..=399 => self.colors.status_redirect,
            400..=499 => self.colors.status_client_error,
            500..=599 => self.colors.status_server_error,
            _ => self.colors.text_secondary,
        }
    }
}

impl gpui::Global for Theme {}

fn theme_for_appearance(appearance: gpui::WindowAppearance, mode: ThemeMode) -> Theme {
    let mut theme = match mode {
        ThemeMode::Light => Theme::light(),
        ThemeMode::Dark => Theme::dark(),
        ThemeMode::System => match appearance {
            gpui::WindowAppearance::Light | gpui::WindowAppearance::VibrantLight => Theme::light(),
            gpui::WindowAppearance::Dark | gpui::WindowAppearance::VibrantDark => Theme::dark(),
        },
    };
    theme.mode = mode;
    theme
}

/// Install `theme` as the global and bring gpui-component's theme (which
/// draws every `Input`, `Button`, dialog and popover, including the code
/// editors' active line) to the same light/dark mode and palette, otherwise a
/// light Protide renders dark editor chrome.
fn install(theme: Theme, cx: &mut App) {
    let mode = if theme.is_dark {
        gpui_component::ThemeMode::Dark
    } else {
        gpui_component::ThemeMode::Light
    };
    gpui_component::Theme::change(mode, None, cx);
    let t = gpui_component::Theme::global_mut(cx);
    t.radius = gpui::px(0.0);
    t.radius_lg = gpui::px(0.0);
    t.shadow = false;
    t.mono_font_family = MONO_FONT.into();
    let c = &theme.colors;
    let k = &mut t.colors;
    k.window_border = gpui::transparent_black();
    k.ring = c.focus_ring;
    k.foreground = c.text_primary;
    k.muted_foreground = c.text_secondary;
    // Dialogs draw on `background`; the main window paints its own.
    k.background = c.bg_elevated;
    k.popover = c.bg_elevated;
    k.popover_foreground = c.text_primary;
    k.border = c.border_control;
    k.input = c.border_control;
    k.overlay = c.overlay;
    // Menu and list items highlight with `accent`.
    k.accent = c.menu_hover;
    k.accent_foreground = c.text_primary;
    (k.primary, k.button_primary) = (c.accent, c.accent);
    (k.primary_hover, k.button_primary_hover) = (c.accent_hover, c.accent_hover);
    (k.primary_active, k.button_primary_active) = (c.accent_hover, c.accent_hover);
    (k.primary_foreground, k.button_primary_foreground) = (c.text_on_accent, c.text_on_accent);
    let danger_hover = c.error.opacity(DANGER_HOVER_OPACITY);
    (k.danger, k.button_danger) = (c.error, c.error);
    (k.danger_hover, k.button_danger_hover) = (danger_hover, danger_hover);
    (k.danger_active, k.button_danger_active) = (danger_hover, danger_hover);
    (k.danger_foreground, k.button_danger_foreground) = (c.text_on_accent, c.text_on_accent);
    (k.secondary, k.button_secondary, k.button) = (c.bg_elevated, c.bg_elevated, c.bg_elevated);
    let (hover, fg) = (c.menu_hover, c.text_primary);
    (k.secondary_hover, k.button_secondary_hover, k.button_hover) = (hover, hover, hover);
    (
        k.secondary_active,
        k.button_secondary_active,
        k.button_active,
    ) = (hover, hover, hover);
    (
        k.secondary_foreground,
        k.button_secondary_foreground,
        k.button_foreground,
    ) = (fg, fg, fg);
    t.tokens = gpui_component::ThemeTokens::from(&t.colors);
    let mut highlight = (*t.highlight_theme).clone();
    highlight.style.syntax = editor_syntax(c);
    t.highlight_theme = std::sync::Arc::new(highlight);
    cx.set_global(theme);
}

/// Code editors colour JSON tokens as the JSON tree does, in both modes.
fn editor_syntax(c: &Colors) -> gpui_component::highlighter::SyntaxColors {
    let style = |color: gpui::Hsla| serde_json::json!({ "color": color });
    serde_json::from_value(serde_json::json!({
        "property": style(c.info),
        "string": style(c.success),
        "number": style(c.method_put),
        "boolean": style(c.method_patch),
        "constant": style(c.text_secondary),
        "comment": style(c.text_muted),
        "punctuation": style(c.text_secondary),
        "punctuation.bracket": style(c.text_secondary),
        "punctuation.delimiter": style(c.text_secondary),
    }))
    .expect("syntax colours deserialize")
}

/// Initialize theme based on the persisted user preference (defaulting to
/// following the system light/dark setting).
///
/// `App::window_appearance()` reads the OS light or dark setting directly from
/// the platform (no `Window` required), matching how Zed's `SystemAppearance::init`
/// bootstraps its theme before any window exists.
///
/// On Linux this value comes from an async xdg-desktop-portal D-Bus query that
/// hasn't resolved yet at this point in startup, so it reports the platform's
/// hardcoded `Light` default rather than the real setting. Callers must also
/// call [`sync_with_window`] once a window exists (and keep it live via
/// `observe_window_appearance`) to pick up the real value and future changes.
pub fn init(cx: &mut App) {
    install(
        theme_for_appearance(cx.window_appearance(), ThemeMode::load()),
        cx,
    );
}

/// Sync the global theme again from a window's current appearance.
///
/// Call this from `observe_window_appearance` so the theme tracks the OS
/// setting after `init()` (whose reading can be stale, see above) and whenever
/// the user changes their system theme at runtime. Does nothing when the user has
/// pinned an explicit Light/Dark mode.
pub fn sync_with_window(window: &gpui::Window, cx: &mut App) {
    let mode = current(cx).mode;
    if mode != ThemeMode::System {
        return;
    }
    install(theme_for_appearance(window.appearance(), mode), cx);
}

/// Explicitly select a theme mode (System/Light/Dark), persist the choice,
/// and apply it immediately.
pub fn set_mode(mode: ThemeMode, window: &gpui::Window, cx: &mut App) {
    mode.save();
    install(theme_for_appearance(window.appearance(), mode), cx);
}

/// Cycle the theme mode (System -> Light -> Dark -> System) and apply it.
///
/// Cycles the *mode* itself, not the resolved colors, so the button's icon
/// (keyed off `theme.mode`, not `theme.is_dark`) changes on every click even
/// when System currently resolves to the same colors as Dark.
pub fn toggle(window: &gpui::Window, cx: &mut App) {
    set_mode(current(cx).mode.next(), window, cx);
}

/// A copy of the global theme, cheap enough to take once per render.
pub fn current<C: gpui::AppContext>(cx: &C) -> Theme {
    cx.read_global::<Theme, _>(|theme, _| theme.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::WindowAppearance;

    const ALL_MODES: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

    /// REGRESSION: the status bar's "Socket.IO" label fell through to grey.
    /// Labels arrive in any case, from the mode toggle and from history.
    #[test]
    fn every_protocol_label_maps_to_its_colour() {
        let theme = Theme::dark();
        let c = &theme.colors;
        for (label, colour) in [
            ("WebSocket", c.protocol_ws),
            ("websocket", c.protocol_ws),
            ("WEBSOCKET", c.protocol_ws),
            ("WS", c.protocol_ws),
            ("Socket.IO", c.protocol_ws),
            ("SIO", c.protocol_ws),
            ("gRPC", c.protocol_grpc),
            ("GRPC", c.protocol_grpc),
            ("tRPC", c.protocol_grpc),
            ("TRPC", c.protocol_grpc),
            ("GraphQL", c.protocol_graphql),
            ("GRAPHQL", c.protocol_graphql),
            ("GQL", c.protocol_graphql),
            ("get", c.method_get),
            ("Get", c.method_get),
            ("gEt", c.method_get),
        ] {
            assert_eq!(theme.method_color(label), colour, "{label}");
        }
    }

    // FIXED: light code editors kept gpui_component's own syntax palette,
    // unlike the JSON tree beside them.
    #[test]
    fn editor_keys_take_the_json_tree_key_colour() {
        for theme in [Theme::dark(), Theme::light()] {
            let key = editor_syntax(&theme.colors).style("property");
            assert_eq!(key.and_then(|s| s.color), Some(theme.colors.info));
        }
    }

    #[test]
    fn mode_survives_a_persistence_round_trip() {
        for mode in ALL_MODES {
            assert_eq!(ThemeMode::from_str(mode.as_str()), mode);
        }
    }

    #[test]
    fn an_unrecognised_persisted_mode_falls_back_to_system() {
        // A prefs file edited by hand, corrupted, or written by a build that knew
        // about a mode this one does not must not pin a wrong theme.
        for s in ["", "System", "DARK", "sepia", " light", "null"] {
            assert_eq!(
                ThemeMode::from_str(s),
                ThemeMode::System,
                "unexpected mode for {s:?}"
            );
        }
    }

    #[test]
    fn cycling_the_mode_visits_every_mode_and_returns_to_the_start() {
        let mut seen = vec![ThemeMode::System];
        let mut mode = ThemeMode::System;
        for _ in 0..3 {
            mode = mode.next();
            seen.push(mode);
        }
        assert_eq!(mode, ThemeMode::System, "three steps must close the cycle");
        assert_eq!(
            seen,
            vec![
                ThemeMode::System,
                ThemeMode::Light,
                ThemeMode::Dark,
                ThemeMode::System
            ]
        );
    }

    #[test]
    fn a_pinned_mode_ignores_the_system_appearance() {
        for appearance in [
            WindowAppearance::Light,
            WindowAppearance::VibrantLight,
            WindowAppearance::Dark,
            WindowAppearance::VibrantDark,
        ] {
            assert!(!theme_for_appearance(appearance, ThemeMode::Light).is_dark);
            assert!(theme_for_appearance(appearance, ThemeMode::Dark).is_dark);
        }
    }

    #[test]
    fn system_mode_follows_the_window_appearance() {
        for (appearance, want_dark) in [
            (WindowAppearance::Light, false),
            (WindowAppearance::VibrantLight, false),
            (WindowAppearance::Dark, true),
            (WindowAppearance::VibrantDark, true),
        ] {
            assert_eq!(
                theme_for_appearance(appearance, ThemeMode::System).is_dark,
                want_dark,
                "wrong resolution for {appearance:?}"
            );
        }
    }

    #[test]
    fn the_resolved_theme_remembers_which_mode_produced_it() {
        // The titlebar icon is keyed off `mode`, not `is_dark`, so a resolved
        // theme that forgot its mode would freeze the toggle button's icon.
        for mode in ALL_MODES {
            assert_eq!(
                theme_for_appearance(WindowAppearance::Dark, mode).mode,
                mode
            );
        }
    }

    #[gpui::test]
    fn gpui_component_follows_the_resolved_light_or_dark_theme(cx: &mut gpui::TestAppContext) {
        // A stale dark gpui-component theme painted the code editors' active
        // line near black under the light Protide theme.
        cx.update(|cx| {
            gpui_component::init(cx);
            for theme in [Theme::light(), Theme::dark(), Theme::light()] {
                let want_dark = theme.is_dark;
                let text = theme.colors.text_primary;
                install(theme, cx);
                let component = gpui_component::Theme::global(cx);
                assert_eq!(component.mode.is_dark(), want_dark);
                assert_eq!(component.colors.foreground, text);
                let active_line = component.highlight_theme.style.editor_active_line;
                let active_line = active_line.expect("default themes set an active line");
                assert_eq!(
                    active_line.l < 0.5,
                    want_dark,
                    "active line {active_line:?}"
                );
            }
        });
    }

    #[gpui::test]
    fn gpui_component_draws_square_corners_in_the_protide_palette(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            gpui_component::init(cx);
            for theme in [Theme::dark(), Theme::light()] {
                let c = theme.colors.clone();
                install(theme, cx);
                let component = gpui_component::Theme::global(cx);
                assert_eq!(component.radius, gpui::px(0.0));
                assert_eq!(component.radius_lg, gpui::px(0.0));
                assert_eq!(component.button_primary, c.accent);
                assert_eq!(component.button_primary_foreground, c.text_on_accent);
                assert_eq!(component.background, c.bg_elevated);
            }
        });
    }

    #[test]
    fn every_http_method_has_its_own_colour() {
        let theme = Theme::dark();
        let methods = ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
        for (i, a) in methods.iter().enumerate() {
            for b in &methods[i + 1..] {
                assert_ne!(
                    theme.method_color(a),
                    theme.method_color(b),
                    "{a} and {b} must be distinguishable"
                );
            }
        }
    }

    #[test]
    fn each_method_keeps_its_hue_in_both_themes() {
        // GET was green in dark and blue in light, where blue meant POST.
        let (light, dark) = (Theme::light(), Theme::dark());
        for m in ["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"] {
            let (l, d) = (light.method_color(m).h, dark.method_color(m).h);
            let diff = (l - d).abs().min(1.0 - (l - d).abs());
            assert!(diff * 360.0 < 1.0, "{m}: light hue {l} vs dark hue {d}");
        }
    }

    #[test]
    fn an_unknown_method_gets_the_neutral_colour_instead_of_panicking() {
        let theme = Theme::dark();
        // Empty, oversized and labels outside ASCII all reach method_color from
        // imported collections and .http files, which users write.
        for label in ["", "PURGE", "日本語", "🎉", "a".repeat(4096).as_str()] {
            assert_eq!(theme.method_color(label), theme.colors.text_secondary);
        }
    }

    #[test]
    fn status_colours_cover_every_class_boundary() {
        let theme = Theme::dark();
        for (status, want) in [
            (200, theme.colors.status_success),
            (299, theme.colors.status_success),
            (300, theme.colors.status_redirect),
            (399, theme.colors.status_redirect),
            (400, theme.colors.status_client_error),
            (499, theme.colors.status_client_error),
            (500, theme.colors.status_server_error),
            (599, theme.colors.status_server_error),
        ] {
            assert_eq!(theme.status_color(status), want, "status {status}");
        }
    }

    #[test]
    fn statuses_outside_the_known_classes_get_the_neutral_colour() {
        let theme = Theme::dark();
        // 0 is Protide's "no response yet / transport error" sentinel; 1xx and
        // 6xx and above are legal but unclassified codes a server can still send.
        for status in [0, 1, 100, 199, 600, 999, u16::MAX] {
            assert_eq!(
                theme.status_color(status),
                theme.colors.text_secondary,
                "status {status}"
            );
        }
    }

    #[test]
    fn the_light_and_dark_palettes_are_not_swapped() {
        let (light, dark) = (Theme::light(), Theme::dark());
        assert!(!light.is_dark);
        assert!(dark.is_dark);
        assert!(
            light.colors.bg_primary.l > dark.colors.bg_primary.l,
            "the light theme's background must be lighter than the dark theme's"
        );
        assert!(
            light.colors.text_primary.l < dark.colors.text_primary.l,
            "the light theme's text must be darker than the dark theme's"
        );
    }

    #[test]
    fn both_palettes_separate_foreground_from_background() {
        // Not a contrast ratio check (appearance is out of scope), just a guard
        // against a palette edit that leaves text invisible on its own bg.
        for theme in [Theme::light(), Theme::dark()] {
            assert!(
                (theme.colors.text_primary.l - theme.colors.bg_primary.l).abs() > 0.3,
                "text_primary must be clearly separated from bg_primary"
            );
        }
    }
}
