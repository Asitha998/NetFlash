use std::f32::consts::PI;

use gpui::{
    Background, Bounds, FontWeight, Hsla, PathBuilder, Pixels, Point, Window, canvas, div, point,
    prelude::*, px, quad, relative, size,
};

use crate::dashboard::theme;
use crate::telemetry::HistoryBucket;

const CHART_PAD_X: f32 = 4.0;
const CHART_PAD_Y: f32 = 8.0;
const MAX_WAVEFORM_POINTS: usize = 160;

/// Renders the vector NetFlash squircle & lightning brand emblem for sidebar and headers.
pub fn brand_logo(size_px: f32) -> impl IntoElement {
    div()
        .size(px(size_px))
        .flex_shrink_0()
        .rounded(px((size_px * 0.28).max(8.0)))
        .bg(theme::accent_gradient(0x131e33, 0x0b1220))
        .border_1()
        .border_color(theme::color_alpha(theme::ACCENT_CYAN, 115))
        .overflow_hidden()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let w = f32::from(bounds.size.width);
                    let h = f32::from(bounds.size.height);
                    if w < 10.0 || h < 10.0 {
                        return;
                    }
                    let ox = f32::from(bounds.left());
                    let oy = f32::from(bounds.top());

                    // Subtle ambient radial halo behind the lightning mark
                    let glow_r = w * 0.34;
                    window.paint_quad(quad(
                        Bounds {
                            origin: point(px(ox + w * 0.5 - glow_r), px(oy + h * 0.5 - glow_r)),
                            size: size(px(glow_r * 2.0), px(glow_r * 2.0)),
                        },
                        px(glow_r),
                        theme::hsla_alpha(theme::ACCENT_CYAN, 0.16),
                        px(0.0),
                        gpui::transparent_black(),
                        Default::default(),
                    ));

                    let pt = |u: f32, v: f32| point(px(ox + w * u), px(oy + h * v));

                    let mut bolt = PathBuilder::fill();
                    bolt.move_to(pt(0.58, 0.16));
                    bolt.line_to(pt(0.25, 0.54));
                    bolt.line_to(pt(0.47, 0.54));
                    bolt.line_to(pt(0.41, 0.84));
                    bolt.line_to(pt(0.75, 0.46));
                    bolt.line_to(pt(0.53, 0.46));
                    bolt.close();
                    if let Ok(path) = bolt.build() {
                        window.paint_path(
                            path,
                            theme::accent_gradient(theme::TEXT_PRIMARY, theme::ACCENT_CYAN),
                        );
                    }
                },
            )
            .size_full(),
        )
}

/// Renders a crisp vector icon (`0` = Overview pulse, `1` = History bars, `2` = Settings sliders).
pub fn nav_icon(kind: u8, active: bool) -> impl IntoElement {
    let hex = if active {
        theme::ACCENT_CYAN
    } else {
        theme::TEXT_SECONDARY
    };

    div()
        .size(px(15.0))
        .flex_shrink_0()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let w = f32::from(bounds.size.width);
                    let h = f32::from(bounds.size.height);
                    if w < 6.0 || h < 6.0 {
                        return;
                    }
                    let ox = f32::from(bounds.left());
                    let oy = f32::from(bounds.top());
                    let pt = |u: f32, v: f32| point(px(ox + w * u), px(oy + h * v));

                    match kind {
                        0 => {
                            let mut pulse = PathBuilder::stroke(px(1.6));
                            pulse.move_to(pt(0.06, 0.54));
                            pulse.line_to(pt(0.28, 0.54));
                            pulse.line_to(pt(0.42, 0.20));
                            pulse.line_to(pt(0.58, 0.80));
                            pulse.line_to(pt(0.72, 0.46));
                            pulse.line_to(pt(0.94, 0.46));
                            if let Ok(path) = pulse.build() {
                                window.paint_path(path, Hsla::from(theme::color(hex)));
                            }
                        }
                        1 => {
                            for (x_u, h_v) in [(0.12_f32, 0.42_f32), (0.41, 0.74), (0.70, 0.56)] {
                                let bar_h = h * h_v;
                                window.paint_quad(quad(
                                    Bounds {
                                        origin: point(px(ox + w * x_u), px(oy + h * 0.88 - bar_h)),
                                        size: size(px(w * 0.19), px(bar_h)),
                                    },
                                    px(1.5),
                                    theme::color(hex),
                                    px(0.0),
                                    gpui::transparent_black(),
                                    Default::default(),
                                ));
                            }
                        }
                        _ => {
                            for (track_v, knob_u) in [(0.32_f32, 0.64_f32), (0.68, 0.34)] {
                                window.paint_quad(quad(
                                    Bounds {
                                        origin: point(px(ox + w * 0.10), px(oy + h * track_v - 0.8)),
                                        size: size(px(w * 0.80), px(1.6)),
                                    },
                                    px(0.8),
                                    theme::hsla_alpha(hex, 0.55),
                                    px(0.0),
                                    gpui::transparent_black(),
                                    Default::default(),
                                ));
                                window.paint_quad(quad(
                                    Bounds {
                                        origin: point(px(ox + w * knob_u - 2.2), px(oy + h * track_v - 2.2)),
                                        size: size(px(4.4), px(4.4)),
                                    },
                                    px(2.2),
                                    theme::color(hex),
                                    px(0.0),
                                    gpui::transparent_black(),
                                    Default::default(),
                                ));
                            }
                        }
                    }
                },
            )
            .size_full(),
        )
}

/// Downsamples large waveforms cleanly while preserving peaks and the latest sample.
fn downsample_series(samples: &[f32], max_points: usize) -> Vec<f32> {
    if samples.len() <= max_points || max_points < 4 {
        return samples.to_vec();
    }
    let mut out = Vec::with_capacity(max_points);
    let step = (samples.len() - 1) as f32 / (max_points - 1) as f32;
    for i in 0..max_points - 1 {
        let start = (i as f32 * step).floor() as usize;
        let end = (((i + 1) as f32 * step).ceil() as usize).min(samples.len());
        let slice = &samples[start..end.max(start + 1)];
        let peak = slice.iter().copied().fold(0.0_f32, f32::max);
        out.push(peak);
    }
    if let Some(&last) = samples.last() {
        out.push(last);
    }
    out
}

/// Renders overlaid smooth Bezier spline waveforms with Oklab gradient fills and glowing live tips.
pub fn dual_bandwidth_chart(
    rx_series: Vec<f32>,
    tx_series: Vec<f32>,
    height_px: f32,
) -> impl IntoElement {
    dual_series_chart(
        rx_series,
        theme::ACCENT_EMERALD,
        tx_series,
        theme::ACCENT_AMBER,
        None,
        height_px,
    )
}

/// Renders CPU and Memory utilization trends on a fixed 0..=100% vertical scale.
pub fn dual_percent_chart(
    cpu_series: Vec<f32>,
    mem_series: Vec<f32>,
    height_px: f32,
) -> impl IntoElement {
    dual_series_chart(
        cpu_series,
        theme::ACCENT_CYAN,
        mem_series,
        theme::ACCENT_VIOLET,
        Some(100.0),
        height_px,
    )
}

fn dual_series_chart(
    series_a: Vec<f32>,
    color_a: u32,
    series_b: Vec<f32>,
    color_b: u32,
    fixed_max: Option<f32>,
    height_px: f32,
) -> impl IntoElement {
    let series_a = downsample_series(&series_a, MAX_WAVEFORM_POINTS);
    let series_b = downsample_series(&series_b, MAX_WAVEFORM_POINTS);
    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            if !bounds_ready(bounds) {
                return;
            }
            paint_grid(bounds, window);
            let scale_max = match fixed_max {
                Some(limit) => limit.max(1.0),
                None => {
                    let peak_a = series_a.iter().copied().fold(0.0_f32, f32::max);
                    let peak_b = series_b.iter().copied().fold(0.0_f32, f32::max);
                    peak_a.max(peak_b).max(1024.0) * 1.15
                }
            };
            if series_a.len() >= 2 {
                paint_series(bounds, &series_a, scale_max, color_a, 0.24, window);
            }
            if series_b.len() >= 2 {
                paint_series(bounds, &series_b, scale_max, color_b, 0.20, window);
            }
        },
    )
    .w_full()
    .h(px(height_px))
}

/// Renders a 270-degree GPU radial arc gauge with centered readout overlay.
pub fn radial_gauge(
    percent: f32,
    caption: &'static str,
    accent_start: u32,
    accent_end: u32,
    size_px: f32,
) -> impl IntoElement {
    let clamped = percent.clamp(0.0, 100.0);
    let semantic_hex = theme::usage_hex(clamped, accent_start);
    let arc_fill: Background = if clamped >= 70.0 {
        theme::color(semantic_hex).into()
    } else {
        theme::accent_gradient(accent_start, accent_end)
    };

    div()
        .relative()
        .size(px(size_px))
        .flex_shrink_0()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    let w = f32::from(bounds.size.width);
                    let h = f32::from(bounds.size.height);
                    let side = w.min(h);
                    if side <= 20.0 {
                        return;
                    }
                    let cx = f32::from(bounds.left()) + w * 0.5;
                    let cy = f32::from(bounds.top()) + h * 0.5 + 2.0;
                    let stroke_w = (side * 0.09).clamp(6.0, 10.0);
                    let radius = side * 0.5 - stroke_w;
                    let start_rad = 0.75 * PI;
                    let full_sweep = 1.5 * PI;

                    paint_arc_stroke(
                        cx,
                        cy,
                        radius,
                        start_rad,
                        start_rad + full_sweep,
                        48,
                        stroke_w,
                        theme::color(theme::BG_ELEVATED).into(),
                        window,
                    );

                    let ratio = clamped / 100.0;
                    if ratio > 0.005 {
                        let end_rad = start_rad + full_sweep * ratio;
                        let steps = ((ratio * 48.0).ceil() as usize).max(4);
                        paint_arc_stroke(
                            cx,
                            cy,
                            radius,
                            start_rad,
                            end_rad,
                            steps,
                            stroke_w + 5.0,
                            theme::hsla_alpha(semantic_hex, 0.16).into(),
                            window,
                        );
                        paint_arc_stroke(
                            cx,
                            cy,
                            radius,
                            start_rad,
                            end_rad,
                            steps,
                            stroke_w,
                            arc_fill.clone(),
                            window,
                        );
                        let tip =
                            point(px(cx + radius * end_rad.cos()), px(cy + radius * end_rad.sin()));
                        paint_glow_dot(tip, semantic_hex, window);
                    }
                },
            )
            .size_full(),
        )
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::color(theme::TEXT_PRIMARY))
                        .child(format!("{clamped:.1}%")),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::color(theme::TEXT_MUTED))
                        .child(caption),
                ),
        )
}

/// Renders a grouped Download (emerald) vs Upload (amber) GPU bar chart with X-axis labels.
pub fn transfer_bar_chart(buckets: Vec<HistoryBucket>, height_px: f32) -> impl IntoElement {
    let labels = sample_axis_labels(&buckets, 8);
    let bars: Vec<(u64, u64)> = buckets
        .into_iter()
        .map(|b| (b.rx_bytes, b.tx_bytes))
        .collect();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    if !bounds_ready(bounds) {
                        return;
                    }
                    paint_grid(bounds, window);
                    if bars.is_empty() {
                        return;
                    }

                    let max_val = bars
                        .iter()
                        .map(|&(rx, tx)| rx.max(tx))
                        .max()
                        .unwrap_or(0)
                        .max(1024) as f32;

                    let left = f32::from(bounds.left()) + CHART_PAD_X;
                    let top = f32::from(bounds.top()) + CHART_PAD_Y;
                    let usable_w = (f32::from(bounds.size.width) - CHART_PAD_X * 2.0).max(1.0);
                    let usable_h = (f32::from(bounds.size.height) - CHART_PAD_Y * 2.0).max(1.0);
                    let bottom_y = top + usable_h;

                    let count = bars.len();
                    let slot_w = usable_w / count as f32;
                    let group_pad = (slot_w * 0.22).clamp(2.0, 12.0);
                    let inner_gap = (slot_w * 0.08).clamp(1.0, 4.0);
                    let bar_w = ((slot_w - group_pad - inner_gap) * 0.5).clamp(2.0, 22.0);
                    let pair_w = bar_w * 2.0 + inner_gap;

                    for (i, &(rx, tx)) in bars.iter().enumerate() {
                        let start_x = left + i as f32 * slot_w + (slot_w - pair_w) * 0.5;
                        paint_bar_column(
                            start_x,
                            bottom_y,
                            bar_w,
                            usable_h,
                            rx as f32 / max_val,
                            theme::ACCENT_EMERALD,
                            window,
                        );
                        paint_bar_column(
                            start_x + bar_w + inner_gap,
                            bottom_y,
                            bar_w,
                            usable_h,
                            tx as f32 / max_val,
                            theme::ACCENT_AMBER,
                            window,
                        );
                    }
                },
            )
            .w_full()
            .h(px(height_px)),
        )
        .child(
            div()
                .w_full()
                .px_1()
                .flex()
                .flex_row()
                .justify_between()
                .children(labels.into_iter().map(|lbl| {
                    div()
                        .text_xs()
                        .text_color(theme::color(theme::TEXT_MUTED))
                        .child(lbl)
                })),
        )
}

/// Renders a horizontal gradient progress bar scaled to `0.0..=100.0` percent.
pub fn usage_bar(
    percent: f32,
    start_hex: u32,
    end_hex: u32,
    height_px: f32,
) -> impl IntoElement {
    let clamped = percent.clamp(0.0, 100.0);
    let ratio = clamped / 100.0;
    let fill_bg: Background = if clamped >= 85.0 {
        theme::color(theme::STATUS_CRIT).into()
    } else if clamped >= 70.0 {
        theme::color(theme::STATUS_WARN).into()
    } else {
        theme::accent_gradient(start_hex, end_hex)
    };

    div()
        .w_full()
        .h(px(height_px))
        .rounded_full()
        .bg(theme::color(theme::BG_ELEVATED))
        .overflow_hidden()
        .child(
            div()
                .h_full()
                .w(relative(ratio))
                .rounded_full()
                .bg(fill_bg),
        )
}

fn sample_axis_labels(buckets: &[HistoryBucket], max_labels: usize) -> Vec<String> {
    if buckets.is_empty() {
        return Vec::new();
    }
    if buckets.len() <= max_labels {
        return buckets.iter().map(|b| b.label.clone()).collect();
    }
    let step = (buckets.len() - 1) as f32 / (max_labels - 1) as f32;
    (0..max_labels)
        .map(|i| {
            let idx = (i as f32 * step).round() as usize;
            buckets[idx.min(buckets.len() - 1)].label.clone()
        })
        .collect()
}

fn paint_bar_column(
    x: f32,
    bottom_y: f32,
    width: f32,
    max_height: f32,
    ratio: f32,
    hex: u32,
    window: &mut Window,
) {
    let clamped = ratio.clamp(0.0, 1.0);
    let bar_h = if clamped > 0.0 {
        (max_height * clamped).max(3.0)
    } else {
        2.0
    };
    let y = bottom_y - bar_h;
    let fill: Background = if clamped > 0.0 {
        theme::area_fill_gradient(hex, 0.92)
    } else {
        theme::hsla_alpha(theme::BORDER_HIGHLIGHT, 0.35).into()
    };

    window.paint_quad(quad(
        Bounds {
            origin: point(px(x), px(y)),
            size: size(px(width), px(bar_h)),
        },
        px(3.0),
        fill,
        px(0.0),
        gpui::transparent_black(),
        Default::default(),
    ));

    if clamped > 0.0 {
        window.paint_quad(quad(
            Bounds {
                origin: point(px(x), px(y)),
                size: size(px(width), px(2.0)),
            },
            px(2.0),
            theme::color(hex),
            px(0.0),
            gpui::transparent_black(),
            Default::default(),
        ));
    }
}

fn bounds_ready(bounds: Bounds<Pixels>) -> bool {
    f32::from(bounds.size.width) > 12.0 && f32::from(bounds.size.height) > 18.0
}

fn chart_bottom_y(bounds: Bounds<Pixels>) -> f32 {
    let top = f32::from(bounds.top());
    let usable_h = (f32::from(bounds.size.height) - CHART_PAD_Y * 2.0).max(1.0);
    top + CHART_PAD_Y + usable_h
}

fn paint_grid(bounds: Bounds<Pixels>, window: &mut Window) {
    let left = f32::from(bounds.left()) + CHART_PAD_X;
    let top = f32::from(bounds.top()) + CHART_PAD_Y;
    let usable_w = (f32::from(bounds.size.width) - CHART_PAD_X * 2.0).max(1.0);
    let usable_h = (f32::from(bounds.size.height) - CHART_PAD_Y * 2.0).max(1.0);

    for frac in [0.25_f32, 0.50, 0.75] {
        let y = px(top + usable_h * frac);
        window.paint_quad(quad(
            Bounds {
                origin: point(px(left), y),
                size: size(px(usable_w), px(1.0)),
            },
            px(0.0),
            theme::hsla_alpha(theme::BORDER, 0.6),
            px(0.0),
            gpui::transparent_black(),
            Default::default(),
        ));

        let x = px(left + usable_w * frac);
        window.paint_quad(quad(
            Bounds {
                origin: point(x, px(top)),
                size: size(px(1.0), px(usable_h)),
            },
            px(0.0),
            theme::hsla_alpha(theme::BORDER_SUBTLE, 0.45),
            px(0.0),
            gpui::transparent_black(),
            Default::default(),
        ));
    }
}

fn sample_points(bounds: Bounds<Pixels>, samples: &[f32], scale_max: f32) -> Vec<Point<Pixels>> {
    let left = f32::from(bounds.left()) + CHART_PAD_X;
    let usable_w = (f32::from(bounds.size.width) - CHART_PAD_X * 2.0).max(1.0);
    let usable_h = (f32::from(bounds.size.height) - CHART_PAD_Y * 2.0).max(1.0);
    let bottom_y = chart_bottom_y(bounds);
    let denom = (samples.len() - 1).max(1) as f32;

    samples
        .iter()
        .enumerate()
        .map(|(i, &val)| {
            let x = left + usable_w * (i as f32 / denom);
            let norm = (val / scale_max).clamp(0.0, 1.0);
            let y = bottom_y - norm * usable_h;
            point(px(x), px(y))
        })
        .collect()
}

fn append_smooth_spline(builder: &mut PathBuilder, pts: &[Point<Pixels>]) {
    if pts.len() == 2 {
        builder.line_to(pts[1]);
        return;
    }
    for i in 1..pts.len() - 1 {
        let mid_x = (f32::from(pts[i].x) + f32::from(pts[i + 1].x)) * 0.5;
        let mid_y = (f32::from(pts[i].y) + f32::from(pts[i + 1].y)) * 0.5;
        builder.curve_to(point(px(mid_x), px(mid_y)), pts[i]);
    }
    if let Some(&last) = pts.last() {
        builder.line_to(last);
    }
}

fn paint_series(
    bounds: Bounds<Pixels>,
    samples: &[f32],
    scale_max: f32,
    line_hex: u32,
    fill_alpha: f32,
    window: &mut Window,
) {
    let pts = sample_points(bounds, samples, scale_max);
    if pts.len() < 2 {
        return;
    }
    let bottom_y = px(chart_bottom_y(bounds));

    let mut fill = PathBuilder::fill();
    fill.move_to(point(pts[0].x, bottom_y));
    fill.line_to(pts[0]);
    append_smooth_spline(&mut fill, &pts);
    fill.line_to(point(pts[pts.len() - 1].x, bottom_y));
    fill.close();
    if let Ok(path) = fill.build() {
        window.paint_path(path, theme::area_fill_gradient(line_hex, fill_alpha));
    }

    let mut glow = PathBuilder::stroke(px(5.0));
    glow.move_to(pts[0]);
    append_smooth_spline(&mut glow, &pts);
    if let Ok(path) = glow.build() {
        window.paint_path(path, theme::hsla_alpha(line_hex, 0.16));
    }

    let mut stroke = PathBuilder::stroke(px(2.2));
    stroke.move_to(pts[0]);
    append_smooth_spline(&mut stroke, &pts);
    if let Ok(path) = stroke.build() {
        window.paint_path(path, Hsla::from(theme::color(line_hex)));
    }

    if let Some(&tip) = pts.last() {
        paint_glow_dot(tip, line_hex, window);
    }
}

fn paint_arc_stroke(
    cx: f32,
    cy: f32,
    radius: f32,
    start_rad: f32,
    end_rad: f32,
    steps: usize,
    width_px: f32,
    fill: Background,
    window: &mut Window,
) {
    let mut builder = PathBuilder::stroke(px(width_px));
    for i in 0..=steps {
        let angle = start_rad + (end_rad - start_rad) * (i as f32 / steps as f32);
        let pt = point(px(cx + radius * angle.cos()), px(cy + radius * angle.sin()));
        if i == 0 {
            builder.move_to(pt);
        } else {
            builder.line_to(pt);
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, fill);
    }
}

fn paint_glow_dot(center: Point<Pixels>, hex: u32, window: &mut Window) {
    let cx = f32::from(center.x);
    let cy = f32::from(center.y);

    window.paint_quad(quad(
        Bounds {
            origin: point(px(cx - 6.0), px(cy - 6.0)),
            size: size(px(12.0), px(12.0)),
        },
        px(6.0),
        theme::hsla_alpha(hex, 0.28),
        px(0.0),
        gpui::transparent_black(),
        Default::default(),
    ));

    window.paint_quad(quad(
        Bounds {
            origin: point(px(cx - 3.0), px(cy - 3.0)),
            size: size(px(6.0), px(6.0)),
        },
        px(3.0),
        theme::color(hex),
        px(1.0),
        theme::color(theme::BG_PANEL),
        Default::default(),
    ));
}
