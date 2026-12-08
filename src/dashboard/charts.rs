use std::f32::consts::PI;

use arrayvec::ArrayVec;
use gpui::{
    Background, Bounds, FontWeight, Hsla, PathBuilder, Pixels, Point, SharedString, Window,
    canvas, div, point, prelude::*, px, quad, relative, size,
};

use crate::config::RateUnit;
use crate::dashboard::theme;
use crate::telemetry::{self, HistoryBucket};

const CHART_PAD_X: f32 = 4.0;
const CHART_PAD_Y: f32 = 8.0;
const MAX_WAVEFORM_POINTS: usize = 160;
const SPARKLINE_POINTS: usize = 48;

/// Renders the vector NetFlash squircle & lightning brand emblem for sidebar and headers.
pub fn brand_logo(size_px: f32) -> impl IntoElement {
    div()
        .size(px(size_px))
        .flex_shrink_0()
        .rounded(px((size_px * 0.28).max(theme::RADIUS_CONTROL)))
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
        .size(px(16.0))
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

/// Peak-preserving downsampler writing into a stack-allocated fixed buffer (`<= N` points).
fn downsample_into<const N: usize>(samples: &[f32], max_points: usize) -> ArrayVec<f32, N> {
    let mut out = ArrayVec::new();
    let cap = max_points.min(N);
    if cap == 0 || samples.is_empty() {
        return out;
    }
    if samples.len() <= cap || cap < 4 {
        for &val in samples.iter().take(cap) {
            out.push(val);
        }
        return out;
    }
    let step = (samples.len() - 1) as f32 / (cap - 1) as f32;
    for i in 0..cap - 1 {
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

/// Compact hero-card sparkline built from the downsampled sample series (<= 48 points).
pub fn mini_sparkline(samples: &[f32], color_hex: u32, height_px: f32) -> impl IntoElement {
    let series = downsample_into::<SPARKLINE_POINTS>(samples, SPARKLINE_POINTS);
    let peak = series.iter().copied().fold(0.0_f32, f32::max).max(1.0) * 1.15;

    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            if f32::from(bounds.size.width) <= 12.0 || f32::from(bounds.size.height) <= 8.0 {
                return;
            }
            if series.len() < 2 {
                return;
            }
            let mut pts = ArrayVec::<Point<Pixels>, SPARKLINE_POINTS>::new();
            fill_sample_points(bounds, &series, peak, 2.0, 2.0, &mut pts);
            if pts.len() < 2 {
                return;
            }
            let bottom_y = px(f32::from(bounds.top()) + f32::from(bounds.size.height) - 2.0);
            paint_area_and_line(&pts, bottom_y, color_hex, 0.16, 1.6, false, window);
        },
    )
    .w_full()
    .h(px(height_px))
}

/// Renders live Download (emerald) vs Upload (amber) waveforms with 3 horizontal gridlines,
/// Y-axis value labels (max, half, 0), and `-60s / -30s / now` X-axis labels.
pub fn dual_bandwidth_chart(
    rx_series: &[f32],
    tx_series: &[f32],
    unit: RateUnit,
    height_px: f32,
) -> impl IntoElement {
    let series_a = downsample_into::<MAX_WAVEFORM_POINTS>(rx_series, MAX_WAVEFORM_POINTS);
    let series_b = downsample_into::<MAX_WAVEFORM_POINTS>(tx_series, MAX_WAVEFORM_POINTS);
    let peak_a = series_a.iter().copied().fold(0.0_f32, f32::max);
    let peak_b = series_b.iter().copied().fold(0.0_f32, f32::max);
    let scale_max = peak_a.max(peak_b).max(1024.0) * 1.15;

    let max_label = SharedString::from(telemetry::format_rate(scale_max as u64, unit));
    let half_label = SharedString::from(telemetry::format_rate((scale_max * 0.5) as u64, unit));
    let zero_label = SharedString::from(telemetry::format_rate(0, unit));

    dual_series_with_axes(
        series_a,
        theme::ACCENT_EMERALD,
        series_b,
        theme::ACCENT_AMBER,
        scale_max,
        max_label,
        half_label,
        zero_label,
        Some(["-60s", "-30s", "now"]),
        height_px,
    )
}

/// Renders CPU and Memory utilization trends on a fixed `0..=100%` scale with 3 gridlines.
pub fn dual_percent_chart(
    cpu_series: &[f32],
    mem_series: &[f32],
    height_px: f32,
) -> impl IntoElement {
    let series_a = downsample_into::<MAX_WAVEFORM_POINTS>(cpu_series, MAX_WAVEFORM_POINTS);
    let series_b = downsample_into::<MAX_WAVEFORM_POINTS>(mem_series, MAX_WAVEFORM_POINTS);

    dual_series_with_axes(
        series_a,
        theme::ACCENT_CYAN,
        series_b,
        theme::ACCENT_VIOLET,
        100.0,
        SharedString::from("100%"),
        SharedString::from("50%"),
        SharedString::from("0%"),
        None,
        height_px,
    )
}

#[allow(clippy::too_many_arguments)]
fn dual_series_with_axes(
    series_a: ArrayVec<f32, MAX_WAVEFORM_POINTS>,
    color_a: u32,
    series_b: ArrayVec<f32, MAX_WAVEFORM_POINTS>,
    color_b: u32,
    scale_max: f32,
    y_max: SharedString,
    y_mid: SharedString,
    y_zero: SharedString,
    x_labels: Option<[&'static str; 3]>,
    height_px: f32,
) -> impl IntoElement {
    let y_axis_col = div()
        .w(px(64.0))
        .h(px(height_px))
        .flex_shrink_0()
        .py(px(2.0))
        .flex()
        .flex_col()
        .justify_between()
        .items_end()
        .pr_2()
        .text_size(px(theme::TEXT_CAPTION))
        .text_color(theme::color(theme::TEXT_MUTED))
        .child(y_max)
        .child(y_mid)
        .child(y_zero);

    let plot_canvas = canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            if !bounds_ready(bounds) {
                return;
            }
            paint_three_horizontal_gridlines(bounds, window);

            let mut pts = ArrayVec::<Point<Pixels>, MAX_WAVEFORM_POINTS>::new();
            let bottom_y = px(chart_bottom_y(bounds));
            if series_a.len() >= 2 {
                pts.clear();
                fill_sample_points(bounds, &series_a, scale_max, CHART_PAD_X, CHART_PAD_Y, &mut pts);
                paint_area_and_line(&pts, bottom_y, color_a, 0.18, 2.0, true, window);
            }
            if series_b.len() >= 2 {
                pts.clear();
                fill_sample_points(bounds, &series_b, scale_max, CHART_PAD_X, CHART_PAD_Y, &mut pts);
                paint_area_and_line(&pts, bottom_y, color_b, 0.15, 2.0, true, window);
            }
        },
    )
    .flex_1()
    .min_w_0()
    .h(px(height_px));

    let mut wrapper = div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(theme::SPACE_1))
        .child(
            div()
                .w_full()
                .flex()
                .flex_row()
                .items_stretch()
                .child(y_axis_col)
                .child(plot_canvas),
        );

    if let Some([t0, t1, t2]) = x_labels {
        wrapper = wrapper.child(
            div()
                .w_full()
                .pl(px(64.0))
                .flex()
                .flex_row()
                .justify_between()
                .text_size(px(theme::TEXT_CAPTION))
                .text_color(theme::color(theme::TEXT_MUTED))
                .child(t0)
                .child(t1)
                .child(t2),
        );
    }

    wrapper
}

/// Renders a 270-degree GPU radial arc gauge with thinner rounded-end stroke and threshold colors.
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
                    let stroke_w = (side * 0.062).clamp(4.5, 6.5);
                    let radius = side * 0.5 - stroke_w;
                    let start_rad = 0.75 * PI;
                    let full_sweep = 1.5 * PI;
                    let track_end = start_rad + full_sweep;

                    // Muted track + rounded caps
                    let track_color: Background = theme::hsla_alpha(theme::BORDER, 0.45).into();
                    paint_arc_stroke(
                        cx,
                        cy,
                        radius,
                        start_rad,
                        track_end,
                        48,
                        stroke_w,
                        track_color.clone(),
                        window,
                    );
                    paint_arc_cap(cx, cy, radius, start_rad, stroke_w, track_color.clone(), window);
                    paint_arc_cap(cx, cy, radius, track_end, stroke_w, track_color, window);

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
                            stroke_w,
                            arc_fill.clone(),
                            window,
                        );
                        let cap_start_col: Background = theme::color(semantic_hex).into();
                        let cap_end_col: Background = if clamped >= 70.0 {
                            theme::color(semantic_hex).into()
                        } else {
                            theme::color(accent_end).into()
                        };
                        paint_arc_cap(cx, cy, radius, start_rad, stroke_w, cap_start_col, window);
                        paint_arc_cap(cx, cy, radius, end_rad, stroke_w, cap_end_col, window);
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
                        .text_size(px(18.0))
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::color(theme::TEXT_PRIMARY))
                        .child(format!("{clamped:.1}%")),
                )
                .child(
                    div()
                        .text_size(px(theme::TEXT_CAPTION))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::color(theme::TEXT_MUTED))
                        .child(caption),
                ),
        )
}

/// Renders the grouped Download (emerald) vs Upload (amber) bar chart plot and axes.
/// Returns labels separately if callers want hover targets over each bar slot.
pub fn transfer_bar_chart_plot(
    buckets: &[HistoryBucket],
    hovered_idx: Option<usize>,
    height_px: f32,
) -> impl IntoElement {
    let max_val = buckets
        .iter()
        .map(|b| b.rx_bytes.max(b.tx_bytes))
        .max()
        .unwrap_or(0)
        .max(1024);
    let max_label = SharedString::from(telemetry::format_bytes(max_val));
    let mid_label = SharedString::from(telemetry::format_bytes(max_val / 2));
    let zero_label = SharedString::from("0 B");

    let mut bars: ArrayVec<(u64, u64), MAX_WAVEFORM_POINTS> = ArrayVec::new();
    for b in buckets.iter().take(MAX_WAVEFORM_POINTS) {
        bars.push((b.rx_bytes, b.tx_bytes));
    }
    let scale_max = max_val as f32;

    div()
        .w_full()
        .flex()
        .flex_row()
        .items_stretch()
        .child(
            div()
                .w(px(64.0))
                .h(px(height_px))
                .flex_shrink_0()
                .py(px(2.0))
                .flex()
                .flex_col()
                .justify_between()
                .items_end()
                .pr_2()
                .text_size(px(theme::TEXT_CAPTION))
                .text_color(theme::color(theme::TEXT_MUTED))
                .child(max_label)
                .child(mid_label)
                .child(zero_label),
        )
        .child(
            canvas(
                |_, _, _| {},
                move |bounds, _, window, _| {
                    if !bounds_ready(bounds) {
                        return;
                    }
                    paint_three_horizontal_gridlines(bounds, window);
                    if bars.is_empty() {
                        return;
                    }

                    let left = f32::from(bounds.left()) + CHART_PAD_X;
                    let top = f32::from(bounds.top()) + CHART_PAD_Y;
                    let usable_w = (f32::from(bounds.size.width) - CHART_PAD_X * 2.0).max(1.0);
                    let usable_h = (f32::from(bounds.size.height) - CHART_PAD_Y * 2.0).max(1.0);
                    let bottom_y = top + usable_h;

                    let count = bars.len();
                    let slot_w = usable_w / count as f32;
                    let group_pad = (slot_w * 0.24).clamp(2.0, 12.0);
                    let inner_gap = (slot_w * 0.08).clamp(1.0, 4.0);
                    let bar_w = ((slot_w - group_pad - inner_gap) * 0.5).clamp(2.0, 20.0);
                    let pair_w = bar_w * 2.0 + inner_gap;

                    for (i, &(rx, tx)) in bars.iter().enumerate() {
                        let slot_x = left + i as f32 * slot_w;
                        if hovered_idx == Some(i) {
                            window.paint_quad(quad(
                                Bounds {
                                    origin: point(px(slot_x + 1.0), px(top)),
                                    size: size(px((slot_w - 2.0).max(2.0)), px(usable_h)),
                                },
                                px(4.0),
                                theme::hsla_alpha(theme::TEXT_PRIMARY, 0.06),
                                px(0.0),
                                gpui::transparent_black(),
                                Default::default(),
                            ));
                        }
                        let start_x = slot_x + (slot_w - pair_w) * 0.5;
                        paint_bar_column(
                            start_x,
                            bottom_y,
                            bar_w,
                            usable_h,
                            rx as f32 / scale_max,
                            theme::ACCENT_EMERALD,
                            hovered_idx == Some(i),
                            window,
                        );
                        paint_bar_column(
                            start_x + bar_w + inner_gap,
                            bottom_y,
                            bar_w,
                            usable_h,
                            tx as f32 / scale_max,
                            theme::ACCENT_AMBER,
                            hovered_idx == Some(i),
                            window,
                        );
                    }
                },
            )
            .flex_1()
            .min_w_0()
            .h(px(height_px)),
        )
}

/// Samples up to `max_labels` X-axis labels cleanly for History bucket charts.
pub fn sample_axis_labels(buckets: &[HistoryBucket], max_labels: usize) -> Vec<String> {
    if buckets.is_empty() || max_labels == 0 {
        return Vec::new();
    }
    if buckets.len() <= max_labels {
        return buckets.iter().map(|b| b.label.clone()).collect();
    }
    let step = (buckets.len() - 1) as f32 / (max_labels - 1).max(1) as f32;
    let mut out = Vec::with_capacity(max_labels);
    for i in 0..max_labels {
        let idx = (i as f32 * step).round() as usize;
        out.push(buckets[idx.min(buckets.len() - 1)].label.clone());
    }
    out
}

/// Renders a horizontal progress bar scaled to `0.0..=100.0` percent.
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

fn paint_bar_column(
    x: f32,
    bottom_y: f32,
    width: f32,
    max_height: f32,
    ratio: f32,
    hex: u32,
    highlighted: bool,
    window: &mut Window,
) {
    let clamped = ratio.clamp(0.0, 1.0);
    let bar_h = if clamped > 0.0 {
        (max_height * clamped).max(4.0)
    } else {
        2.0
    };
    let y = bottom_y - bar_h;
    let top_alpha = if highlighted { 1.0 } else { 0.88 };
    let fill: Background = if clamped > 0.0 {
        theme::area_fill_gradient(hex, top_alpha)
    } else {
        theme::hsla_alpha(theme::BORDER_HIGHLIGHT, 0.30).into()
    };

    let radius = if clamped > 0.0 { 3.5 } else { 1.0 };
    window.paint_quad(quad(
        Bounds {
            origin: point(px(x), px(y)),
            size: size(px(width), px(bar_h)),
        },
        px(radius),
        fill,
        px(0.0),
        gpui::transparent_black(),
        Default::default(),
    ));

    // Square off bottom half when tall enough so only bar tops look rounded.
    if clamped > 0.0 && bar_h > 6.0 {
        let cap_h = (bar_h * 0.45).min(4.0);
        window.paint_quad(quad(
            Bounds {
                origin: point(px(x), px(bottom_y - cap_h)),
                size: size(px(width), px(cap_h)),
            },
            px(0.0),
            theme::hsla_alpha(hex, if highlighted { 0.35 } else { 0.22 }),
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

fn paint_three_horizontal_gridlines(bounds: Bounds<Pixels>, window: &mut Window) {
    let left = f32::from(bounds.left()) + CHART_PAD_X;
    let top = f32::from(bounds.top()) + CHART_PAD_Y;
    let usable_w = (f32::from(bounds.size.width) - CHART_PAD_X * 2.0).max(1.0);
    let usable_h = (f32::from(bounds.size.height) - CHART_PAD_Y * 2.0).max(1.0);

    for frac in [0.0_f32, 0.50, 1.0] {
        let y = px(top + usable_h * frac);
        window.paint_quad(quad(
            Bounds {
                origin: point(px(left), y),
                size: size(px(usable_w), px(1.0)),
            },
            px(0.0),
            theme::hsla_alpha(theme::BORDER, 0.32),
            px(0.0),
            gpui::transparent_black(),
            Default::default(),
        ));
    }
}

fn fill_sample_points<const N: usize>(
    bounds: Bounds<Pixels>,
    samples: &[f32],
    scale_max: f32,
    pad_x: f32,
    pad_y: f32,
    out: &mut ArrayVec<Point<Pixels>, N>,
) {
    let left = f32::from(bounds.left()) + pad_x;
    let top = f32::from(bounds.top()) + pad_y;
    let usable_w = (f32::from(bounds.size.width) - pad_x * 2.0).max(1.0);
    let usable_h = (f32::from(bounds.size.height) - pad_y * 2.0).max(1.0);
    let bottom_y = top + usable_h;
    let denom = (samples.len() - 1).max(1) as f32;

    for (i, &val) in samples.iter().enumerate() {
        let x = left + usable_w * (i as f32 / denom);
        let norm = (val / scale_max).clamp(0.0, 1.0);
        let y = bottom_y - norm * usable_h;
        out.push(point(px(x), px(y)));
    }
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

fn paint_area_and_line(
    pts: &[Point<Pixels>],
    bottom_y: Pixels,
    line_hex: u32,
    fill_alpha: f32,
    stroke_px: f32,
    show_live_dot: bool,
    window: &mut Window,
) {
    if pts.len() < 2 {
        return;
    }

    let mut fill = PathBuilder::fill();
    fill.move_to(point(pts[0].x, bottom_y));
    fill.line_to(pts[0]);
    append_smooth_spline(&mut fill, pts);
    fill.line_to(point(pts[pts.len() - 1].x, bottom_y));
    fill.close();
    if let Ok(path) = fill.build() {
        window.paint_path(path, theme::area_fill_gradient(line_hex, fill_alpha));
    }

    let mut stroke = PathBuilder::stroke(px(stroke_px));
    stroke.move_to(pts[0]);
    append_smooth_spline(&mut stroke, pts);
    if let Ok(path) = stroke.build() {
        window.paint_path(path, Hsla::from(theme::color(line_hex)));
    }

    if show_live_dot {
        if let Some(&tip) = pts.last() {
            paint_live_dot(tip, line_hex, window);
        }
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

fn paint_arc_cap(
    cx: f32,
    cy: f32,
    radius: f32,
    angle: f32,
    stroke_w: f32,
    fill: Background,
    window: &mut Window,
) {
    let half = stroke_w * 0.5;
    let x = cx + radius * angle.cos() - half;
    let y = cy + radius * angle.sin() - half;
    window.paint_quad(quad(
        Bounds {
            origin: point(px(x), px(y)),
            size: size(px(stroke_w), px(stroke_w)),
        },
        px(half),
        fill,
        px(0.0),
        gpui::transparent_black(),
        Default::default(),
    ));
}

fn paint_live_dot(center: Point<Pixels>, hex: u32, window: &mut Window) {
    let cx = f32::from(center.x);
    let cy = f32::from(center.y);
    window.paint_quad(quad(
        Bounds {
            origin: point(px(cx - 3.5), px(cy - 3.5)),
            size: size(px(7.0), px(7.0)),
        },
        px(3.5),
        theme::color(hex),
        px(1.5),
        theme::color(theme::BG_PANEL),
        Default::default(),
    ));
}
