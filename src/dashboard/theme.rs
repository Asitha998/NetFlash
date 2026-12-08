use std::sync::atomic::{AtomicU8, Ordering};

use gpui::{
    Background, BoxShadow, ColorSpace, Hsla, Rgba, linear_color_stop, linear_gradient, point, px,
    rgb, rgba,
};

use crate::config::DashboardTheme;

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
    pub shadow_alpha: f32,
}

const OBSIDIAN_DARK: Palette = Palette {
    bg_base: 0x06090f,
    bg_sidebar: 0x090e17,
    bg_panel: 0x0d1422,
    bg_panel_top: 0x131c2e,
    bg_surface: 0x111927,
    bg_elevated: 0x1a2538,
    bg_hover: 0x223049,
    border: 0x1e293b,
    border_subtle: 0x151f30,
    border_highlight: 0x334155,
    text_primary: 0xf8fafc,
    text_secondary: 0x94a3b8,
    text_muted: 0x64748b,
    accent_cyan: 0x38bdf8,
    accent_indigo: 0x6366f1,
    accent_emerald: 0x34d399,
    accent_amber: 0xf59e0b,
    accent_violet: 0xa78bfa,
    accent_pink: 0xec4899,
    status_ok: 0x22c55e,
    status_warn: 0xf59e0b,
    status_crit: 0xef4444,
    shadow_alpha: 0.34,
};

const OLED_BLACK: Palette = Palette {
    bg_base: 0x000000,
    bg_sidebar: 0x040507,
    bg_panel: 0x06080b,
    bg_panel_top: 0x0b0e14,
    bg_surface: 0x0a0d12,
    bg_elevated: 0x131822,
    bg_hover: 0x1b2331,
    border: 0x1a212e,
    border_subtle: 0x10151e,
    border_highlight: 0x2d384b,
    text_primary: 0xffffff,
    text_secondary: 0xa1adc2,
    text_muted: 0x69768c,
    accent_cyan: 0x38bdf8,
    accent_indigo: 0x818cf8,
    accent_emerald: 0x34d399,
    accent_amber: 0xfbbf24,
    accent_violet: 0xc084fc,
    accent_pink: 0xf472b6,
    status_ok: 0x22c55e,
    status_warn: 0xf59e0b,
    status_crit: 0xf87171,
    shadow_alpha: 0.0,
};

const MIDNIGHT_SLATE: Palette = Palette {
    bg_base: 0x0a1120,
    bg_sidebar: 0x0f192d,
    bg_panel: 0x14213a,
    bg_panel_top: 0x1a2a49,
    bg_surface: 0x172642,
    bg_elevated: 0x203356,
    bg_hover: 0x29406b,
    border: 0x263b61,
    border_subtle: 0x1c2d4c,
    border_highlight: 0x3c588a,
    text_primary: 0xf1f5f9,
    text_secondary: 0xa6b7d0,
    text_muted: 0x7185a4,
    accent_cyan: 0x22d3ee,
    accent_indigo: 0x60a5fa,
    accent_emerald: 0x4ade80,
    accent_amber: 0xfbbf24,
    accent_violet: 0xa78bfa,
    accent_pink: 0xf472b6,
    status_ok: 0x22c55e,
    status_warn: 0xf59e0b,
    status_crit: 0xef4444,
    shadow_alpha: 0.28,
};

const DAYLIGHT_LIGHT: Palette = Palette {
    bg_base: 0xf2f5fa,
    bg_sidebar: 0xe7edf6,
    bg_panel: 0xffffff,
    bg_panel_top: 0xf9fbff,
    bg_surface: 0xf4f7fc,
    bg_elevated: 0xe5ecf6,
    bg_hover: 0xd9e3f0,
    border: 0xd0dbe9,
    border_subtle: 0xe1e8f2,
    border_highlight: 0x9eb2ca,
    text_primary: 0x0f172a,
    text_secondary: 0x475569,
    text_muted: 0x64748b,
    accent_cyan: 0x0284c7,
    accent_indigo: 0x4f46e5,
    accent_emerald: 0x059669,
    accent_amber: 0xd97706,
    accent_violet: 0x7c3aed,
    accent_pink: 0xdb2777,
    status_ok: 0x16a34a,
    status_warn: 0xd97706,
    status_crit: 0xdc2626,
    shadow_alpha: 0.08,
};

const PAPER_WARM: Palette = Palette {
    bg_base: 0xf5f0e6,
    bg_sidebar: 0xebe4d6,
    bg_panel: 0xfffdf8,
    bg_panel_top: 0xfaf6ee,
    bg_surface: 0xf6f1e7,
    bg_elevated: 0xeae2d3,
    bg_hover: 0xdfd5c2,
    border: 0xd9cebc,
    border_subtle: 0xe7dfd0,
    border_highlight: 0xb2a48e,
    text_primary: 0x1c1917,
    text_secondary: 0x57534e,
    text_muted: 0x78716c,
    accent_cyan: 0x0f766e,
    accent_indigo: 0x4338ca,
    accent_emerald: 0x15803d,
    accent_amber: 0xc2410c,
    accent_violet: 0x6d28d9,
    accent_pink: 0xbe185d,
    status_ok: 0x15803d,
    status_warn: 0xc2410c,
    status_crit: 0xb91c1c,
    shadow_alpha: 0.08,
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

/// Returns a subtle vertical Oklab gradient for elevated dashboard cards.
pub fn panel_gradient() -> Background {
    linear_gradient(
        180.0,
        linear_color_stop(hsla_alpha(BG_PANEL_TOP, 0.85), 0.0),
        linear_color_stop(hsla_alpha(BG_PANEL, 0.98), 1.0),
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

/// Returns a subtle ambient drop shadow adapted to the active theme.
pub fn card_shadow() -> Vec<BoxShadow> {
    let alpha = active_palette().shadow_alpha;
    if alpha <= 0.001 {
        return Vec::new();
    }
    vec![BoxShadow {
        color: hsla_alpha(0x000000, alpha),
        offset: point(px(0.0), px(6.0)),
        blur_radius: px(18.0),
        spread_radius: px(-2.0),
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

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

        // Reset to default theme after test.
        set_active(DashboardTheme::ObsidianDark);
    }
}
