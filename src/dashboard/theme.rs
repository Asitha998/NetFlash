use std::sync::atomic::{AtomicU8, Ordering};

use gpui::{
    Background, BoxShadow, ColorSpace, Hsla, Rgba, linear_color_stop, linear_gradient, point, px,
    rgb, rgba,
};

use crate::config::DashboardTheme;

// Spacing scale (4, 8, 12, 16, 24, 32)
pub const SPACE_1: f32 = 4.0;
pub const SPACE_2: f32 = 8.0;
pub const SPACE_3: f32 = 12.0;
pub const SPACE_4: f32 = 16.0;
pub const SPACE_6: f32 = 24.0;
pub const SPACE_8: f32 = 32.0;

// Radius scale (8 controls, 12 cards, 16 hero cards)
pub const RADIUS_CONTROL: f32 = 8.0;
pub const RADIUS_CARD: f32 = 12.0;
pub const RADIUS_HERO: f32 = 16.0;

// Typography scale
pub const TEXT_CAPTION: f32 = 11.0;
pub const TEXT_SECONDARY_PX: f32 = 12.0;
pub const TEXT_BODY: f32 = 13.0;
pub const TEXT_CARD_TITLE: f32 = 15.0;
pub const TEXT_PAGE_TITLE: f32 = 22.0;
pub const TEXT_HERO: f32 = 32.0;

pub const BG_BASE: u32 = 0xFF00_0001;
pub const BG_SIDEBAR: u32 = 0xFF00_0002;
pub const BG_PANEL: u32 = 0xFF00_0003;
pub const BG_PANEL_TOP: u32 = 0xFF00_0004;
pub const BG_SURFACE: u32 = 0xFF00_0005;
pub const BG_ELEVATED: u32 = 0xFF00_0006;
pub const BG_HOVER: u32 = 0xFF00_0007;

pub const BORDER: u32 = 0xFF00_0008;
pub const BORDER_SUBTLE: u32 = 0xFF00_0009;
pub const BORDER_HIGHLIGHT: u32 = 0xFF00_000A;

pub const TEXT_PRIMARY: u32 = 0xFF00_000B;
pub const TEXT_SECONDARY: u32 = 0xFF00_000C;
pub const TEXT_MUTED: u32 = 0xFF00_000D;

pub const ACCENT_CYAN: u32 = 0xFF00_000E;
pub const ACCENT_INDIGO: u32 = 0xFF00_000F;
pub const ACCENT_EMERALD: u32 = 0xFF00_0010;
pub const ACCENT_AMBER: u32 = 0xFF00_0011;
pub const ACCENT_VIOLET: u32 = 0xFF00_0012;
pub const ACCENT_PINK: u32 = 0xFF00_0013;

pub const STATUS_OK: u32 = 0xFF00_0014;
pub const STATUS_WARN: u32 = 0xFF00_0015;
pub const STATUS_CRIT: u32 = 0xFF00_0016;

/// Resolved color palette for a dashboard dark or light theme.
#[derive(Clone, Copy)]
pub struct Palette {
    pub bg_base: u32,
    pub bg_sidebar: u32,
    pub bg_panel: u32,
    pub bg_panel_top: u32,
    pub bg_surface: u32,
    pub bg_elevated: u32,
    pub bg_hover: u32,
    pub border: u32,
    pub border_subtle: u32,
    pub border_highlight: u32,
    pub text_primary: u32,
    pub text_secondary: u32,
    pub text_muted: u32,
    pub accent_cyan: u32,
    pub accent_indigo: u32,
    pub accent_emerald: u32,
    pub accent_amber: u32,
    pub accent_violet: u32,
    pub accent_pink: u32,
    pub status_ok: u32,
    pub status_warn: u32,
    pub status_crit: u32,
    pub border_alpha: f32,
    pub shadow_alpha: f32,
}

const OBSIDIAN_DARK: Palette = Palette {
    bg_base: 0x0b0f17,
    bg_sidebar: 0x0f141e,
    bg_panel: 0x131926,
    bg_panel_top: 0x161d2c,
    bg_surface: 0x171f2e,
    bg_elevated: 0x1d2738,
    bg_hover: 0x243045,
    border: 0x334155,
    border_subtle: 0x243044,
    border_highlight: 0x475569,
    text_primary: 0xf8fafc,
    text_secondary: 0xc2cfe0,
    text_muted: 0x94a3b8,
    accent_cyan: 0x38bdf8,
    accent_indigo: 0x6366f1,
    accent_emerald: 0x34d399,
    accent_amber: 0xf59e0b,
    accent_violet: 0xa78bfa,
    accent_pink: 0xec4899,
    status_ok: 0x22c55e,
    status_warn: 0xf59e0b,
    status_crit: 0xef4444,
    border_alpha: 0.45,
    shadow_alpha: 0.22,
};

const OLED_BLACK: Palette = Palette {
    bg_base: 0x000000,
    bg_sidebar: 0x050608,
    bg_panel: 0x0a0c10,
    bg_panel_top: 0x0d1016,
    bg_surface: 0x10131a,
    bg_elevated: 0x161b24,
    bg_hover: 0x1f2633,
    border: 0x2d3748,
    border_subtle: 0x1f2735,
    border_highlight: 0x3b475c,
    text_primary: 0xffffff,
    text_secondary: 0xcbd5e1,
    text_muted: 0x94a3b8,
    accent_cyan: 0x38bdf8,
    accent_indigo: 0x818cf8,
    accent_emerald: 0x34d399,
    accent_amber: 0xfbbf24,
    accent_violet: 0xc084fc,
    accent_pink: 0xf472b6,
    status_ok: 0x22c55e,
    status_warn: 0xf59e0b,
    status_crit: 0xf87171,
    border_alpha: 0.50,
    shadow_alpha: 0.0,
};

const MIDNIGHT_SLATE: Palette = Palette {
    bg_base: 0x0d1526,
    bg_sidebar: 0x111c33,
    bg_panel: 0x16233d,
    bg_panel_top: 0x192845,
    bg_surface: 0x1b2a47,
    bg_elevated: 0x213354,
    bg_hover: 0x293f66,
    border: 0x3b537a,
    border_subtle: 0x2b3f61,
    border_highlight: 0x52709e,
    text_primary: 0xf1f5f9,
    text_secondary: 0xc7d6ea,
    text_muted: 0x9cb0cc,
    accent_cyan: 0x22d3ee,
    accent_indigo: 0x60a5fa,
    accent_emerald: 0x4ade80,
    accent_amber: 0xfbbf24,
    accent_violet: 0xa78bfa,
    accent_pink: 0xf472b6,
    status_ok: 0x22c55e,
    status_warn: 0xf59e0b,
    status_crit: 0xef4444,
    border_alpha: 0.45,
    shadow_alpha: 0.20,
};

const DAYLIGHT_LIGHT: Palette = Palette {
    bg_base: 0xf3f6fa,
    bg_sidebar: 0xebf0f7,
    bg_panel: 0xffffff,
    bg_panel_top: 0xffffff,
    bg_surface: 0xf6f8fc,
    bg_elevated: 0xe9eef6,
    bg_hover: 0xdfe7f2,
    border: 0x94a3b8,
    border_subtle: 0xcbd5e1,
    border_highlight: 0x64748b,
    text_primary: 0x0f172a,
    text_secondary: 0x334155,
    text_muted: 0x4b5563,
    accent_cyan: 0x0284c7,
    accent_indigo: 0x4f46e5,
    accent_emerald: 0x059669,
    accent_amber: 0xd97706,
    accent_violet: 0x7c3aed,
    accent_pink: 0xdb2777,
    status_ok: 0x16a34a,
    status_warn: 0xd97706,
    status_crit: 0xdc2626,
    border_alpha: 0.35,
    shadow_alpha: 0.05,
};

const PAPER_WARM: Palette = Palette {
    bg_base: 0xf5f0e6,
    bg_sidebar: 0xede6d8,
    bg_panel: 0xfffdf9,
    bg_panel_top: 0xfffdf9,
    bg_surface: 0xf7f2e8,
    bg_elevated: 0xebe3d4,
    bg_hover: 0xe1d7c4,
    border: 0xa89b86,
    border_subtle: 0xd6cab6,
    border_highlight: 0x78716c,
    text_primary: 0x1c1917,
    text_secondary: 0x44403c,
    text_muted: 0x57534e,
    accent_cyan: 0x0f766e,
    accent_indigo: 0x4338ca,
    accent_emerald: 0x15803d,
    accent_amber: 0xc2410c,
    accent_violet: 0x6d28d9,
    accent_pink: 0xbe185d,
    status_ok: 0x15803d,
    status_warn: 0xc2410c,
    status_crit: 0xb91c1c,
    border_alpha: 0.38,
    shadow_alpha: 0.05,
};

static ACTIVE_THEME: AtomicU8 = AtomicU8::new(0);

/// Sets the active dashboard theme before painting a frame.
pub fn set_active(theme: DashboardTheme) {
    ACTIVE_THEME.store(theme as u8, Ordering::Relaxed);
}

/// Returns the palette for an arbitrary theme preset.
pub const fn palette_for(theme: DashboardTheme) -> &'static Palette {
    match theme {
        DashboardTheme::ObsidianDark => &OBSIDIAN_DARK,
        DashboardTheme::OledBlack => &OLED_BLACK,
        DashboardTheme::MidnightSlate => &MIDNIGHT_SLATE,
        DashboardTheme::DaylightLight => &DAYLIGHT_LIGHT,
        DashboardTheme::PaperWarm => &PAPER_WARM,
    }
}

/// Returns the currently active dashboard theme palette.
pub fn active_palette() -> &'static Palette {
    palette_for(DashboardTheme::from_u8(ACTIVE_THEME.load(Ordering::Relaxed)))
}

/// Resolves a semantic theme token (`0xFF00_00xx`) via the active palette, or returns
/// raw 24-bit RGB hex literals unchanged.
pub fn resolve_hex(token_or_hex: u32) -> u32 {
    if token_or_hex <= 0x00FF_FFFF {
        return token_or_hex;
    }
    let p = active_palette();
    match token_or_hex {
        BG_BASE => p.bg_base,
        BG_SIDEBAR => p.bg_sidebar,
        BG_PANEL => p.bg_panel,
        BG_PANEL_TOP => p.bg_panel_top,
        BG_SURFACE => p.bg_surface,
        BG_ELEVATED => p.bg_elevated,
        BG_HOVER => p.bg_hover,
        BORDER => p.border,
        BORDER_SUBTLE => p.border_subtle,
        BORDER_HIGHLIGHT => p.border_highlight,
        TEXT_PRIMARY => p.text_primary,
        TEXT_SECONDARY => p.text_secondary,
        TEXT_MUTED => p.text_muted,
        ACCENT_CYAN => p.accent_cyan,
        ACCENT_INDIGO => p.accent_indigo,
        ACCENT_EMERALD => p.accent_emerald,
        ACCENT_AMBER => p.accent_amber,
        ACCENT_VIOLET => p.accent_violet,
        ACCENT_PINK => p.accent_pink,
        STATUS_OK => p.status_ok,
        STATUS_WARN => p.status_warn,
        STATUS_CRIT => p.status_crit,
        _ => token_or_hex & 0x00FF_FFFF,
    }
}

/// Converts a theme token or RGB hex literal (`0xRRGGBB`) into an opaque `Rgba`.
pub fn color(hex: u32) -> Rgba {
    rgb(resolve_hex(hex))
}

/// Converts a theme token or RGB hex literal and alpha byte (`0..=255`) into a translucent `Rgba`.
pub fn color_alpha(hex: u32, alpha: u8) -> Rgba {
    let resolved = resolve_hex(hex);
    rgba((resolved << 8) | (alpha as u32))
}

/// Converts a theme token or RGB hex literal and normalized alpha (`0.0..=1.0`) into an `Hsla`.
pub fn hsla_alpha(hex: u32, alpha: f32) -> Hsla {
    let mut hsla = Hsla::from(rgb(resolve_hex(hex)));
    hsla.a = alpha.clamp(0.0, 1.0);
    hsla
}

/// Unified low-opacity 1px hairline border color for cards and inner dividers.
pub fn hairline_border() -> Rgba {
    let alpha = (active_palette().border_alpha * 255.0).round() as u8;
    color_alpha(BORDER, alpha)
}

/// Selects a semantic hex color based on utilization thresholds (70% warn, 85% critical).
pub fn usage_hex(percent: f32, default_hex: u32) -> u32 {
    if percent >= 85.0 {
        STATUS_CRIT
    } else if percent >= 70.0 {
        STATUS_WARN
    } else {
        default_hex
    }
}

/// Flat card surface with a barely perceptible top-to-bottom elevation tint.
pub fn panel_gradient() -> Background {
    linear_gradient(
        180.0,
        linear_color_stop(hsla_alpha(BG_PANEL_TOP, 1.0), 0.0),
        linear_color_stop(hsla_alpha(BG_PANEL, 1.0), 1.0),
    )
    .color_space(ColorSpace::Oklab)
}

/// Subtle metric-tinted gradient overlay used inside Overview hero cards.
pub fn hero_tint_gradient(accent_hex: u32) -> Background {
    linear_gradient(
        135.0,
        linear_color_stop(hsla_alpha(accent_hex, 0.08), 0.0),
        linear_color_stop(hsla_alpha(BG_PANEL, 0.0), 0.65),
    )
    .color_space(ColorSpace::Oklab)
}

/// Returns a horizontal Oklab gradient between two accent hex colors or tokens.
pub fn accent_gradient(start_hex: u32, end_hex: u32) -> Background {
    linear_gradient(
        90.0,
        linear_color_stop(color(start_hex), 0.0),
        linear_color_stop(color(end_hex), 1.0),
    )
    .color_space(ColorSpace::Oklab)
}

/// Returns a vertical Oklab gradient fill fading from `top_alpha` down to transparent.
pub fn area_fill_gradient(hex: u32, top_alpha: f32) -> Background {
    linear_gradient(
        180.0,
        linear_color_stop(hsla_alpha(hex, top_alpha), 0.0),
        linear_color_stop(hsla_alpha(hex, 0.0), 1.0),
    )
    .color_space(ColorSpace::Oklab)
}

/// Returns a single soft ambient shadow layer adapted to the active theme.
pub fn card_shadow() -> Vec<BoxShadow> {
    let alpha = active_palette().shadow_alpha;
    if alpha <= 0.001 {
        return Vec::new();
    }
    vec![BoxShadow {
        color: hsla_alpha(0x000000, alpha),
        offset: point(px(0.0), px(4.0)),
        blur_radius: px(12.0),
        spread_radius: px(-2.0),
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn relative_luminance(rgb_hex: u32) -> f64 {
        let comp = |shift: u32| -> f64 {
            let v = ((rgb_hex >> shift) & 0xff) as f64 / 255.0;
            if v <= 0.03928 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * comp(16) + 0.7152 * comp(8) + 0.0722 * comp(0)
    }

    fn contrast_ratio(a: u32, b: u32) -> f64 {
        let la = relative_luminance(a);
        let lb = relative_luminance(b);
        let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn five_dashboard_themes_resolve_distinct_palettes_and_keep_raw_literals() {
        let mut bases = std::collections::HashSet::new();
        for theme in [
            DashboardTheme::ObsidianDark,
            DashboardTheme::OledBlack,
            DashboardTheme::MidnightSlate,
            DashboardTheme::DaylightLight,
            DashboardTheme::PaperWarm,
        ] {
            set_active(theme);
            let bg = resolve_hex(BG_BASE);
            bases.insert(bg);
            assert_ne!(bg, resolve_hex(TEXT_PRIMARY));
        }
        assert_eq!(bases.len(), 5);

        set_active(DashboardTheme::OledBlack);
        assert_eq!(resolve_hex(BG_BASE), 0x000000);

        // Raw 24-bit hex literals must never be remapped.
        assert_eq!(resolve_hex(0x131e33), 0x131e33);
        assert_eq!(resolve_hex(0x16191f), 0x16191f);

        set_active(DashboardTheme::ObsidianDark);
    }

    #[test]
    fn all_five_themes_meet_wcag_aa_contrast_across_surfaces() {
        for theme in [
            DashboardTheme::ObsidianDark,
            DashboardTheme::OledBlack,
            DashboardTheme::MidnightSlate,
            DashboardTheme::DaylightLight,
            DashboardTheme::PaperWarm,
        ] {
            let p = palette_for(theme);
            for surface in [p.bg_base, p.bg_panel, p.bg_surface, p.bg_elevated] {
                for text in [p.text_primary, p.text_secondary, p.text_muted] {
                    let ratio = contrast_ratio(text, surface);
                    assert!(
                        ratio >= 4.5,
                        "theme {theme:?}: contrast {ratio:.2} < 4.5 for text {text:#08x} on {surface:#08x}"
                    );
                }
            }
        }
    }
}
