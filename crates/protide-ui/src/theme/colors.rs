use gpui::{Hsla, hsla, rgb, rgba};

/// Every colour the UI draws, one field per role, so the light and dark
/// palettes can never disagree on which roles exist.
#[derive(Clone)]
pub struct Colors {
    // Backgrounds
    pub bg_primary: Hsla,
    pub bg_secondary: Hsla,
    pub bg_tertiary: Hsla,
    /// Raised surfaces: selected rows, dialogs, menus, secondary buttons.
    pub bg_elevated: Hsla,
    /// Count chips, kbd keys, tooltips, an open menu button.
    pub bg_chip: Hsla,
    /// The bottom dock (console, mock server, runner).
    pub bg_dock: Hsla,

    // Text
    pub text_primary: Hsla,
    /// Between primary and secondary: button labels, dialog descriptions, kbd keys.
    pub text_soft: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,
    /// Text drawn on an accent or error fill (primary and danger buttons).
    pub text_on_accent: Hsla,

    // Borders
    pub border: Hsla,
    /// Inputs, buttons, menus and dialogs.
    pub border_control: Hsla,
    /// An empty checkbox.
    pub border_strong: Hsla,
    pub border_focused: Hsla,

    // Accent
    pub accent: Hsla,
    pub accent_hover: Hsla,

    // HTTP Methods
    pub method_get: Hsla,
    pub method_post: Hsla,
    pub method_put: Hsla,
    pub method_patch: Hsla,
    pub method_delete: Hsla,
    pub method_head: Hsla,
    pub method_options: Hsla,

    // Protocol colors
    pub protocol_ws: Hsla,
    pub protocol_grpc: Hsla,
    pub protocol_graphql: Hsla,

    // Status codes
    pub status_success: Hsla,
    pub status_redirect: Hsla,
    pub status_client_error: Hsla,
    pub status_server_error: Hsla,

    // Semantic colors
    pub success: Hsla,
    pub warning: Hsla,
    pub error: Hsla,
    pub info: Hsla,
    /// A `{{variable}}` reference in a URL or editor.
    pub variable: Hsla,

    // Interactive states
    pub hover_overlay: Hsla,
    pub active_overlay: Hsla,
    pub selected_bg: Hsla,
    /// Icon buttons and menu buttons under the pointer.
    pub hover: Hsla,
    /// Tree and list rows under the pointer.
    pub row_hover: Hsla,
    /// Menu items under the pointer.
    pub menu_hover: Hsla,

    // Focus indicator
    pub focus_ring: Hsla,
    pub focus_ring_error: Hsla,

    // Collaboration / sync
    pub team_accent: Hsla,
    pub sync_active: Hsla,
    /// The TEAM tag on console rows.
    pub team_tag_bg: Hsla,
    pub team_tag_fg: Hsla,
    /// The two avatar colour pairs peers alternate between.
    pub avatar_a_bg: Hsla,
    pub avatar_a_fg: Hsla,
    pub avatar_b_bg: Hsla,
    pub avatar_b_fg: Hsla,

    // Modal backdrop
    pub overlay: Hsla,
}

impl Colors {
    pub fn dark() -> Self {
        Self {
            bg_primary: rgb(0x0d0d0f).into(),   // app bg
            bg_secondary: rgb(0x0f0f12).into(), // aside
            bg_tertiary: rgb(0x131316).into(),  // inputs
            bg_elevated: rgb(0x18181d).into(),
            bg_chip: rgb(0x1c1c21).into(),
            bg_dock: rgb(0x0b0b0d).into(),

            text_primary: rgb(0xe4e4ed).into(),
            text_soft: rgb(0xa8a8b8).into(),
            text_secondary: rgb(0x9898a7).into(),
            text_muted: rgb(0x818195).into(),
            text_on_accent: rgb(0x0a0a0c).into(),

            border: rgb(0x222227).into(),
            border_control: rgb(0x2c2c33).into(),
            border_strong: rgb(0x3a3a44).into(),
            border_focused: rgb(0x4ade80).into(),

            // Nothing else is this green, so GET and success are desaturated.
            accent: rgb(0x4ade80).into(),
            accent_hover: rgb(0x6ee7a0).into(),

            method_get: rgb(0x6fd897).into(),
            method_post: rgb(0x7cb4fb).into(),
            method_put: rgb(0xf5c55a).into(),
            method_patch: rgb(0xf9a86a).into(),
            method_delete: rgb(0xf58b8b).into(),
            method_head: rgb(0xc9a5f8).into(),
            method_options: rgb(0xa8a8b8).into(),

            protocol_ws: rgb(0x5fd3b0).into(),
            protocol_grpc: rgb(0x9ba3fa).into(),
            protocol_graphql: rgb(0xf58fc4).into(),

            // Failures read red, not orange.
            status_success: rgb(0x86e0a6).into(),
            status_redirect: rgb(0xfbbf24).into(),
            status_client_error: rgb(0xf58b8b).into(),
            status_server_error: rgb(0xf58b8b).into(),

            success: rgb(0x86e0a6).into(),
            warning: rgb(0xf5c55a).into(),
            error: rgb(0xf58b8b).into(),
            info: rgb(0x7cb4fb).into(),
            variable: rgb(0xc9a5f8).into(),

            // White overlays for the dark theme
            hover_overlay: hsla(0.0, 0.0, 1.0, 0.035),
            active_overlay: hsla(0.0, 0.0, 1.0, 0.055),
            selected_bg: rgb(0x18181d).into(),
            hover: rgb(0x1a1a1f).into(),
            row_hover: rgb(0x151519).into(),
            menu_hover: rgb(0x222228).into(),

            focus_ring: rgb(0x4ade80).into(),
            focus_ring_error: rgb(0xf58b8b).into(),

            team_accent: rgb(0x4ade80).into(), // green, matches accent
            sync_active: rgb(0x22c55e).into(), // brighter green for active state
            team_tag_bg: rgb(0x1d2638).into(),
            team_tag_fg: rgb(0xb9cdf0).into(),
            avatar_a_bg: rgb(0x24324a).into(),
            avatar_a_fg: rgb(0xb9cdf0).into(),
            avatar_b_bg: rgb(0x35284a).into(),
            avatar_b_fg: rgb(0xd6c3f2).into(),

            overlay: rgba(0x0d0d0fb3).into(),
        }
    }

    pub fn light() -> Self {
        Self {
            bg_primary: rgb(0xffffff).into(),
            bg_secondary: rgb(0xf3f3f3).into(),
            // Inputs sit white on white, set off by their border.
            bg_tertiary: rgb(0xffffff).into(),
            bg_elevated: rgb(0xffffff).into(),
            bg_chip: rgb(0xe8e8e8).into(),
            bg_dock: rgb(0xffffff).into(),

            text_primary: rgb(0x1e1e1e).into(),
            text_soft: rgb(0x3a3a3a).into(),
            text_secondary: rgb(0x4a4a4a).into(),
            text_muted: rgb(0x686868).into(),
            text_on_accent: rgb(0xffffff).into(),

            border: rgb(0xd4d4d4).into(),
            border_control: rgb(0xd4d4d4).into(),
            border_strong: rgb(0xcfcfcf).into(),
            border_focused: rgb(0x006bb2).into(),

            accent: rgb(0x006bb2).into(),
            accent_hover: rgb(0x005a96).into(),

            // HTTP Methods: the dark palette's hues, darkened to 4.5:1 on every light background
            method_get: rgb(0x15763a).into(),
            method_post: rgb(0x0762d5).into(),
            method_put: rgb(0x895f03).into(),
            method_patch: rgb(0xa94c04).into(),
            method_delete: rgb(0xd10b0b).into(),
            method_head: rgb(0x852ef6).into(),
            method_options: rgb(0x626293).into(),

            protocol_ws: rgb(0x047653).into(),
            protocol_grpc: rgb(0x4338ca).into(),
            protocol_graphql: rgb(0xc5216a).into(),

            status_success: rgb(0x2c7730).into(),
            status_redirect: rgb(0xaa4d00).into(),
            status_client_error: rgb(0xc62828).into(),
            status_server_error: rgb(0xc62828).into(),

            success: rgb(0x2c7730).into(),
            warning: rgb(0xaa4d00).into(),
            error: rgb(0xc62828).into(),
            info: rgb(0x006bb2).into(),
            variable: rgb(0x852ef6).into(),

            // Black overlays for the light theme
            hover_overlay: hsla(0.0, 0.0, 0.0, 0.04),
            active_overlay: hsla(0.0, 0.0, 0.0, 0.08),
            selected_bg: hsla(203.0 / 360.0, 1.0, 0.4, 0.15),
            hover: hsla(0.0, 0.0, 0.0, 0.04),
            row_hover: hsla(0.0, 0.0, 0.0, 0.04),
            menu_hover: rgb(0xebebeb).into(),

            focus_ring: rgb(0x006bb2).into(),
            focus_ring_error: rgb(0xc62828).into(),

            team_accent: rgb(0x006bb2).into(), // blue, matches accent
            sync_active: rgb(0x007800).into(), // darker green for active
            team_tag_bg: rgb(0xdde7f7).into(),
            team_tag_fg: rgb(0x1d3f7a).into(),
            avatar_a_bg: rgb(0xd5e1f5).into(),
            avatar_a_fg: rgb(0x1d3f7a).into(),
            avatar_b_bg: rgb(0xe6dcf5).into(),
            avatar_b_fg: rgb(0x4b2a7a).into(),

            overlay: hsla(0.0, 0.0, 0.0, 0.4),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WCAG AA for body text.
    const MIN_TEXT_CONTRAST: f32 = 4.5;

    fn luminance(color: Hsla) -> f32 {
        let rgba = gpui::Rgba::from(color);
        let linear = |c: f32| {
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(rgba.r) + 0.7152 * linear(rgba.g) + 0.0722 * linear(rgba.b)
    }

    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let (x, y) = (luminance(a), luminance(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    fn assert_reads(name: &str, text: Hsla, bg: Hsla) {
        let ratio = contrast(text, bg);
        assert!(ratio >= MIN_TEXT_CONTRAST, "{name} is {ratio:.2}:1");
    }

    /// Every text colour reaches MIN_TEXT_CONTRAST on every background, and
    /// primary text stays brighter than soft, then secondary, then muted.
    fn assert_text_reads(c: Colors) {
        let texts = [
            ("text_primary", c.text_primary),
            ("text_soft", c.text_soft),
            ("text_secondary", c.text_secondary),
            ("text_muted", c.text_muted),
            ("accent", c.accent),
            ("accent_hover", c.accent_hover),
            ("method_get", c.method_get),
            ("method_post", c.method_post),
            ("method_put", c.method_put),
            ("method_patch", c.method_patch),
            ("method_delete", c.method_delete),
            ("method_head", c.method_head),
            ("method_options", c.method_options),
            ("protocol_ws", c.protocol_ws),
            ("protocol_grpc", c.protocol_grpc),
            ("protocol_graphql", c.protocol_graphql),
            ("status_success", c.status_success),
            ("status_redirect", c.status_redirect),
            ("status_client_error", c.status_client_error),
            ("status_server_error", c.status_server_error),
            ("success", c.success),
            ("warning", c.warning),
            ("error", c.error),
            ("info", c.info),
            ("variable", c.variable),
            ("team_accent", c.team_accent),
            ("sync_active", c.sync_active),
        ];
        let backgrounds = [
            c.bg_primary,
            c.bg_secondary,
            c.bg_tertiary,
            c.bg_elevated,
            c.bg_dock,
        ];
        for (name, text) in texts {
            for bg in backgrounds {
                assert_reads(name, text, bg);
            }
        }
        // Chips, kbd keys, tooltips and hovered menu items carry these texts.
        for bg in [c.bg_chip, c.menu_hover] {
            for (name, text) in &texts[..3] {
                assert_reads(name, *text, bg);
            }
        }
        for fill in [c.accent, c.accent_hover, c.error] {
            assert_reads("text_on_accent", c.text_on_accent, fill);
        }
        assert_reads("team_tag_fg", c.team_tag_fg, c.team_tag_bg);
        assert_reads("avatar_a_fg", c.avatar_a_fg, c.avatar_a_bg);
        assert_reads("avatar_b_fg", c.avatar_b_fg, c.avatar_b_bg);
        let bg = c.bg_primary;
        assert!(contrast(c.text_primary, bg) > contrast(c.text_soft, bg));
        assert!(contrast(c.text_soft, bg) > contrast(c.text_secondary, bg));
        assert!(contrast(c.text_secondary, bg) > contrast(c.text_muted, bg));
    }

    /// REGRESSION: method labels, muted text and warnings fell as low as
    /// 2.2:1 on the light panels.
    #[test]
    fn light_text_reads_on_every_light_background() {
        assert_text_reads(Colors::light());
    }

    /// REGRESSION: muted text was 1.6:1 and secondary text 4.4:1 on the
    /// dark panels.
    #[test]
    fn dark_text_reads_on_every_dark_background() {
        assert_text_reads(Colors::dark());
    }
}
