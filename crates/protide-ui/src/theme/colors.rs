use gpui::{Hsla, rgb};

/// Color palette for the application
#[derive(Clone)]
pub struct Colors {
    // Backgrounds
    pub bg_primary: Hsla,
    pub bg_secondary: Hsla,
    pub bg_tertiary: Hsla,
    pub bg_elevated: Hsla,

    // Text
    pub text_primary: Hsla,
    pub text_secondary: Hsla,
    pub text_muted: Hsla,

    // Borders
    pub border: Hsla,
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

    // Interactive states
    pub hover_overlay: Hsla,
    pub active_overlay: Hsla,
    pub selected_bg: Hsla,

    // Focus indicator
    pub focus_ring: Hsla,
    pub focus_ring_error: Hsla,

    // Collaboration / sync
    pub team_accent: Hsla,
    pub sync_active: Hsla,

    // Modal backdrop
    pub overlay: Hsla,
}

impl Colors {
    pub fn dark() -> Self {
        Self {
            // Backgrounds - Zed-style ultra-dark IDE palette
            bg_primary: rgb(0x0d0d0f).into(),   // app bg
            bg_secondary: rgb(0x111113).into(), // sidebar bg
            bg_tertiary: rgb(0x131315).into(),  // panel bg (request/response)
            bg_elevated: rgb(0x1b1b1e).into(),  // input/elevated bg

            // Text
            text_primary: rgb(0xe4e4ed).into(),
            text_secondary: rgb(0x9898a7).into(),
            text_muted: rgb(0x818195).into(),

            // Borders
            border: rgb(0x252529).into(),
            border_focused: rgb(0x4ade80).into(),

            // Accent - green like Zed
            accent: rgb(0x4ade80).into(),
            accent_hover: rgb(0x6ee7a0).into(),

            // HTTP Methods - design spec colors
            method_get: rgb(0x4ade80).into(),     // green
            method_post: rgb(0x60a5fa).into(),    // blue
            method_put: rgb(0xfbbf24).into(),     // yellow
            method_patch: rgb(0xfb923c).into(),   // orange
            method_delete: rgb(0xf87171).into(),  // red
            method_head: rgb(0xa78bfa).into(),    // purple
            method_options: rgb(0x94a3b8).into(), // slate

            // Protocol colors
            protocol_ws: rgb(0x34d399).into(),      // emerald
            protocol_grpc: rgb(0x818cf8).into(),    // indigo
            protocol_graphql: rgb(0xf472b6).into(), // pink

            // Status codes
            status_success: rgb(0x4ade80).into(),
            status_redirect: rgb(0xfbbf24).into(),
            status_client_error: rgb(0xfb923c).into(),
            status_server_error: rgb(0xf87171).into(),

            // Semantic colors
            success: rgb(0x4ade80).into(),
            warning: rgb(0xfbbf24).into(),
            error: rgb(0xf87171).into(),
            info: rgb(0x60a5fa).into(),

            // Interactive states (white overlays for dark theme)
            hover_overlay: Hsla {
                h: 0.0,
                s: 0.0,
                l: 1.0,
                a: 0.035,
            },
            active_overlay: Hsla {
                h: 0.0,
                s: 0.0,
                l: 1.0,
                a: 0.055,
            },
            selected_bg: Hsla {
                h: 0.0,
                s: 0.0,
                l: 1.0,
                a: 0.055,
            },

            // Focus indicator
            focus_ring: rgb(0x4ade80).into(),
            focus_ring_error: rgb(0xf87171).into(),

            // Collaboration / sync
            team_accent: rgb(0x4ade80).into(), // green, matches accent
            sync_active: rgb(0x22c55e).into(), // brighter green for active state

            // Modal backdrop
            overlay: Hsla {
                h: 0.0,
                s: 0.0,
                l: 0.0,
                a: 0.5,
            },
        }
    }

    pub fn light() -> Self {
        Self {
            // Backgrounds
            bg_primary: rgb(0xffffff).into(),
            bg_secondary: rgb(0xf3f3f3).into(),
            bg_tertiary: rgb(0xe8e8e8).into(),
            bg_elevated: rgb(0xffffff).into(),

            // Text
            text_primary: rgb(0x1e1e1e).into(),
            text_secondary: rgb(0x4a4a4a).into(),
            text_muted: rgb(0x686868).into(),

            // Borders
            border: rgb(0xd4d4d4).into(),
            border_focused: rgb(0x006bb2).into(),

            // Accent
            accent: rgb(0x006bb2).into(),
            accent_hover: rgb(0x005a96).into(),

            // HTTP Methods: the dark palette's hues, darkened to 4.5:1 on every light background
            method_get: rgb(0x157739).into(),
            method_post: rgb(0x0763d4).into(),
            method_put: rgb(0x876203).into(),
            method_patch: rgb(0xa84e04).into(),
            method_delete: rgb(0xd10b0b).into(),
            method_head: rgb(0x460bf4).into(),
            method_options: rgb(0x576982).into(),

            // Protocol colors
            protocol_ws: rgb(0x047653).into(),
            protocol_grpc: rgb(0x4338ca).into(),
            protocol_graphql: rgb(0xc5216a).into(),

            // Status codes
            status_success: rgb(0x2c7730).into(),
            status_redirect: rgb(0xaa4d00).into(),
            status_client_error: rgb(0xc62828).into(),
            status_server_error: rgb(0xc62828).into(),

            // Semantic colors
            success: rgb(0x2c7730).into(),
            warning: rgb(0xaa4d00).into(),
            error: rgb(0xc62828).into(),
            info: rgb(0x006bb2).into(),

            // Interactive states (black overlays for light theme)
            hover_overlay: Hsla {
                h: 0.0,
                s: 0.0,
                l: 0.0,
                a: 0.04,
            },
            active_overlay: Hsla {
                h: 0.0,
                s: 0.0,
                l: 0.0,
                a: 0.08,
            },
            selected_bg: Hsla {
                h: 203.0 / 360.0,
                s: 1.0,
                l: 0.4,
                a: 0.15,
            },

            // Focus indicator
            focus_ring: rgb(0x006bb2).into(),
            focus_ring_error: rgb(0xc62828).into(),

            // Collaboration / sync
            team_accent: rgb(0x006bb2).into(), // blue, matches accent
            sync_active: rgb(0x007800).into(), // darker green for active

            // Modal backdrop
            overlay: Hsla {
                h: 0.0,
                s: 0.0,
                l: 0.0,
                a: 0.4,
            },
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

    /// Every text colour reaches MIN_TEXT_CONTRAST on every background, and
    /// primary text stays brighter than secondary, which stays brighter than muted.
    fn assert_text_reads(c: Colors) {
        let texts = [
            ("text_primary", c.text_primary),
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
            ("team_accent", c.team_accent),
            ("sync_active", c.sync_active),
        ];
        let backgrounds = [c.bg_primary, c.bg_secondary, c.bg_tertiary, c.bg_elevated];
        for (name, text) in texts {
            for bg in backgrounds {
                let ratio = contrast(text, bg);
                assert!(ratio >= MIN_TEXT_CONTRAST, "{name} is {ratio:.2}:1");
            }
        }
        let bg = c.bg_primary;
        assert!(contrast(c.text_primary, bg) > contrast(c.text_secondary, bg));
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
