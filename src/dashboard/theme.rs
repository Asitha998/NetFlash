use gpui::{
    Background, BoxShadow, ColorSpace, Hsla, Rgba, linear_color_stop, linear_gradient, point, px,
    rgb, rgba,
};

pub const BG_BASE: u32 = 0x070a10;
pub const BG_SIDEBAR: u32 = 0x0a0f18;
pub const BG_PANEL: u32 = 0x0f1624;
pub const BG_PANEL_TOP: u32 = 0x162033;
pub const BG_SURFACE: u32 = 0x131c2c;
pub const BG_ELEVATED: u32 = 0x1c273c;
pub const BG_HOVER: u32 = 0x24334d;

pub const BORDER: u32 = 0x1f2b40;
pub const BORDER_SUBTLE: u32 = 0x172030;
pub const BORDER_HIGHLIGHT: u32 = 0x334766;

pub const TEXT_PRIMARY: u32 = 0xf8fafc;
pub const TEXT_SECONDARY: u32 = 0x94a3b8;
pub const TEXT_MUTED: u32 = 0x64748b;

pub const ACCENT_CYAN: u32 = 0x38bdf8;
pub const ACCENT_INDIGO: u32 = 0x6366f1;
pub const ACCENT_EMERALD: u32 = 0x34d399;
pub const ACCENT_AMBER: u32 = 0xf59e0b;
pub const ACCENT_VIOLET: u32 = 0xa78bfa;
pub const ACCENT_PINK: u32 = 0xec4899;

pub const STATUS_OK: u32 = 0x22c55e;
pub const STATUS_WARN: u32 = 0xf59e0b;
pub const STATUS_CRIT: u32 = 0xef4444;

/// Converts an RGB hex literal (`0xRRGGBB`) into an opaque `Rgba`.
pub fn color(hex: u32) -> Rgba {
    rgb(hex)
}

/// Converts an RGB hex literal and alpha byte (`0..=255`) into a translucent `Rgba`.
pub fn color_alpha(hex: u32, alpha: u8) -> Rgba {
    rgba((hex << 8) | (alpha as u32))
}

/// Converts an RGB hex literal and normalized alpha (`0.0..=1.0`) into an `Hsla`.
pub fn hsla_alpha(hex: u32, alpha: f32) -> Hsla {
    let mut hsla = Hsla::from(rgb(hex));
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
        linear_color_stop(hsla_alpha(BG_PANEL_TOP, 0.72), 0.0),
        linear_color_stop(hsla_alpha(BG_PANEL, 0.96), 1.0),
    )
    .color_space(ColorSpace::Oklab)
}

/// Returns a horizontal Oklab gradient between two accent hex colors.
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

/// Returns a subtle ambient drop shadow for elevated cards.
pub fn card_shadow() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: hsla_alpha(0x000000, 0.34),
        offset: point(px(0.0), px(6.0)),
        blur_radius: px(18.0),
        spread_radius: px(-2.0),
    }]
}
