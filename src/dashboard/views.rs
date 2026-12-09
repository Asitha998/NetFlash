use std::sync::Arc;

use gpui::{
    AnyElement, Context, FontWeight, Image, ImageSource, ObjectFit, ScrollHandle, SharedString,
    div, img, point, prelude::*, px, relative,
};

use crate::app_tracker::{AppTrackingMode, AppUsageEntry};
use crate::config::{
    self, AppConfig, DashboardTheme, RateUnit, SpeedRowOrder, TaskbarFont, TaskbarFontWeight,
    WidgetColorStyle, WidgetLayout,
};
use crate::dashboard::{DashboardTab, NetFlashDashboard, charts, theme, updater};
use crate::ipc::HistoryRange;
use crate::telemetry::{self, AdapterSnapshot, TelemetrySample};

impl NetFlashDashboard {
    pub(super) fn render_sidebar(
        &self,
        viewport_w: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let icon_only = viewport_w > 0.0 && viewport_w < 1040.0;
        let sidebar_w = if icon_only { px(64.0) } else { px(228.0) };

        let status_hex = if self.connected_to_daemon {
            theme::STATUS_OK
        } else {
            theme::STATUS_WARN
        };
        let status_label = if self.connected_to_daemon {
            "LIVE"
        } else {
            "LOCAL"
        };
        let poll_label = match self.config.poll_interval_ms {
            500 => "500ms",
            2000 => "2s",
            _ => "1s",
        };
        let adapter_label = self
            .config
            .selected_adapter
            .clone()
            .unwrap_or_else(|| "Auto".to_string());

        let mut brand_row = div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap_3()
            .child(charts::brand_logo(if icon_only { 32.0 } else { 34.0 }));

        if !icon_only {
            brand_row = brand_row.justify_start().px_1().child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(theme::TEXT_CARD_TITLE))
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::color(theme::TEXT_PRIMARY))
                            .child("NetFlash"),
                    )
                    .child(
                        div()
                            .text_size(px(theme::TEXT_CAPTION))
                            .text_color(theme::color(theme::TEXT_MUTED))
                            .truncate()
                            .child("Network & Vitals"),
                    ),
            );
        }

        let nav_section = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(theme::SPACE_1))
            .child(sidebar_nav_item(
                "nav-overview",
                0,
                "Overview",
                "1",
                self.active_tab == DashboardTab::Overview,
                icon_only,
                cx,
                |this, cx| this.switch_tab(DashboardTab::Overview, cx),
            ))
            .child(sidebar_nav_item(
                "nav-history",
                1,
                "History",
                "2",
                self.active_tab == DashboardTab::History,
                icon_only,
                cx,
                |this, cx| this.switch_tab(DashboardTab::History, cx),
            ))
            .child(sidebar_nav_item(
                "nav-settings",
                2,
                "Settings",
                "3",
                self.active_tab == DashboardTab::Settings,
                icon_only,
                cx,
                |this, cx| this.switch_tab(DashboardTab::Settings, cx),
            ));

        let status_footer = if icon_only {
            div()
                .w_full()
                .py_2()
                .flex()
                .items_center()
                .justify_center()
                .child(div().size_2p5().rounded_full().bg(theme::color(status_hex)))
                .into_any_element()
        } else {
            div()
                .w_full()
                .p(px(theme::SPACE_3))
                .rounded(px(theme::RADIUS_CARD))
                .bg(theme::color(theme::BG_PANEL))
                .border_1()
                .border_color(theme::hairline_border())
                .flex()
                .flex_col()
                .gap(px(theme::SPACE_2))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(theme::TEXT_CAPTION))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::color(theme::TEXT_SECONDARY))
                                .child("DAEMON & PILL"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .px_2()
                                .py_0p5()
                                .rounded_full()
                                .bg(theme::color_alpha(status_hex, 26))
                                .child(div().size_1p5().rounded_full().bg(theme::color(status_hex)))
                                .child(
                                    div()
                                        .text_size(px(theme::TEXT_CAPTION))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::color(status_hex))
                                        .child(status_label),
                                ),
                        ),
                )
                .child(spec_row("Adapter", adapter_label))
                .child(spec_row(
                    "Cadence",
                    format!(
                        "{poll_label} \u{2022} {}",
                        telemetry::format_uptime(self.live.uptime_secs)
                    ),
                ))
                .child(spec_row(
                    "Today",
                    telemetry::format_bytes(
                        self.live
                            .today_rx_bytes
                            .saturating_add(self.live.today_tx_bytes),
                    ),
                ))
                .child(spec_row(
                    "Widget",
                    if self.config.show_taskbar_widget {
                        self.config.color_style.label().to_string()
                    } else {
                        "Hidden".to_string()
                    },
                ))
                .into_any_element()
        };

        div()
            .w(sidebar_w)
            .h_full()
            .flex_shrink_0()
            .bg(theme::color(theme::BG_SIDEBAR))
            .border_r_1()
            .border_color(theme::hairline_border())
            .px(px(if icon_only { theme::SPACE_2 } else { theme::SPACE_4 }))
            .py(px(theme::SPACE_4))
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(theme::SPACE_4))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(theme::SPACE_6))
                    .child(brand_row)
                    .child(nav_section),
            )
            .child(status_footer)
    }

    pub(super) fn render_top_bar(
        &self,
        viewport_w: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let compact = viewport_w > 0.0 && viewport_w < 1040.0;
        let narrow = viewport_w > 0.0 && viewport_w < 860.0;

        let update_pill = match &self.update_status {
            updater::UpdateStatus::Available(tag) => Some(
                div()
                    .id("top-update-available-btn")
                    .flex_shrink_0()
                    .px_2p5()
                    .py_1()
                    .rounded_full()
                    .bg(theme::color_alpha(theme::ACCENT_CYAN, 26))
                    .border_1()
                    .border_color(theme::color_alpha(theme::ACCENT_CYAN, 110))
                    .text_size(px(theme::TEXT_CAPTION))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::color(theme::ACCENT_CYAN))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::color_alpha(theme::ACCENT_CYAN, 42)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.switch_tab(DashboardTab::Settings, cx);
                    }))
                    .child(format!("Update available ({tag})"))
                    .into_any_element(),
            ),
            _ => None,
        };

        let (title, subtitle) = match self.active_tab {
            DashboardTab::Overview => (
                "Overview",
                "Real-time throughput, processor vitals, and per-application traffic",
            ),
            DashboardTab::History => (
                "History",
                "Hourly, 7-day, and 30-day totals with per-application history",
            ),
            DashboardTab::Settings => (
                "Settings",
                "Appearance, taskbar widget formatting, telemetry, startup, and updates",
            ),
        };

        let mut left = div()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(px(theme::TEXT_PAGE_TITLE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::color(theme::TEXT_PRIMARY))
                    .child(title),
            );

        if !narrow {
            left = left.child(
                div()
                    .text_size(px(theme::TEXT_SECONDARY_PX))
                    .text_color(theme::color(theme::TEXT_MUTED))
                    .truncate()
                    .child(subtitle),
            );
        }

        let mut right = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(theme::SPACE_2))
            .flex_shrink_0()
            .children(update_pill);

        // Keep Overview header calm by omitting redundant live pills already on hero cards & gauges.
        if self.active_tab != DashboardTab::Overview {
            let sample = &self.live.sample;
            let unit = self.config.rate_unit;
            let cpu_hex = theme::usage_hex(sample.cpu_pct, theme::ACCENT_CYAN);
            let mem_hex = theme::usage_hex(sample.mem_pct, theme::ACCENT_VIOLET);
            let gpu_hex = theme::usage_hex(sample.gpu_pct, theme::ACCENT_PINK);
            right = right
                .child(vital_chip(
                    theme::ACCENT_AMBER,
                    "\u{2191}",
                    telemetry::format_rate(sample.tx_bps, unit),
                ))
                .child(vital_chip(
                    theme::ACCENT_EMERALD,
                    "\u{2193}",
                    telemetry::format_rate(sample.rx_bps, unit),
                ))
                .child(vital_chip(
                    cpu_hex,
                    "CPU",
                    format!("{:.1}%", sample.cpu_pct),
                ))
                .child(vital_chip(
                    mem_hex,
                    "RAM",
                    format!("{:.1}%", sample.mem_pct),
                ))
                .children(self.config.show_gpu.then(|| {
                    vital_chip(gpu_hex, "GPU", format!("{:.1}%", sample.gpu_pct))
                }));
        }

        div()
            .w_full()
            .h(px(68.0))
            .flex_shrink_0()
            .px(px(if compact { theme::SPACE_4 } else { theme::SPACE_6 }))
            .bg(theme::color(theme::BG_BASE))
            .border_b_1()
            .border_color(theme::hairline_border())
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(px(theme::SPACE_3))
            .child(left)
            .child(right)
    }

    pub(super) fn render_status_banner(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let (msg, ok) = self.status_message.as_ref()?;
        let accent = if *ok {
            theme::STATUS_OK
        } else {
            theme::STATUS_WARN
        };

        Some(
            div()
                .w_full()
                .flex_shrink_0()
                .px(px(theme::SPACE_6))
                .py(px(theme::SPACE_2))
                .bg(theme::color_alpha(accent, 26))
                .border_b_1()
                .border_color(theme::color_alpha(accent, 90))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(theme::SPACE_3))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(theme::TEXT_SECONDARY_PX))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::color(theme::TEXT_PRIMARY))
                        .truncate()
                        .child(msg.clone()),
                )
                .child(
                    div()
                        .id("dismiss-banner")
                        .flex_shrink_0()
                        .px_2p5()
                        .py_1()
                        .rounded(px(theme::RADIUS_CONTROL))
                        .text_size(px(theme::TEXT_CAPTION))
                        .text_color(theme::color(theme::TEXT_SECONDARY))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::color(theme::BG_HOVER)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.status_message = None;
                            cx.notify();
                        }))
                        .child("Dismiss"),
                ),
        )
    }

    pub(super) fn render_overview(&mut self, viewport_w: f32) -> impl IntoElement {
        let compact = viewport_w > 0.0 && viewport_w < 1040.0;
        let narrow = viewport_w > 0.0 && viewport_w < 860.0;

        let sample = &self.live.sample;
        let stats = &self.live.stats;
        let unit = self.config.rate_unit;

        let rx_series: Vec<f32> = self
            .live
            .recent_samples
            .iter()
            .map(|s| s.rx_bps as f32)
            .collect();
        let tx_series: Vec<f32> = self
            .live
            .recent_samples
            .iter()
            .map(|s| s.tx_bps as f32)
            .collect();

        let available_mem = sample
            .mem_total_bytes
            .saturating_sub(sample.mem_used_bytes);

        let adapters = &self.live.adapters;
        let active_adapter_count = adapters.iter().filter(|a| a.is_up).count();

        let today_total = self
            .live
            .today_rx_bytes
            .saturating_add(self.live.today_tx_bytes);
        let budget_gb = self.config.daily_budget_gb;

        let top_apps = &self.live.top_apps;
        let max_app_bytes = top_apps
            .iter()
            .map(|a| a.total_rx_bytes.saturating_add(a.total_tx_bytes))
            .max()
            .unwrap_or(0)
            .max(1);
        let mut live_app_rows: Vec<AnyElement> = Vec::with_capacity(top_apps.len().min(64));
        for (idx, app) in top_apps.iter().take(64).enumerate() {
            let icon = self.icon_cache.get(app.exe_path.as_deref());
            live_app_rows.push(app_usage_row(
                idx,
                app,
                max_app_bytes,
                unit,
                true,
                compact,
                icon,
            ));
        }

        let mut adapter_rows: Vec<AnyElement> = Vec::with_capacity(adapters.len());
        for (idx, nic) in adapters.iter().enumerate() {
            adapter_rows.push(adapter_row(idx > 0, nic, unit, compact));
        }

        let app_mode_label = if !self.config.track_app_usage {
            "Disabled in Settings"
        } else {
            match self.live.app_tracking_mode {
                AppTrackingMode::ExactActive => "Exact TCP EStats",
                AppTrackingMode::ExactRequestedButNotElevated => "Run as Admin for Exact",
                AppTrackingMode::Estimate => "Socket + Process I/O",
            }
        };
        let show_estimate_chip = self.config.track_app_usage
            && self.live.app_tracking_mode != AppTrackingMode::ExactActive;

        let mut col = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(if compact { theme::SPACE_4 } else { 20.0 }))
            .child(responsive_two_col(
                narrow,
                speed_hero_card(
                    "Download Throughput",
                    "\u{2193}",
                    telemetry::format_rate(sample.rx_bps, unit),
                    telemetry::format_rate(stats.peak_rx_bps, unit),
                    telemetry::format_rate(stats.avg_rx_bps, unit),
                    &rx_series,
                    theme::ACCENT_EMERALD,
                    narrow,
                ),
                speed_hero_card(
                    "Upload Throughput",
                    "\u{2191}",
                    telemetry::format_rate(sample.tx_bps, unit),
                    telemetry::format_rate(stats.peak_tx_bps, unit),
                    telemetry::format_rate(stats.avg_tx_bps, unit),
                    &tx_series,
                    theme::ACCENT_AMBER,
                    narrow,
                ),
            ));

        if budget_gb > 0 {
            let budget_bytes = (budget_gb as u64) * 1024 * 1024 * 1024;
            let pct = ((today_total as f64 / budget_bytes.max(1) as f64) * 100.0) as f32;
            col = col.child(panel_card(
                "Daily Data Budget",
                None,
                div()
                    .text_size(px(theme::TEXT_SECONDARY_PX))
                    .text_color(theme::color(theme::TEXT_SECONDARY))
                    .child(format!(
                        "{} / {} GB ({:.1}%)",
                        telemetry::format_bytes(today_total),
                        budget_gb,
                        pct
                    ))
                    .into_any_element(),
                div()
                    .flex()
                    .flex_col()
                    .gap(px(theme::SPACE_2))
                    .child(charts::usage_bar(
                        pct,
                        theme::ACCENT_CYAN,
                        theme::ACCENT_EMERALD,
                        8.0,
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .text_size(px(theme::TEXT_CAPTION))
                            .text_color(theme::color(theme::TEXT_MUTED))
                            .child(format!(
                                "Today \u{2191} {}  \u{2022}  \u{2193} {}",
                                telemetry::format_bytes(self.live.today_tx_bytes),
                                telemetry::format_bytes(self.live.today_rx_bytes),
                            ))
                            .child(format!(
                                "Remaining {}",
                                telemetry::format_bytes(budget_bytes.saturating_sub(today_total))
                            )),
                    ),
            ));
        }

        col = col
            .child(panel_card(
                "Live Bandwidth",
                None,
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(theme::SPACE_4))
                    .child(legend_dot(
                        theme::ACCENT_EMERALD,
                        format!("Download {}", telemetry::format_rate(sample.rx_bps, unit)),
                    ))
                    .child(legend_dot(
                        theme::ACCENT_AMBER,
                        format!("Upload {}", telemetry::format_rate(sample.tx_bps, unit)),
                    ))
                    .into_any_element(),
                charts::dual_bandwidth_chart(&rx_series, &tx_series, unit, 192.0),
            ))
            .child(responsive_two_col(
                narrow,
                responsive_card(
                    narrow,
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(theme::SPACE_4))
                        .child(charts::radial_gauge(
                            sample.cpu_pct,
                            "CPU",
                            theme::ACCENT_CYAN,
                            theme::ACCENT_INDIGO,
                            104.0,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(theme::SPACE_2))
                                .child(
                                    div()
                                        .text_size(px(theme::TEXT_CARD_TITLE))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::color(theme::TEXT_PRIMARY))
                                        .child("Processor Load"),
                                )
                                .child(metric_kv("Current", format!("{:.1}%", sample.cpu_pct)))
                                .child(metric_kv(
                                    "Session Peak",
                                    format!("{:.1}%", stats.peak_cpu_pct),
                                ))
                                .child(charts::usage_bar(
                                    sample.cpu_pct,
                                    theme::ACCENT_CYAN,
                                    theme::ACCENT_INDIGO,
                                    5.0,
                                )),
                        ),
                ),
                responsive_card(
                    narrow,
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(theme::SPACE_4))
                        .child(charts::radial_gauge(
                            sample.mem_pct,
                            "RAM",
                            theme::ACCENT_VIOLET,
                            theme::ACCENT_PINK,
                            104.0,
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(theme::SPACE_2))
                                .child(
                                    div()
                                        .text_size(px(theme::TEXT_CARD_TITLE))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::color(theme::TEXT_PRIMARY))
                                        .child("Physical Memory"),
                                )
                                .child(metric_kv(
                                    "Used / Total",
                                    format!(
                                        "{} / {}",
                                        telemetry::format_bytes(sample.mem_used_bytes),
                                        telemetry::format_bytes(sample.mem_total_bytes)
                                    ),
                                ))
                                .child(metric_kv(
                                    "Available",
                                    telemetry::format_bytes(available_mem),
                                ))
                                .child(metric_kv(
                                    "Session Peak",
                                    format!("{:.1}%", stats.peak_mem_pct),
                                )),
                        ),
                ),
            ))
            .child(panel_card(
                "Live Network Applications",
                show_estimate_chip.then_some("Estimate"),
                div()
                    .text_size(px(theme::TEXT_CAPTION))
                    .text_color(theme::color(theme::TEXT_MUTED))
                    .child(app_mode_label)
                    .into_any_element(),
                if !self.config.track_app_usage {
                    empty_table_state("Per-app network tracking is disabled in Settings.")
                        .into_any_element()
                } else if live_app_rows.is_empty() {
                    empty_table_state("No app traffic yet").into_any_element()
                } else {
                    app_table_container(true, compact, live_app_rows).into_any_element()
                },
            ))
            .child(panel_card(
                "Active Network Adapters",
                None,
                div()
                    .text_size(px(theme::TEXT_CAPTION))
                    .text_color(theme::color(theme::TEXT_MUTED))
                    .child(format!("{active_adapter_count} up / {} detected", adapters.len()))
                    .into_any_element(),
                if adapter_rows.is_empty() {
                    empty_table_state("No active network adapters detected yet.").into_any_element()
                } else {
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .children(adapter_rows)
                        .into_any_element()
                },
            ));

        scroll_page("overview-scroll", compact, None, col)
    }

    pub(super) fn render_history(
        &mut self,
        viewport_w: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let compact = viewport_w > 0.0 && viewport_w < 1040.0;
        let narrow = viewport_w > 0.0 && viewport_w < 860.0;

        let range = self.history_range;
        let unit = self.config.rate_unit;
        let payload = self.history.as_ref();

        let total_rx = payload.map(|h| h.total_rx_bytes).unwrap_or(0);
        let total_tx = payload.map(|h| h.total_tx_bytes).unwrap_or(0);
        let combined = total_rx.saturating_add(total_tx);
        let peak_rx = payload.map(|h| h.peak_rx_bps).unwrap_or(0);
        let peak_tx = payload.map(|h| h.peak_tx_bps).unwrap_or(0);

        let buckets = payload.map(|h| h.buckets.as_slice()).unwrap_or(&[]);
        let cpu_trend: Vec<f32> = payload
            .map(|h| h.session_samples.iter().map(|s| s.cpu_pct).collect())
            .unwrap_or_default();
        let mem_trend: Vec<f32> = payload
            .map(|h| h.session_samples.iter().map(|s| s.mem_pct).collect())
            .unwrap_or_default();

        let app_usage = payload.map(|h| h.app_usage.as_slice()).unwrap_or(&[]);
        let max_app_total = app_usage
            .iter()
            .map(|a| a.total_rx_bytes.saturating_add(a.total_tx_bytes))
            .max()
            .unwrap_or(0)
            .max(1);
        let mut history_app_rows: Vec<AnyElement> = Vec::with_capacity(app_usage.len().min(64));
        for (idx, app) in app_usage.iter().take(64).enumerate() {
            let icon = self.icon_cache.get(app.exe_path.as_deref());
            history_app_rows.push(app_usage_row(
                idx,
                app,
                max_app_total,
                unit,
                false,
                compact,
                icon,
            ));
        }

        let range_title = match range {
            HistoryRange::LastHour => "Last Hour Throughput (1s Ring)",
            HistoryRange::TodayHourly => "Today Hourly Data Transfer",
            HistoryRange::Last7Days => "Last 7 Days Data Transfer",
            HistoryRange::Last30Days => "Last 30 Days Data Transfer",
        };

        let controls_bar = if narrow {
            div()
                .w_full()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .items_start()
                .gap(px(theme::SPACE_3))
        } else {
            div()
                .w_full()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(theme::SPACE_3))
        }
        .child(
            div()
                .p_1()
                .rounded(px(theme::RADIUS_CONTROL))
                .bg(theme::color(theme::BG_SURFACE))
                .border_1()
                .border_color(theme::hairline_border())
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(range_pill(
                    "range-hour",
                    "Last Hour",
                    range == HistoryRange::LastHour,
                    cx,
                    |this, cx| this.set_history_range(HistoryRange::LastHour, cx),
                ))
                .child(range_pill(
                    "range-today",
                    "Today (Hourly)",
                    range == HistoryRange::TodayHourly,
                    cx,
                    |this, cx| this.set_history_range(HistoryRange::TodayHourly, cx),
                ))
                .child(range_pill(
                    "range-7d",
                    "7 Days",
                    range == HistoryRange::Last7Days,
                    cx,
                    |this, cx| this.set_history_range(HistoryRange::Last7Days, cx),
                ))
                .child(range_pill(
                    "range-30d",
                    "30 Days",
                    range == HistoryRange::Last30Days,
                    cx,
                    |this, cx| this.set_history_range(HistoryRange::Last30Days, cx),
                )),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(theme::SPACE_2))
                .child(
                    div()
                        .px_2p5()
                        .py_1()
                        .rounded(px(theme::RADIUS_CONTROL))
                        .bg(theme::color(theme::BG_SURFACE))
                        .text_size(px(theme::TEXT_CAPTION))
                        .text_color(theme::color(theme::TEXT_SECONDARY))
                        .child(format!("{} buckets", buckets.len())),
                )
                .child(
                    div()
                        .id("export-csv-btn")
                        .px_3()
                        .py_1p5()
                        .rounded(px(theme::RADIUS_CONTROL))
                        .bg(theme::color(theme::BG_PANEL))
                        .border_1()
                        .border_color(theme::hairline_border())
                        .text_size(px(theme::TEXT_SECONDARY_PX))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT_PRIMARY))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::color(theme::BG_HOVER)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.export_history_csv(cx);
                        }))
                        .child("Export CSV"),
                ),
        );

        let stats_row = if narrow {
            div()
                .w_full()
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(theme::SPACE_3))
        } else {
            div()
                .w_full()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .gap(px(theme::SPACE_4))
        }
        .child(summary_stat_card(
            "Downloaded",
            telemetry::format_bytes(total_rx),
            format!("Peak {}", telemetry::format_rate(peak_rx, unit)),
            theme::ACCENT_EMERALD,
            narrow,
        ))
        .child(summary_stat_card(
            "Uploaded",
            telemetry::format_bytes(total_tx),
            format!("Peak {}", telemetry::format_rate(peak_tx, unit)),
            theme::ACCENT_AMBER,
            narrow,
        ))
        .child(summary_stat_card(
            "Combined Volume",
            telemetry::format_bytes(combined),
            "RX + TX Total".to_string(),
            theme::ACCENT_CYAN,
            narrow,
        ));

        let hovered_bucket = self
            .hovered_history_bar
            .and_then(|idx| buckets.get(idx))
            .map(|b| {
                div()
                    .px_2p5()
                    .py_0p5()
                    .rounded(px(theme::RADIUS_CONTROL))
                    .bg(theme::color(theme::BG_ELEVATED))
                    .text_size(px(theme::TEXT_CAPTION))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::color(theme::TEXT_PRIMARY))
                    .child(format!(
                        "{}  \u{2193} {}  \u{2191} {}",
                        b.label,
                        telemetry::format_bytes(b.rx_bytes),
                        telemetry::format_bytes(b.tx_bytes)
                    ))
            });

        let bar_hit_count = buckets.len().min(160);
        let mut bar_hits: Vec<AnyElement> = Vec::with_capacity(bar_hit_count);
        for idx in 0..bar_hit_count {
            bar_hits.push(
                div()
                    .id(("hist-bar-hit", idx))
                    .flex_1()
                    .h_full()
                    .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                        if *hovered {
                            if this.hovered_history_bar != Some(idx) {
                                this.hovered_history_bar = Some(idx);
                                cx.notify();
                            }
                        } else if this.hovered_history_bar == Some(idx) {
                            this.hovered_history_bar = None;
                            cx.notify();
                        }
                    }))
                    .into_any_element(),
            );
        }

        let x_labels = charts::sample_axis_labels(buckets, 8);
        let mut x_label_els: Vec<AnyElement> = Vec::with_capacity(x_labels.len());
        for lbl in x_labels {
            x_label_els.push(
                div()
                    .text_size(px(theme::TEXT_CAPTION))
                    .text_color(theme::color(theme::TEXT_MUTED))
                    .child(lbl)
                    .into_any_element(),
            );
        }

        let show_estimate_chip = self.config.track_app_usage
            && self.live.app_tracking_mode != AppTrackingMode::ExactActive;

        let col = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(if compact { theme::SPACE_4 } else { 20.0 }))
            .child(controls_bar)
            .child(stats_row)
            .child(panel_card(
                range_title,
                None,
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(theme::SPACE_4))
                    .children(hovered_bucket)
                    .child(legend_dot(theme::ACCENT_EMERALD, "Download".to_string()))
                    .child(legend_dot(theme::ACCENT_AMBER, "Upload".to_string()))
                    .into_any_element(),
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(theme::SPACE_2))
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .child(charts::transfer_bar_chart_plot(
                                buckets,
                                self.hovered_history_bar,
                                200.0,
                            ))
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .pl(px(64.0))
                                    .flex()
                                    .flex_row()
                                    .items_start()
                                    .children(bar_hits),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .pl(px(64.0))
                            .pr_1()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .children(x_label_els),
                    ),
            ))
            .child(panel_card(
                "Application Data Usage History",
                show_estimate_chip.then_some("Estimate"),
                div()
                    .text_size(px(theme::TEXT_CAPTION))
                    .text_color(theme::color(theme::TEXT_MUTED))
                    .child(if !self.config.track_app_usage {
                        "Tracking Disabled".to_string()
                    } else {
                        format!("Top {} apps", history_app_rows.len())
                    })
                    .into_any_element(),
                if !self.config.track_app_usage {
                    empty_table_state(
                        "Enable \"Track Per-App Network Usage\" in Settings to record application totals.",
                    )
                    .into_any_element()
                } else if history_app_rows.is_empty() {
                    empty_table_state("No app traffic yet").into_any_element()
                } else {
                    app_table_container(false, compact, history_app_rows).into_any_element()
                },
            ))
            .child(panel_card(
                "Session CPU & Memory Load Trend",
                None,
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(theme::SPACE_4))
                    .child(legend_dot(
                        theme::ACCENT_CYAN,
                        format!("CPU {:.1}%", self.live.sample.cpu_pct),
                    ))
                    .child(legend_dot(
                        theme::ACCENT_VIOLET,
                        format!("RAM {:.1}%", self.live.sample.mem_pct),
                    ))
                    .into_any_element(),
                charts::dual_percent_chart(&cpu_trend, &mem_trend, 172.0),
            ));

        scroll_page("history-scroll", compact, None, col)
    }

    pub(super) fn render_settings(
        &self,
        viewport_w: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let compact = viewport_w > 0.0 && viewport_w < 1040.0;
        let show_index = viewport_w >= 1180.0;
        let effective_w = viewport_w
            - (if compact { 64.0 } else { 228.0 })
            - (if show_index { 160.0 } else { 0.0 });
        let stack_rows = compact || (viewport_w > 0.0 && effective_w < 780.0);
        let cfg = &self.config;

        // 1. Appearance group (dashboard theme with swatches + taskbar & hover summary theme)
        let appearance_group = settings_group_card(
            "Appearance",
            "Dashboard color palette and taskbar pill theme",
            vec![
                grouped_row(
                    stack_rows,
                    false,
                    "NetFlash App UI Theme",
                    "Choose dark, OLED black, or light surfaces",
                    {
                        let box_col = div().flex().flex_col().gap(px(theme::SPACE_2));
                        let box_col = if stack_rows {
                            box_col.items_start()
                        } else {
                            box_col.items_end()
                        };
                        box_col
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(theme::SPACE_1))
                                    .child(theme_swatch_option(
                                        "dash-theme-obsidian",
                                        DashboardTheme::ObsidianDark,
                                        cfg.dashboard_theme == DashboardTheme::ObsidianDark,
                                        cx,
                                    ))
                                    .child(theme_swatch_option(
                                        "dash-theme-oled",
                                        DashboardTheme::OledBlack,
                                        cfg.dashboard_theme == DashboardTheme::OledBlack,
                                        cx,
                                    ))
                                    .child(theme_swatch_option(
                                        "dash-theme-midnight",
                                        DashboardTheme::MidnightSlate,
                                        cfg.dashboard_theme == DashboardTheme::MidnightSlate,
                                        cx,
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(theme::SPACE_1))
                                    .child(theme_swatch_option(
                                        "dash-theme-daylight",
                                        DashboardTheme::DaylightLight,
                                        cfg.dashboard_theme == DashboardTheme::DaylightLight,
                                        cx,
                                    ))
                                    .child(theme_swatch_option(
                                        "dash-theme-paper",
                                        DashboardTheme::PaperWarm,
                                        cfg.dashboard_theme == DashboardTheme::PaperWarm,
                                        cx,
                                    )),
                            )
                    },
                )
                .into_any_element(),
                grouped_row(
                    stack_rows,
                    true,
                    "Taskbar & Hover Summary Theme",
                    "Color palette for the taskbar speed pill and hover flyout",
                    {
                        let box_col = div().flex().flex_col().gap(px(theme::SPACE_1));
                        let box_col = if stack_rows {
                            box_col.items_start()
                        } else {
                            box_col.items_end()
                        };
                        box_col
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(theme::SPACE_1))
                                    .child(widget_style_btn(
                                        "style-mono",
                                        WidgetColorStyle::CleanMonochrome,
                                        cfg.color_style,
                                        cx,
                                    ))
                                    .child(widget_style_btn(
                                        "style-accent",
                                        WidgetColorStyle::SubtleAccent,
                                        cfg.color_style,
                                        cx,
                                    ))
                                    .child(widget_style_btn(
                                        "style-oled",
                                        WidgetColorStyle::OledBlack,
                                        cfg.color_style,
                                        cx,
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(theme::SPACE_1))
                                    .child(widget_style_btn(
                                        "style-ocean",
                                        WidgetColorStyle::OceanBreeze,
                                        cfg.color_style,
                                        cx,
                                    ))
                                    .child(widget_style_btn(
                                        "style-frosted",
                                        WidgetColorStyle::FrostedLight,
                                        cfg.color_style,
                                        cx,
                                    )),
                            )
                    },
                )
                .into_any_element(),
            ],
        );

        // 2. Taskbar widget group
        let taskbar_group = settings_group_card(
            "Taskbar widget",
            "Live-synced native Win32 pill next to the system tray",
            vec![
                div()
                    .w_full()
                    .pb(px(theme::SPACE_3))
                    .child(render_taskbar_pill_preview(cfg, &self.live.sample))
                    .into_any_element(),
                grouped_toggle_row(
                    "set-show-widget",
                    true,
                    "Show Taskbar Speed Widget",
                    "Display the overlay pill on the Windows taskbar",
                    cfg.show_taskbar_widget,
                    cx,
                    |this, cx| {
                        let mut next = this.config.clone();
                        next.show_taskbar_widget = !next.show_taskbar_widget;
                        this.apply_config_change(next, cx);
                    },
                )
                .into_any_element(),
                grouped_toggle_row(
                    "set-show-net",
                    true,
                    "Show Network Speed",
                    "Include live upload and download rates in the pill",
                    cfg.show_network,
                    cx,
                    |this, cx| {
                        let mut next = this.config.clone();
                        next.show_network = !next.show_network;
                        this.apply_config_change(next, cx);
                    },
                )
                .into_any_element(),
                grouped_toggle_row(
                    "set-show-cpu",
                    true,
                    "Show CPU % in Taskbar",
                    "Append processor utilization beside network speed",
                    cfg.show_cpu,
                    cx,
                    |this, cx| {
                        let mut next = this.config.clone();
                        next.show_cpu = !next.show_cpu;
                        this.apply_config_change(next, cx);
                    },
                )
                .into_any_element(),
                grouped_toggle_row(
                    "set-show-ram",
                    true,
                    "Show RAM % in Taskbar",
                    "Append memory utilization beside network speed",
                    cfg.show_ram,
                    cx,
                    |this, cx| {
                        let mut next = this.config.clone();
                        next.show_ram = !next.show_ram;
                        this.apply_config_change(next, cx);
                    },
                )
                .into_any_element(),
                grouped_toggle_row(
                    "set-show-gpu",
                    true,
                    "Show GPU % in Taskbar",
                    "Append graphics utilization beside network speed",
                    cfg.show_gpu,
                    cx,
                    |this, cx| {
                        let mut next = this.config.clone();
                        next.show_gpu = !next.show_gpu;
                        this.apply_config_change(next, cx);
                    },
                )
                .into_any_element(),
                grouped_toggle_row(
                    "set-hover-flyout",
                    true,
                    "Show Taskbar Hover Flyout",
                    "Show today totals and top apps on mouse hover",
                    cfg.show_hover_flyout,
                    cx,
                    |this, cx| {
                        let mut next = this.config.clone();
                        next.show_hover_flyout = !next.show_hover_flyout;
                        this.apply_config_change(next, cx);
                    },
                )
                .into_any_element(),
                grouped_toggle_row(
                    "set-autohide",
                    true,
                    "Auto-Hide in Fullscreen Apps",
                    "Hide the taskbar pill during fullscreen games or video",
                    cfg.auto_hide_fullscreen,
                    cx,
                    |this, cx| {
                        let mut next = this.config.clone();
                        next.auto_hide_fullscreen = !next.auto_hide_fullscreen;
                        this.apply_config_change(next, cx);
                    },
                )
                .into_any_element(),
                grouped_row(
                    stack_rows,
                    true,
                    "Speed Row Order",
                    "Choose whether upload or download appears first",
                    segmented_group(vec![
                        segmented_option(
                            "order-up-top",
                            "\u{2191} Upload",
                            cfg.speed_order == SpeedRowOrder::UploadTop,
                            cx,
                            |this, cx| {
                                let mut next = this.config.clone();
                                next.speed_order = SpeedRowOrder::UploadTop;
                                this.apply_config_change(next, cx);
                            },
                        )
                        .into_any_element(),
                        segmented_option(
                            "order-down-top",
                            "\u{2193} Download",
                            cfg.speed_order == SpeedRowOrder::DownloadTop,
                            cx,
                            |this, cx| {
                                let mut next = this.config.clone();
                                next.speed_order = SpeedRowOrder::DownloadTop;
                                this.apply_config_change(next, cx);
                            },
                        )
                        .into_any_element(),
                    ]),
                )
                .into_any_element(),
                grouped_row(
                    stack_rows,
                    true,
                    "Layout Mode",
                    "Arrange metrics on one line or two compact rows",
                    segmented_group(vec![
                        segmented_option(
                            "layout-two",
                            "Two-Line",
                            cfg.layout == WidgetLayout::CompactTwoLine,
                            cx,
                            |this, cx| {
                                let mut next = this.config.clone();
                                next.layout = WidgetLayout::CompactTwoLine;
                                this.apply_config_change(next, cx);
                            },
                        )
                        .into_any_element(),
                        segmented_option(
                            "layout-one",
                            "Single-Line",
                            cfg.layout == WidgetLayout::SingleLine,
                            cx,
                            |this, cx| {
                                let mut next = this.config.clone();
                                next.layout = WidgetLayout::SingleLine;
                                this.apply_config_change(next, cx);
                            },
                        )
                        .into_any_element(),
                    ]),
                )
                .into_any_element(),
                grouped_row(
                    stack_rows,
                    true,
                    "Font Family",
                    "Select Windows UI sans-serif or monospace digits",
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(theme::SPACE_1))
                        .child(font_family_btn("ff-segoe", TaskbarFont::SegoeUi, cfg.font_family, cx))
                        .child(font_family_btn(
                            "ff-bahn",
                            TaskbarFont::Bahnschrift,
                            cfg.font_family,
                            cx,
                        ))
                        .child(font_family_btn(
                            "ff-consolas",
                            TaskbarFont::Consolas,
                            cfg.font_family,
                            cx,
                        ))
                        .child(font_family_btn(
                            "ff-cascadia",
                            TaskbarFont::CascadiaMono,
                            cfg.font_family,
                            cx,
                        )),
                )
                .into_any_element(),
                grouped_row(
                    stack_rows,
                    true,
                    "Font Weight",
                    "Stroke weight used in the taskbar pill",
                    segmented_group(vec![
                        font_weight_btn("fw-light", TaskbarFontWeight::Light, cfg.font_weight, cx)
                            .into_any_element(),
                        font_weight_btn(
                            "fw-regular",
                            TaskbarFontWeight::Regular,
                            cfg.font_weight,
                            cx,
                        )
                        .into_any_element(),
                        font_weight_btn("fw-medium", TaskbarFontWeight::Medium, cfg.font_weight, cx)
                            .into_any_element(),
                        font_weight_btn(
                            "fw-semi",
                            TaskbarFontWeight::Semibold,
                            cfg.font_weight,
                            cx,
                        )
                        .into_any_element(),
                        font_weight_btn("fw-bold", TaskbarFontWeight::Bold, cfg.font_weight, cx)
                            .into_any_element(),
                    ]),
                )
                .into_any_element(),
                grouped_row(
                    stack_rows,
                    true,
                    "Font Size",
                    "Base text height scaled by monitor DPI",
                    segmented_group(vec![
                        font_size_btn("fs-10", 10, cfg.font_size_px, cx).into_any_element(),
                        font_size_btn("fs-11", 11, cfg.font_size_px, cx).into_any_element(),
                        font_size_btn("fs-12", 12, cfg.font_size_px, cx).into_any_element(),
                        font_size_btn("fs-13", 13, cfg.font_size_px, cx).into_any_element(),
                        font_size_btn("fs-14", 14, cfg.font_size_px, cx).into_any_element(),
                    ]),
                )
                .into_any_element(),
                grouped_row(
                    stack_rows,
                    true,
                    "Speed Unit",
                    "Display throughput in bytes/s or bits/s",
                    segmented_group(vec![
                        segmented_option(
                            "unit-bytes",
                            "B/s",
                            cfg.rate_unit == RateUnit::BytesPerSec,
                            cx,
                            |this, cx| {
                                let mut next = this.config.clone();
                                next.rate_unit = RateUnit::BytesPerSec;
                                this.apply_config_change(next, cx);
                            },
                        )
                        .into_any_element(),
                        segmented_option(
                            "unit-bits",
                            "bps",
                            cfg.rate_unit == RateUnit::BitsPerSec,
                            cx,
                            |this, cx| {
                                let mut next = this.config.clone();
                                next.rate_unit = RateUnit::BitsPerSec;
                                this.apply_config_change(next, cx);
                            },
                        )
                        .into_any_element(),
                    ]),
                )
                .into_any_element(),
                grouped_row(
                    stack_rows,
                    true,
                    "Background Opacity",
                    "Frosted pill translucency on the Windows taskbar",
                    segmented_group(vec![
                        opacity_btn("op-0", 0, cfg.background_opacity, cx).into_any_element(),
                        opacity_btn("op-35", 35, cfg.background_opacity, cx).into_any_element(),
                        opacity_btn("op-65", 65, cfg.background_opacity, cx).into_any_element(),
                        opacity_btn("op-82", 82, cfg.background_opacity, cx).into_any_element(),
                        opacity_btn("op-100", 100, cfg.background_opacity, cx).into_any_element(),
                    ]),
                )
                .into_any_element(),
            ],
        );

        // 3. Telemetry group (per-app tracking + adapter + cadence)
        let adapters = &self.live.adapters;
        let mut all_nic_chips: Vec<AnyElement> = Vec::with_capacity(adapters.len() + 1);
        all_nic_chips.push(
            segmented_option(
                "nic-auto",
                "Auto Physical",
                cfg.selected_adapter.is_none(),
                cx,
                |this, cx| {
                    let mut next = this.config.clone();
                    next.selected_adapter = None;
                    this.apply_config_change(next, cx);
                },
            )
            .into_any_element(),
        );
        for (idx, nic) in adapters.iter().enumerate() {
            let nic_name = nic.name.clone();
            let is_selected = cfg
                .selected_adapter
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case(&nic_name));
            all_nic_chips.push(adapter_select_chip(idx, nic_name, is_selected, cx));
        }
        let per_row = if stack_rows { 2 } else { 4 };
        let mut nic_rows: Vec<AnyElement> = Vec::new();
        let mut current_row: Vec<AnyElement> = Vec::with_capacity(per_row);
        for chip in all_nic_chips {
            current_row.push(chip);
            if current_row.len() >= per_row {
                nic_rows.push(
                    div()
                        .w_full()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(theme::SPACE_2))
                        .children(current_row)
                        .into_any_element(),
                );
                current_row = Vec::with_capacity(per_row);
            }
        }
        if !current_row.is_empty() {
            nic_rows.push(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(theme::SPACE_2))
                    .children(current_row)
                    .into_any_element(),
            );
        }

        let telemetry_group = settings_group_card(
            "Telemetry",
            "Adapter selection, polling cadence, and app attribution",
            vec![
                grouped_row(
                    stack_rows,
                    false,
                    "Polling Interval",
                    "Controls taskbar updates and 1-hour ring resolution",
                    segmented_group(vec![
                        segmented_option(
                            "poll-500",
                            "500ms",
                            cfg.poll_interval_ms == 500,
                            cx,
                            |this, cx| {
                                let mut next = this.config.clone();
                                next.poll_interval_ms = 500;
                                this.apply_config_change(next, cx);
                            },
                        )
                        .into_any_element(),
                        segmented_option(
                            "poll-1000",
                            "1s",
                            cfg.poll_interval_ms == 1000,
                            cx,
                            |this, cx| {
                                let mut next = this.config.clone();
                                next.poll_interval_ms = 1000;
                                this.apply_config_change(next, cx);
                            },
                        )
                        .into_any_element(),
                        segmented_option(
                            "poll-2000",
                            "2s",
                            cfg.poll_interval_ms == 2000,
                            cx,
                            |this, cx| {
                                let mut next = this.config.clone();
                                next.poll_interval_ms = 2000;
                                this.apply_config_change(next, cx);
                            },
                        )
                        .into_any_element(),
                    ]),
                )
                .into_any_element(),
                div()
                    .w_full()
                    .py(px(theme::SPACE_3))
                    .border_t_1()
                    .border_color(theme::hairline_border())
                    .flex()
                    .flex_col()
                    .gap(px(theme::SPACE_2))
                    .child(
                        div()
                            .text_size(px(theme::TEXT_BODY))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::color(theme::TEXT_PRIMARY))
                            .child("Monitored Network Interface"),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(theme::SPACE_2))
                            .children(nic_rows),
                    )
                    .into_any_element(),
                grouped_toggle_row(
                    "set-track-apps",
                    true,
                    "Track Per-App Network Usage",
                    "Attribute traffic by app for History and Hover Flyout",
                    cfg.track_app_usage,
                    cx,
                    |this, cx| {
                        let mut next = this.config.clone();
                        next.track_app_usage = !next.track_app_usage;
                        this.apply_config_change(next, cx);
                    },
                )
                .into_any_element(),
                exact_tracking_setting_row(
                    cfg.exact_app_tracking,
                    self.live.app_tracking_mode,
                    cx,
                )
                .into_any_element(),
                grouped_row(
                    stack_rows,
                    true,
                    "Daily Data Usage Budget",
                    "Show a daily threshold bar on Overview and the flyout",
                    segmented_group(vec![
                        budget_btn("bud-0", 0, cfg.daily_budget_gb, cx).into_any_element(),
                        budget_btn("bud-5", 5, cfg.daily_budget_gb, cx).into_any_element(),
                        budget_btn("bud-10", 10, cfg.daily_budget_gb, cx).into_any_element(),
                        budget_btn("bud-25", 25, cfg.daily_budget_gb, cx).into_any_element(),
                        budget_btn("bud-50", 50, cfg.daily_budget_gb, cx).into_any_element(),
                    ]),
                )
                .into_any_element(),
                grouped_row(
                    stack_rows,
                    true,
                    "Reset Application History",
                    "Clear saved per-app byte totals from app_history.jsonl",
                    div()
                        .id("reset-app-history-btn")
                        .px_3()
                        .py_1p5()
                        .rounded(px(theme::RADIUS_CONTROL))
                        .bg(theme::color_alpha(theme::STATUS_CRIT, 24))
                        .border_1()
                        .border_color(theme::color_alpha(theme::STATUS_CRIT, 95))
                        .text_size(px(theme::TEXT_SECONDARY_PX))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT_PRIMARY))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::color_alpha(theme::STATUS_CRIT, 42)))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.reset_app_history(cx);
                        }))
                        .child("Clear App History"),
                )
                .into_any_element(),
            ],
        );

        // 4. Startup group (+ one-time Part 8 legacy AppData notice if applicable)
        let mut startup_rows: Vec<AnyElement> = Vec::with_capacity(2);
        if self.running_from_legacy_appdata && !self.legacy_appdata_note_dismissed {
            startup_rows.push(
                div()
                    .w_full()
                    .mb(px(theme::SPACE_2))
                    .p(px(theme::SPACE_3))
                    .rounded(px(theme::RADIUS_CONTROL))
                    .bg(theme::color_alpha(theme::ACCENT_AMBER, 20))
                    .border_1()
                    .border_color(theme::color_alpha(theme::ACCENT_AMBER, 90))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(theme::SPACE_3))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(theme::TEXT_SECONDARY_PX))
                            .text_color(theme::color(theme::TEXT_PRIMARY))
                            .child("NetFlash now runs from the folder you put it in. Run the exe from where you want to keep it and the old copy will be cleaned up."),
                    )
                    .child(
                        div()
                            .id("dismiss-legacy-note")
                            .flex_shrink_0()
                            .px_2p5()
                            .py_1()
                            .rounded(px(theme::RADIUS_CONTROL))
                            .text_size(px(theme::TEXT_CAPTION))
                            .text_color(theme::color(theme::TEXT_SECONDARY))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::color(theme::BG_HOVER)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.legacy_appdata_note_dismissed = true;
                                cx.notify();
                            }))
                            .child("Dismiss"),
                    )
                    .into_any_element(),
            );
        }
        startup_rows.push(
            grouped_toggle_row(
                "set-startup",
                false,
                "Launch Automatically at Windows Sign-In",
                "Run the background daemon using this executable's path",
                cfg.launch_at_startup,
                cx,
                |this, cx| {
                    let mut next = this.config.clone();
                    next.launch_at_startup = !next.launch_at_startup;
                    this.apply_config_change(next, cx);
                },
            )
            .into_any_element(),
        );
        let startup_group = settings_group_card(
            "Startup",
            "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
            startup_rows,
        );

        let col = div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(if compact { theme::SPACE_4 } else { 20.0 }))
            .child(appearance_group)
            .child(taskbar_group)
            .child(telemetry_group)
            .child(startup_group)
            .child(self.render_updates_section(stack_rows, cx))
            .child(self.render_remove_section(stack_rows, cx));

        let main_scroll = scroll_page(
            "settings-scroll",
            compact,
            Some(&self.settings_scroll),
            col,
        );

        if !show_index {
            return main_scroll.into_any_element();
        }

        let section_links: [(&'static str, &'static str, f32); 6] = [
            ("idx-appearance", "Appearance", 0.0),
            ("idx-taskbar", "Taskbar widget", 260.0),
            ("idx-telemetry", "Telemetry", 1180.0),
            ("idx-startup", "Startup", 1620.0),
            ("idx-updates", "Updates & Versions", 1780.0),
            ("idx-remove", "Remove NetFlash", f32::MAX),
        ];

        let mut index_items: Vec<AnyElement> = Vec::with_capacity(section_links.len());
        for (id, label, offset_y) in section_links {
            index_items.push(
                div()
                    .id(id)
                    .w_full()
                    .px_3()
                    .py_1p5()
                    .rounded(px(theme::RADIUS_CONTROL))
                    .text_size(px(theme::TEXT_SECONDARY_PX))
                    .text_color(theme::color(theme::TEXT_SECONDARY))
                    .cursor_pointer()
                    .hover(|s| {
                        s.bg(theme::color(theme::BG_SURFACE))
                            .text_color(theme::color(theme::TEXT_PRIMARY))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if offset_y == f32::MAX {
                            this.settings_scroll.scroll_to_bottom();
                        } else {
                            this.settings_scroll.set_offset(point(px(0.0), px(-offset_y)));
                        }
                        cx.notify();
                    }))
                    .child(label)
                    .into_any_element(),
            );
        }

        div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .w_full()
            .overflow_hidden()
            .flex()
            .flex_row()
            .child(
                div()
                    .w(px(160.0))
                    .h_full()
                    .flex_shrink_0()
                    .p(px(theme::SPACE_3))
                    .border_r_1()
                    .border_color(theme::hairline_border())
                    .flex()
                    .flex_col()
                    .gap(px(theme::SPACE_1))
                    .child(
                        div()
                            .px_3()
                            .pb(px(theme::SPACE_2))
                            .text_size(px(theme::TEXT_CAPTION))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(theme::TEXT_MUTED))
                            .child("SECTIONS"),
                    )
                    .children(index_items),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .flex()
                    .flex_col()
                    .child(main_scroll),
            )
            .into_any_element()
    }

    fn render_updates_section(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let current_ver = updater::current_semver();
        let busy = matches!(
            self.update_status,
            updater::UpdateStatus::Checking | updater::UpdateStatus::Installing(_)
        ) || self.uninstall_in_progress;

        let (status_label, status_color) = match &self.update_status {
            updater::UpdateStatus::Idle => (
                "Check manually anytime; no automatic nags".to_string(),
                theme::TEXT_MUTED,
            ),
            updater::UpdateStatus::Checking => (
                "Checking GitHub Releases for Asitha998/NetFlash...".to_string(),
                theme::ACCENT_CYAN,
            ),
            updater::UpdateStatus::UpToDate => (
                format!("Up to date on v{}", updater::CURRENT_VERSION),
                theme::ACCENT_EMERALD,
            ),
            updater::UpdateStatus::Available(tag) => {
                (format!("Update available: {tag}"), theme::ACCENT_CYAN)
            }
            updater::UpdateStatus::Installing(tag) => (
                format!("Downloading and verifying {tag}..."),
                theme::ACCENT_AMBER,
            ),
            updater::UpdateStatus::Error(err) => (format!("Update error: {err}"), theme::STATUS_CRIT),
        };

        let mut release_rows: Vec<AnyElement> = Vec::with_capacity(self.releases.len());
        for (idx, rel) in self.releases.iter().enumerate() {
            let is_current = rel.version == current_ver && !rel.prerelease;
            let is_downgrade = rel.version < current_ver;
            let pre_badge = rel.prerelease.then(|| {
                div()
                    .flex_shrink_0()
                    .px_1p5()
                    .py_0p5()
                    .rounded(px(theme::RADIUS_CONTROL))
                    .bg(theme::color_alpha(theme::ACCENT_AMBER, 24))
                    .text_size(px(theme::TEXT_CAPTION))
                    .text_color(theme::color(theme::ACCENT_AMBER))
                    .child("Pre-release")
            });

            let action_el = if !rel.is_installable() {
                div()
                    .flex_shrink_0()
                    .px_2p5()
                    .py_1()
                    .rounded(px(theme::RADIUS_CONTROL))
                    .bg(theme::color(theme::BG_ELEVATED))
                    .text_size(px(theme::TEXT_CAPTION))
                    .text_color(theme::color(theme::TEXT_MUTED))
                    .child("Unavailable")
                    .into_any_element()
            } else if is_current {
                div()
                    .flex_shrink_0()
                    .px_2p5()
                    .py_1()
                    .rounded(px(theme::RADIUS_CONTROL))
                    .bg(theme::color_alpha(theme::ACCENT_EMERALD, 24))
                    .text_size(px(theme::TEXT_CAPTION))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::color(theme::ACCENT_EMERALD))
                    .child("Current")
                    .into_any_element()
            } else {
                let accent = if is_downgrade {
                    theme::ACCENT_AMBER
                } else {
                    theme::ACCENT_CYAN
                };
                let label = if is_downgrade { "Downgrade" } else { "Install" };
                let rel_clone = rel.clone();
                let mut btn = div()
                    .id(("rel-action", idx))
                    .flex_shrink_0()
                    .px_3()
                    .py_1()
                    .rounded(px(theme::RADIUS_CONTROL))
                    .bg(theme::color_alpha(accent, 24))
                    .border_1()
                    .border_color(theme::color_alpha(accent, 95))
                    .text_size(px(theme::TEXT_CAPTION))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::color(theme::TEXT_PRIMARY));
                if !busy {
                    btn = btn
                        .cursor_pointer()
                        .hover(move |s| s.bg(theme::color_alpha(accent, 42)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if is_downgrade {
                                this.pending_downgrade = Some(rel_clone.clone());
                                cx.notify();
                            } else {
                                this.install_release_async(rel_clone.clone(), false, cx);
                            }
                        }));
                }
                btn.child(label).into_any_element()
            };

            release_rows.push(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .px_2()
                    .py_2p5()
                    .border_t_1()
                    .border_color(theme::hairline_border())
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(theme::SPACE_3))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2p5()
                            .child(
                                div()
                                    .text_size(px(theme::TEXT_BODY))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::color(theme::TEXT_PRIMARY))
                                    .child(rel.tag_name.clone()),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::TEXT_CAPTION))
                                    .text_color(theme::color(theme::TEXT_MUTED))
                                    .child(rel.published_date.clone()),
                            )
                            .children(pre_badge),
                    )
                    .child(action_el)
                    .into_any_element(),
            );
        }

        let mut check_btn = div()
            .id("check-updates-btn")
            .px_3()
            .py_1p5()
            .rounded(px(theme::RADIUS_CONTROL))
            .bg(theme::color_alpha(theme::ACCENT_CYAN, 24))
            .border_1()
            .border_color(theme::color_alpha(theme::ACCENT_CYAN, 95))
            .text_size(px(theme::TEXT_SECONDARY_PX))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme::color(theme::TEXT_PRIMARY));
        if !busy {
            check_btn = check_btn
                .cursor_pointer()
                .hover(|s| s.bg(theme::color_alpha(theme::ACCENT_CYAN, 42)))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.check_for_updates_async(true, cx);
                }));
        }
        let check_btn = check_btn.child(if matches!(self.update_status, updater::UpdateStatus::Checking) {
            "Checking..."
        } else {
            "Check for updates"
        });

        let mut rows: Vec<AnyElement> = vec![
            grouped_row(
                compact,
                false,
                "GitHub Releases (Asitha998/NetFlash)",
                status_label,
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(theme::SPACE_2))
                    .child(div().size_2().rounded_full().bg(theme::color(status_color)))
                    .child(check_btn),
            )
            .into_any_element(),
            grouped_toggle_row(
                "set-show-prereleases",
                true,
                "Show test / pre-release versions",
                "Include GitHub pre-releases in the version list",
                self.config.show_prerelease_updates,
                cx,
                |this, cx| {
                    let mut next = this.config.clone();
                    next.show_prerelease_updates = !next.show_prerelease_updates;
                    this.apply_config_change(next, cx);
                    this.check_for_updates_async(false, cx);
                },
            )
            .into_any_element(),
        ];

        if let Some(ref target) = self.pending_downgrade {
            let target_clone = target.clone();
            rows.push(
                div()
                    .w_full()
                    .mt(px(theme::SPACE_2))
                    .p(px(theme::SPACE_3))
                    .rounded(px(theme::RADIUS_CONTROL))
                    .bg(theme::color_alpha(theme::ACCENT_AMBER, 20))
                    .border_1()
                    .border_color(theme::color_alpha(theme::ACCENT_AMBER, 95))
                    .flex()
                    .flex_col()
                    .gap(px(theme::SPACE_2))
                    .child(
                        div()
                            .text_size(px(theme::TEXT_BODY))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(theme::ACCENT_AMBER))
                            .child(format!("Confirm downgrade to {}?", target.tag_name)),
                    )
                    .child(
                        div()
                            .text_size(px(theme::TEXT_SECONDARY_PX))
                            .text_color(theme::color(theme::TEXT_SECONDARY))
                            .child("Backs up config.toml to config.toml.bak before replacing the executable."),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(theme::SPACE_2))
                            .child(
                                div()
                                    .id("confirm-downgrade-btn")
                                    .px_3()
                                    .py_1p5()
                                    .rounded(px(theme::RADIUS_CONTROL))
                                    .bg(theme::color_alpha(theme::ACCENT_AMBER, 38))
                                    .border_1()
                                    .border_color(theme::color_alpha(theme::ACCENT_AMBER, 120))
                                    .text_size(px(theme::TEXT_SECONDARY_PX))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::color(theme::TEXT_PRIMARY))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme::color_alpha(theme::ACCENT_AMBER, 58)))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.install_release_async(target_clone.clone(), true, cx);
                                    }))
                                    .child("Confirm Downgrade"),
                            )
                            .child(
                                div()
                                    .id("cancel-downgrade-btn")
                                    .px_3()
                                    .py_1p5()
                                    .rounded(px(theme::RADIUS_CONTROL))
                                    .bg(theme::color(theme::BG_SURFACE))
                                    .border_1()
                                    .border_color(theme::hairline_border())
                                    .text_size(px(theme::TEXT_SECONDARY_PX))
                                    .text_color(theme::color(theme::TEXT_SECONDARY))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme::color(theme::BG_ELEVATED)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.pending_downgrade = None;
                                        cx.notify();
                                    }))
                                    .child("Cancel"),
                            ),
                    )
                    .into_any_element(),
            );
        }

        if release_rows.is_empty() {
            rows.push(
                div()
                    .w_full()
                    .py(px(theme::SPACE_3))
                    .border_t_1()
                    .border_color(theme::hairline_border())
                    .text_size(px(theme::TEXT_SECONDARY_PX))
                    .text_color(theme::color(theme::TEXT_MUTED))
                    .child("No releases loaded yet. Click \"Check for updates\" to list recent versions.")
                    .into_any_element(),
            );
        } else {
            rows.push(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .children(release_rows)
                    .into_any_element(),
            );
        }

        settings_group_card(
            "Updates & Versions",
            format!("Current: v{} \u{2022} Updates only this executable", updater::CURRENT_VERSION),
            rows,
        )
        .into_any_element()
    }

    fn render_remove_section(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut children: Vec<AnyElement> = vec![
            grouped_row(
                compact,
                false,
                "Remove NetFlash from This PC",
                "Remove startup entry, stop daemon, and delete this executable",
                div()
                    .id("expand-remove-btn")
                    .px_3()
                    .py_1p5()
                    .rounded(px(theme::RADIUS_CONTROL))
                    .bg(theme::color_alpha(theme::STATUS_CRIT, 26))
                    .border_1()
                    .border_color(theme::color_alpha(theme::STATUS_CRIT, 100))
                    .text_size(px(theme::TEXT_SECONDARY_PX))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::color(theme::TEXT_PRIMARY))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::color_alpha(theme::STATUS_CRIT, 45)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_uninstall_confirm = !this.show_uninstall_confirm;
                        cx.notify();
                    }))
                    .child("Remove NetFlash..."),
            )
            .into_any_element(),
        ];

        if self.show_uninstall_confirm {
            let delete_checked = self.uninstall_delete_data;
            let busy = self.uninstall_in_progress
                || matches!(self.update_status, updater::UpdateStatus::Installing(_));

            let exe_display = std::env::current_exe()
                .map(|p| config::strip_verbatim_path(&p))
                .unwrap_or_else(|_| "netflash.exe".to_string());

            let mut confirm_btn = div()
                .id("confirm-remove-btn")
                .px_3()
                .py_1p5()
                .rounded(px(theme::RADIUS_CONTROL))
                .bg(theme::color_alpha(theme::STATUS_CRIT, 42))
                .border_1()
                .border_color(theme::color_alpha(theme::STATUS_CRIT, 130))
                .text_size(px(theme::TEXT_SECONDARY_PX))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(theme::TEXT_PRIMARY));
            if !busy {
                confirm_btn = confirm_btn
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::color_alpha(theme::STATUS_CRIT, 68)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.confirm_uninstall_async(cx);
                    }));
            }
            let confirm_btn = confirm_btn.child(if self.uninstall_in_progress {
                "Removing..."
            } else {
                "Confirm Remove"
            });

            children.push(
                div()
                    .w_full()
                    .pt(px(theme::SPACE_3))
                    .border_t_1()
                    .border_color(theme::color_alpha(theme::STATUS_CRIT, 75))
                    .flex()
                    .flex_col()
                    .gap(px(theme::SPACE_2))
                    .child(
                        div()
                            .text_size(px(theme::TEXT_BODY))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(theme::STATUS_CRIT))
                            .child("Are you sure you want to remove NetFlash?"),
                    )
                    .child(
                        div()
                            .text_size(px(theme::TEXT_SECONDARY_PX))
                            .text_color(theme::color(theme::TEXT_SECONDARY))
                            .child(format!("Deletes: {exe_display}")),
                    )
                    .child(
                        div()
                            .id("uninstall-delete-data-toggle")
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2p5()
                            .py_1()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.uninstall_delete_data = !this.uninstall_delete_data;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .size_4()
                                    .flex_shrink_0()
                                    .rounded(px(4.0))
                                    .bg(if delete_checked {
                                        theme::color(theme::STATUS_CRIT)
                                    } else {
                                        theme::color(theme::BG_SURFACE)
                                    })
                                    .border_1()
                                    .border_color(if delete_checked {
                                        theme::color(theme::STATUS_CRIT)
                                    } else {
                                        theme::hairline_border()
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(theme::TEXT_CAPTION))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::color(theme::TEXT_PRIMARY))
                                    .child(if delete_checked { "\u{2713}" } else { "" }),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::TEXT_SECONDARY_PX))
                                    .text_color(theme::color(theme::TEXT_PRIMARY))
                                    .child("Also delete history and settings (%APPDATA%\\NetFlash\\)"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(theme::SPACE_2))
                            .child(confirm_btn)
                            .child(
                                div()
                                    .id("cancel-remove-btn")
                                    .px_3()
                                    .py_1p5()
                                    .rounded(px(theme::RADIUS_CONTROL))
                                    .bg(theme::color(theme::BG_SURFACE))
                                    .border_1()
                                    .border_color(theme::hairline_border())
                                    .text_size(px(theme::TEXT_SECONDARY_PX))
                                    .text_color(theme::color(theme::TEXT_SECONDARY))
                                    .cursor_pointer()
                                    .hover(|s| s.bg(theme::color(theme::BG_ELEVATED)))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.show_uninstall_confirm = false;
                                        this.uninstall_delete_data = false;
                                        cx.notify();
                                    }))
                                    .child("Cancel"),
                            ),
                    )
                    .into_any_element(),
            );
        }

        div()
            .w_full()
            .flex_shrink_0()
            .overflow_hidden()
            .p(px(theme::SPACE_4))
            .rounded(px(theme::RADIUS_CARD))
            .bg(theme::color_alpha(theme::STATUS_CRIT, 14))
            .border_1()
            .border_color(theme::color_alpha(theme::STATUS_CRIT, 85))
            .flex()
            .flex_col()
            .gap(px(theme::SPACE_2))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .pb(px(theme::SPACE_2))
                    .child(
                        div()
                            .text_size(px(theme::TEXT_CARD_TITLE))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(theme::STATUS_CRIT))
                            .child("Remove NetFlash"),
                    )
                    .child(
                        div()
                            .text_size(px(theme::TEXT_SECONDARY_PX))
                            .text_color(theme::color(theme::TEXT_SECONDARY))
                            .child("Cleanly uninstall this executable and optional user data"),
                    ),
            )
            .children(children)
            .into_any_element()
    }
}

/// Two-layer scroll wrapper so top cards never clip when flex content overflows.
fn scroll_page(
    id: &'static str,
    compact: bool,
    scroll_handle: Option<&ScrollHandle>,
    content: impl IntoElement,
) -> impl IntoElement {
    let mut outer = div()
        .id(id)
        .flex_1()
        .min_h_0()
        .min_w_0()
        .w_full()
        .overflow_y_scroll();
    if let Some(handle) = scroll_handle {
        outer = outer.track_scroll(handle);
    }
    outer.child(
        div()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .p(px(if compact { theme::SPACE_4 } else { theme::SPACE_6 }))
            .child(content),
    )
}

fn responsive_two_col(
    vertical: bool,
    a: impl IntoElement,
    b: impl IntoElement,
) -> impl IntoElement {
    if vertical {
        div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap(px(theme::SPACE_4))
            .child(a)
            .child(b)
    } else {
        div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_row()
            .gap(px(theme::SPACE_4))
            .child(a)
            .child(b)
    }
}

fn render_taskbar_pill_preview(cfg: &AppConfig, sample: &TelemetrySample) -> impl IntoElement {
    let unit = cfg.rate_unit;
    let rx_text = telemetry::format_rate(sample.rx_bps, unit);
    let tx_text = telemetry::format_rate(sample.tx_bps, unit);
    let gpui_weight = match cfg.font_weight {
        TaskbarFontWeight::Light => FontWeight::LIGHT,
        TaskbarFontWeight::Regular => FontWeight::NORMAL,
        TaskbarFontWeight::Medium => FontWeight::MEDIUM,
        TaskbarFontWeight::Semibold => FontWeight::SEMIBOLD,
        TaskbarFontWeight::Bold => FontWeight::BOLD,
    };

    let (bg_hex, border_hex, up_col, down_col, cpu_col, ram_col, gpu_col) = match cfg.color_style {
        WidgetColorStyle::CleanMonochrome => (
            0x16191f,
            0x444c5c,
            0xf1f5f9,
            0xf1f5f9,
            0xf1f5f9,
            0xf1f5f9,
            0xf1f5f9,
        ),
        WidgetColorStyle::SubtleAccent => (
            0x16191f,
            0x444c5c,
            0xfcd34d,
            0x6ee7b7,
            if sample.cpu_pct >= 88.0 {
                0xf87171
            } else {
                0x7dd3fc
            },
            if sample.mem_pct >= 88.0 {
                0xf87171
            } else {
                0xc4b5fd
            },
            if sample.gpu_pct >= 88.0 {
                0xf87171
            } else {
                0xf472b6
            },
        ),
        WidgetColorStyle::OledBlack => (
            0x000000,
            0x2c3444,
            0xfbbf24,
            0x34d399,
            0x38bdf8,
            0xc084fc,
            0xf472b6,
        ),
        WidgetColorStyle::OceanBreeze => (
            0x091b29,
            0x246280,
            0xfde047,
            0x34d399,
            0x67e8f9,
            0xa5f3fc,
            0x5eead4,
        ),
        WidgetColorStyle::FrostedLight => (
            0xf7fafe,
            0xbac6d8,
            0xd97706,
            0x059669,
            0x0284c7,
            0x7c3aed,
            0xdb2777,
        ),
    };

    let bg_alpha = ((cfg.background_opacity as u32 * 235) / 100).clamp(12, 240) as u8;
    let font_px = px(cfg.font_size_px as f32);

    let mut pill = div()
        .px_3()
        .py_1p5()
        .rounded(px(theme::RADIUS_CONTROL))
        .bg(theme::color_alpha(bg_hex, bg_alpha))
        .border_1()
        .border_color(theme::color_alpha(
            border_hex,
            if cfg.background_opacity == 0 { 28 } else { 160 },
        ))
        .font_family(cfg.font_family.face_name())
        .text_size(font_px)
        .font_weight(gpui_weight)
        .flex()
        .flex_row()
        .items_center()
        .gap_2p5();

    let up_el = div()
        .text_color(theme::color(up_col))
        .child(format!("\u{2191} {tx_text}"));
    let down_el = div()
        .text_color(theme::color(down_col))
        .child(format!("\u{2193} {rx_text}"));

    if cfg.show_network {
        let net_seg = match cfg.layout {
            WidgetLayout::CompactTwoLine => match cfg.speed_order {
                SpeedRowOrder::UploadTop => div().flex().flex_col().gap_0p5().child(up_el).child(down_el),
                SpeedRowOrder::DownloadTop => div().flex().flex_col().gap_0p5().child(down_el).child(up_el),
            },
            WidgetLayout::SingleLine => match cfg.speed_order {
                SpeedRowOrder::UploadTop => div().flex().flex_row().gap_2().child(up_el).child(down_el),
                SpeedRowOrder::DownloadTop => div().flex().flex_row().gap_2().child(down_el).child(up_el),
            },
        };
        pill = pill.child(net_seg);
    }

    if cfg.show_cpu {
        if cfg.show_network {
            pill = pill.child(div().w(px(1.0)).h_5().bg(theme::color(theme::BORDER_HIGHLIGHT)));
        }
        let cpu_val = format!("{:.0}%", sample.cpu_pct.clamp(0.0, 100.0));
        let cpu_seg = match cfg.layout {
            WidgetLayout::CompactTwoLine => div()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(div().text_color(theme::color(theme::TEXT_SECONDARY)).child("CPU"))
                .child(div().text_color(theme::color(cpu_col)).child(cpu_val)),
            WidgetLayout::SingleLine => div()
                .flex()
                .flex_row()
                .gap_1()
                .child(div().text_color(theme::color(theme::TEXT_SECONDARY)).child("CPU"))
                .child(div().text_color(theme::color(cpu_col)).child(cpu_val)),
        };
        pill = pill.child(cpu_seg);
    }

    if cfg.show_ram {
        if cfg.show_network || cfg.show_cpu {
            pill = pill.child(div().w(px(1.0)).h_5().bg(theme::color(theme::BORDER_HIGHLIGHT)));
        }
        let ram_val = format!("{:.0}%", sample.mem_pct.clamp(0.0, 100.0));
        let ram_seg = match cfg.layout {
            WidgetLayout::CompactTwoLine => div()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(div().text_color(theme::color(theme::TEXT_SECONDARY)).child("RAM"))
                .child(div().text_color(theme::color(ram_col)).child(ram_val)),
            WidgetLayout::SingleLine => div()
                .flex()
                .flex_row()
                .gap_1()
                .child(div().text_color(theme::color(theme::TEXT_SECONDARY)).child("RAM"))
                .child(div().text_color(theme::color(ram_col)).child(ram_val)),
        };
        pill = pill.child(ram_seg);
    }

    if cfg.show_gpu {
        if cfg.show_network || cfg.show_cpu || cfg.show_ram {
            pill = pill.child(div().w(px(1.0)).h_5().bg(theme::color(theme::BORDER_HIGHLIGHT)));
        }
        let gpu_val = format!("{:.0}%", sample.gpu_pct.clamp(0.0, 100.0));
        let gpu_seg = match cfg.layout {
            WidgetLayout::CompactTwoLine => div()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(div().text_color(theme::color(theme::TEXT_SECONDARY)).child("GPU"))
                .child(div().text_color(theme::color(gpu_col)).child(gpu_val)),
            WidgetLayout::SingleLine => div()
                .flex()
                .flex_row()
                .gap_1()
                .child(div().text_color(theme::color(theme::TEXT_SECONDARY)).child("GPU"))
                .child(div().text_color(theme::color(gpu_col)).child(gpu_val)),
        };
        pill = pill.child(gpu_seg);
    }

    div()
        .w_full()
        .flex_shrink_0()
        .px(px(theme::SPACE_4))
        .py(px(theme::SPACE_3))
        .rounded(px(theme::RADIUS_CONTROL))
        .bg(theme::color(theme::BG_SURFACE))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(theme::SPACE_4))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(theme::TEXT_CAPTION))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT_SECONDARY))
                        .child("LIVE TASKBAR PREVIEW"),
                )
                .child(
                    div()
                        .text_size(px(theme::TEXT_CAPTION))
                        .text_color(theme::color(theme::TEXT_MUTED))
                        .child(format!(
                            "{} \u{2022} {} {}px",
                            cfg.font_family.label(),
                            cfg.font_weight.label(),
                            cfg.font_size_px
                        )),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .px_3()
                .py_1p5()
                .rounded(px(theme::RADIUS_CONTROL))
                .bg(theme::color(0x0c111b))
                .border_1()
                .border_color(theme::hairline_border())
                .flex()
                .flex_row()
                .items_center()
                .child(pill),
        )
}

fn theme_swatch_option(
    id: &'static str,
    theme_preset: DashboardTheme,
    active: bool,
    cx: &mut Context<NetFlashDashboard>,
) -> impl IntoElement {
    let pal = theme::palette_for(theme_preset);
    div()
        .id(id)
        .flex_shrink_0()
        .px_2p5()
        .py_1p5()
        .rounded(px(theme::RADIUS_CONTROL))
        .border_1()
        .border_color(if active {
            theme::color(theme::ACCENT_CYAN)
        } else {
            theme::hairline_border()
        })
        .bg(if active {
            theme::color_alpha(theme::ACCENT_CYAN, 24)
        } else {
            theme::color(theme::BG_SURFACE)
        })
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .cursor_pointer()
        .hover(|s| s.bg(theme::color(theme::BG_HOVER)))
        .on_click(cx.listener(move |this, _, _, cx| {
            let mut next = this.config.clone();
            next.dashboard_theme = theme_preset;
            this.apply_config_change(next, cx);
        }))
        .child(
            div()
                .w(px(18.0))
                .h(px(14.0))
                .rounded(px(4.0))
                .bg(theme::color(pal.bg_base))
                .border_1()
                .border_color(theme::color(pal.border))
                .p(px(2.0))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .child(div().size(px(5.0)).rounded_full().bg(theme::color(pal.bg_panel)))
                .child(div().size(px(5.0)).rounded_full().bg(theme::color(pal.accent_cyan))),
        )
        .child(
            div()
                .text_size(px(theme::TEXT_SECONDARY_PX))
                .font_weight(if active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::MEDIUM
                })
                .text_color(if active {
                    theme::color(theme::TEXT_PRIMARY)
                } else {
                    theme::color(theme::TEXT_SECONDARY)
                })
                .child(theme_preset.label()),
        )
}

fn widget_style_btn(
    id: &'static str,
    style: WidgetColorStyle,
    current: WidgetColorStyle,
    cx: &mut Context<NetFlashDashboard>,
) -> impl IntoElement {
    segmented_option(id, style.label(), current == style, cx, move |this, cx| {
        let mut next = this.config.clone();
        next.color_style = style;
        this.apply_config_change(next, cx);
    })
}

fn font_family_btn(
    id: &'static str,
    family: TaskbarFont,
    current: TaskbarFont,
    cx: &mut Context<NetFlashDashboard>,
) -> impl IntoElement {
    segmented_option(id, family.label(), current == family, cx, move |this, cx| {
        let mut next = this.config.clone();
        next.font_family = family;
        this.apply_config_change(next, cx);
    })
}

fn font_weight_btn(
    id: &'static str,
    weight: TaskbarFontWeight,
    current: TaskbarFontWeight,
    cx: &mut Context<NetFlashDashboard>,
) -> impl IntoElement {
    segmented_option(id, weight.label(), current == weight, cx, move |this, cx| {
        let mut next = this.config.clone();
        next.font_weight = weight;
        this.apply_config_change(next, cx);
    })
}

fn font_size_btn(
    id: &'static str,
    px_size: u8,
    current: u8,
    cx: &mut Context<NetFlashDashboard>,
) -> impl IntoElement {
    let label = format!("{px_size}px");
    segmented_option(id, label, current == px_size, cx, move |this, cx| {
        let mut next = this.config.clone();
        next.font_size_px = px_size;
        this.apply_config_change(next, cx);
    })
}

fn opacity_btn(
    id: &'static str,
    pct: u8,
    current: u8,
    cx: &mut Context<NetFlashDashboard>,
) -> impl IntoElement {
    let label = format!("{pct}%");
    segmented_option(id, label, current == pct, cx, move |this, cx| {
        let mut next = this.config.clone();
        next.background_opacity = pct;
        this.apply_config_change(next, cx);
    })
}

fn budget_btn(
    id: &'static str,
    gb: u32,
    current: u32,
    cx: &mut Context<NetFlashDashboard>,
) -> impl IntoElement {
    let label = if gb == 0 {
        "Off".to_string()
    } else {
        format!("{gb} GB")
    };
    segmented_option(id, label, current == gb, cx, move |this, cx| {
        let mut next = this.config.clone();
        next.daily_budget_gb = gb;
        this.apply_config_change(next, cx);
    })
}

fn adapter_select_chip(
    idx: usize,
    name: String,
    active: bool,
    cx: &mut Context<NetFlashDashboard>,
) -> AnyElement {
    let target_name = name.clone();
    div()
        .id(("adapter-select", idx))
        .flex_shrink_0()
        .px_3()
        .py_1p5()
        .rounded(px(theme::RADIUS_CONTROL))
        .border_1()
        .border_color(if active {
            theme::color(theme::ACCENT_CYAN)
        } else {
            theme::hairline_border()
        })
        .bg(if active {
            theme::color_alpha(theme::ACCENT_CYAN, 24)
        } else {
            theme::color(theme::BG_SURFACE)
        })
        .text_size(px(theme::TEXT_SECONDARY_PX))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(if active {
            theme::color(theme::TEXT_PRIMARY)
        } else {
            theme::color(theme::TEXT_SECONDARY)
        })
        .cursor_pointer()
        .hover(|s| s.bg(theme::color(theme::BG_HOVER)))
        .on_click(cx.listener(move |this, _, _, cx| {
            let mut next: AppConfig = this.config.clone();
            next.selected_adapter = Some(target_name.clone());
            this.apply_config_change(next, cx);
        }))
        .child(name)
        .into_any_element()
}

fn sidebar_nav_item(
    id: &'static str,
    icon_kind: u8,
    label: &'static str,
    shortcut: &'static str,
    active: bool,
    icon_only: bool,
    cx: &mut Context<NetFlashDashboard>,
    on_click: impl Fn(&mut NetFlashDashboard, &mut Context<NetFlashDashboard>) + 'static,
) -> impl IntoElement {
    let bg = if active {
        theme::color(theme::BG_ELEVATED)
    } else {
        theme::color_alpha(0x000000, 0)
    };
    let text_col = if active {
        theme::color(theme::TEXT_PRIMARY)
    } else {
        theme::color(theme::TEXT_SECONDARY)
    };
    let bar_col = if active {
        theme::hsla_alpha(theme::ACCENT_CYAN, 1.0)
    } else {
        theme::hsla_alpha(theme::ACCENT_CYAN, 0.0)
    };

    let mut row = div()
        .id(id)
        .w_full()
        .h(px(38.0))
        .px(px(if icon_only { 6.0 } else { theme::SPACE_2 }))
        .rounded(px(theme::RADIUS_CONTROL))
        .bg(bg)
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .cursor_pointer()
        .hover(|s| s.bg(theme::color(theme::BG_SURFACE)))
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)));

    if icon_only {
        return row
            .justify_center()
            .gap_1p5()
            .child(div().w(px(3.0)).h(px(16.0)).rounded_full().bg(bar_col))
            .child(charts::nav_icon(icon_kind, active));
    }

    row = row
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(theme::SPACE_2))
                .child(div().w(px(3.0)).h(px(16.0)).rounded_full().bg(bar_col))
                .child(charts::nav_icon(icon_kind, active))
                .child(
                    div()
                        .text_size(px(theme::TEXT_BODY))
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(text_col)
                        .child(label),
                ),
        )
        .child(
            div()
                .pr_1()
                .text_size(px(theme::TEXT_CAPTION))
                .text_color(theme::color(theme::TEXT_MUTED))
                .child(shortcut),
        );
    row
}

fn split_value_and_unit(rate: &str) -> (String, String) {
    match rate.split_once(' ') {
        Some((num, unit)) => (num.to_string(), unit.to_string()),
        None => (rate.to_string(), String::new()),
    }
}

#[allow(clippy::too_many_arguments)]
fn speed_hero_card(
    title: &'static str,
    arrow: &'static str,
    current_speed: String,
    peak_speed: String,
    avg_speed: String,
    series: &[f32],
    accent_hex: u32,
    stacked: bool,
) -> impl IntoElement {
    let (num_str, unit_str) = split_value_and_unit(&current_speed);

    let card = div()
        .relative()
        .overflow_hidden()
        .p(px(theme::SPACE_4))
        .rounded(px(theme::RADIUS_HERO))
        .bg(theme::color(theme::BG_PANEL))
        .border_1()
        .border_color(theme::hairline_border())
        .shadow(theme::card_shadow())
        .child(
            div()
                .absolute()
                .inset_0()
                .bg(theme::hero_tint_gradient(accent_hex)),
        )
        .child(
            div()
                .relative()
                .flex()
                .flex_col()
                .gap(px(theme::SPACE_3))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(theme::SPACE_2))
                                .min_w_0()
                                .child(
                                    div()
                                        .size_6()
                                        .flex_shrink_0()
                                        .rounded(px(theme::RADIUS_CONTROL))
                                        .bg(theme::color_alpha(accent_hex, 28))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .text_size(px(theme::TEXT_SECONDARY_PX))
                                        .font_weight(FontWeight::BOLD)
                                        .text_color(theme::color(accent_hex))
                                        .child(arrow),
                                )
                                .child(
                                    div()
                                        .text_size(px(theme::TEXT_BODY))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::color(theme::TEXT_SECONDARY))
                                        .truncate()
                                        .child(title),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .flex_shrink_0()
                                .child(quiet_chip(format!("Peak {peak_speed}")))
                                .child(quiet_chip(format!("Avg {avg_speed}"))),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_baseline()
                        .gap(px(6.0))
                        .child(
                            div()
                                .min_w(px(108.0))
                                .text_size(px(theme::TEXT_HERO))
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme::color(theme::TEXT_PRIMARY))
                                .child(num_str),
                        )
                        .child(
                            div()
                                .text_size(px(theme::TEXT_CARD_TITLE))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme::color(theme::TEXT_SECONDARY))
                                .child(unit_str),
                        ),
                )
                .child(charts::mini_sparkline(series, accent_hex, 34.0)),
        );

    if stacked {
        card.w_full().flex_shrink_0()
    } else {
        card.flex_1().min_w_0()
    }
}

fn quiet_chip(text: String) -> impl IntoElement {
    div()
        .px_2()
        .py_0p5()
        .rounded(px(theme::RADIUS_CONTROL))
        .bg(theme::color(theme::BG_ELEVATED))
        .text_size(px(theme::TEXT_CAPTION))
        .font_weight(FontWeight::MEDIUM)
        .text_color(theme::color(theme::TEXT_SECONDARY))
        .child(text)
}

fn summary_stat_card(
    title: &'static str,
    value: String,
    subtitle: String,
    accent_hex: u32,
    stacked: bool,
) -> impl IntoElement {
    responsive_card(
        stacked,
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(theme::SPACE_2))
                    .child(div().size_2().rounded_full().bg(theme::color(accent_hex)))
                    .child(
                        div()
                            .text_size(px(theme::TEXT_SECONDARY_PX))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(theme::TEXT_SECONDARY))
                            .child(title),
                    ),
            )
            .child(
                div()
                    .text_size(px(theme::TEXT_PAGE_TITLE))
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::color(theme::TEXT_PRIMARY))
                    .child(value),
            )
            .child(
                div()
                    .text_size(px(theme::TEXT_CAPTION))
                    .text_color(theme::color(theme::TEXT_MUTED))
                    .child(subtitle),
            ),
    )
}

fn empty_table_state(msg: &'static str) -> impl IntoElement {
    div()
        .w_full()
        .py(px(theme::SPACE_6))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(theme::TEXT_SECONDARY_PX))
        .text_color(theme::color(theme::TEXT_MUTED))
        .child(msg)
}

fn app_table_container(
    show_live_rates: bool,
    compact: bool,
    rows: Vec<AnyElement>,
) -> impl IntoElement {
    let header = div()
        .w_full()
        .px(px(theme::SPACE_3))
        .py(px(theme::SPACE_2))
        .bg(theme::color(theme::BG_SURFACE))
        .border_b_1()
        .border_color(theme::hairline_border())
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(theme::SPACE_3))
        .text_size(px(theme::TEXT_CAPTION))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::color(theme::TEXT_MUTED))
        .child(div().flex_1().min_w_0().child("APPLICATION"))
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(theme::SPACE_3))
                .children((show_live_rates && !compact).then(|| {
                    div().w(px(142.0)).text_right().child("LIVE RATE")
                }))
                .children((!compact).then(|| div().w(px(86.0)).text_right().child("DOWN")))
                .children((!compact).then(|| div().w(px(86.0)).text_right().child("UP")))
                .child(div().w(px(82.0)).text_right().child("TOTAL")),
        );

    div()
        .w_full()
        .rounded(px(theme::RADIUS_CONTROL))
        .border_1()
        .border_color(theme::hairline_border())
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(header)
        .children(rows)
}

fn plain_default_app_icon() -> AnyElement {
    div()
        .size(px(20.0))
        .rounded(px(6.0))
        .bg(theme::color(theme::BG_ELEVATED))
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(
            div()
                .w_full()
                .h(px(5.0))
                .bg(theme::color_alpha(theme::ACCENT_CYAN, 75)),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .size(px(6.0))
                        .rounded_full()
                        .bg(theme::color_alpha(theme::TEXT_SECONDARY, 120)),
                ),
        )
        .into_any_element()
}

fn app_usage_row(
    idx: usize,
    app: &AppUsageEntry,
    max_total_bytes: u64,
    unit: RateUnit,
    show_live_rates: bool,
    compact: bool,
    icon: Option<Arc<Image>>,
) -> AnyElement {
    let combined = app.total_rx_bytes.saturating_add(app.total_tx_bytes);
    let share_ratio = (combined as f64 / max_total_bytes.max(1) as f64).clamp(0.0, 1.0) as f32;

    let icon_el = match icon {
        Some(image) => div()
            .size(px(20.0))
            .flex_shrink_0()
            .rounded(px(6.0))
            .overflow_hidden()
            .child(
                img(ImageSource::Image(image))
                    .size(px(20.0))
                    .object_fit(ObjectFit::Contain),
            )
            .into_any_element(),
        None => plain_default_app_icon(),
    };

    let mut row = div()
        .id(("app-row", idx))
        .relative()
        .w_full()
        .flex_shrink_0()
        .px(px(theme::SPACE_3))
        .py(px(10.0))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(theme::SPACE_3))
        .hover(|s| s.bg(theme::hsla_alpha(theme::TEXT_PRIMARY, 0.04)));

    if idx > 0 {
        row = row.border_t_1().border_color(theme::hairline_border());
    }

    row.child(
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .w(relative(share_ratio))
            .bg(theme::hsla_alpha(theme::ACCENT_CYAN, 0.06)),
    )
    .child(
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(10.0))
            .child(icon_el)
            .child(
                div()
                    .text_size(px(theme::TEXT_BODY))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::color(theme::TEXT_PRIMARY))
                    .truncate()
                    .child(app.name.clone()),
            )
            .children((app.active_connections > 0).then(|| {
                div()
                    .px_1p5()
                    .py_0p5()
                    .rounded(px(theme::RADIUS_CONTROL))
                    .bg(theme::color(theme::BG_ELEVATED))
                    .text_size(px(theme::TEXT_CAPTION))
                    .text_color(theme::color(theme::TEXT_MUTED))
                    .child(format!("{}", app.active_connections))
            })),
    )
    .child(
        div()
            .relative()
            .flex_shrink_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(theme::SPACE_3))
            .text_size(px(theme::TEXT_SECONDARY_PX))
            .children((show_live_rates && !compact).then(|| {
                div()
                    .w(px(142.0))
                    .text_right()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::color(theme::TEXT_SECONDARY))
                    .child(format!(
                        "\u{2191}{}  \u{2193}{}",
                        telemetry::format_rate(app.tx_bps, unit),
                        telemetry::format_rate(app.rx_bps, unit),
                    ))
            }))
            .children((!compact).then(|| {
                div()
                    .w(px(86.0))
                    .text_right()
                    .text_color(theme::color(theme::ACCENT_EMERALD))
                    .child(format!(
                        "\u{2193} {}",
                        telemetry::format_bytes(app.total_rx_bytes)
                    ))
            }))
            .children((!compact).then(|| {
                div()
                    .w(px(86.0))
                    .text_right()
                    .text_color(theme::color(theme::ACCENT_AMBER))
                    .child(format!(
                        "\u{2191} {}",
                        telemetry::format_bytes(app.total_tx_bytes)
                    ))
            }))
            .child(
                div()
                    .w(px(82.0))
                    .text_right()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::color(theme::TEXT_PRIMARY))
                    .child(telemetry::format_bytes(combined)),
            ),
    )
    .into_any_element()
}

fn adapter_row(
    with_top_divider: bool,
    nic: &AdapterSnapshot,
    unit: RateUnit,
    compact: bool,
) -> AnyElement {
    let status_hex = if nic.is_up {
        theme::STATUS_OK
    } else {
        theme::TEXT_MUTED
    };
    let status_text = if nic.is_up { "Connected" } else { "Offline" };
    let kind_text = if nic.is_physical { "Physical" } else { "Virtual" };

    let mut row = div()
        .w_full()
        .flex_shrink_0()
        .py(px(10.0))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(theme::SPACE_4));

    if with_top_divider {
        row = row.border_t_1().border_color(theme::hairline_border());
    }

    row.child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(theme::SPACE_2))
                    .child(div().size_2().flex_shrink_0().rounded_full().bg(theme::color(status_hex)))
                    .child(
                        div()
                            .text_size(px(theme::TEXT_BODY))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::color(theme::TEXT_PRIMARY))
                            .truncate()
                            .child(nic.name.clone()),
                    )
                    .child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded(px(theme::RADIUS_CONTROL))
                            .bg(theme::color(theme::BG_ELEVATED))
                            .text_size(px(theme::TEXT_CAPTION))
                            .text_color(theme::color(theme::TEXT_SECONDARY))
                            .child(kind_text),
                    )
                    .child(
                        div()
                            .px_1p5()
                            .py_0p5()
                            .rounded_full()
                            .bg(theme::color_alpha(status_hex, 22))
                            .text_size(px(theme::TEXT_CAPTION))
                            .text_color(theme::color(status_hex))
                            .child(status_text),
                    ),
            )
            .child(
                div()
                    .text_size(px(theme::TEXT_CAPTION))
                    .text_color(theme::color(theme::TEXT_MUTED))
                    .truncate()
                    .child(format!(
                        "{}  \u{2022}  Session RX {} / TX {}",
                        nic.description,
                        telemetry::format_bytes(nic.session_rx_bytes),
                        telemetry::format_bytes(nic.session_tx_bytes),
                    )),
            ),
    )
    .child(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(theme::SPACE_2))
            .flex_shrink_0()
            .text_size(px(theme::TEXT_SECONDARY_PX))
            .font_weight(FontWeight::SEMIBOLD)
            .children((!compact).then(|| {
                div()
                    .px_2p5()
                    .py_1()
                    .rounded(px(theme::RADIUS_CONTROL))
                    .bg(theme::color_alpha(theme::ACCENT_AMBER, 22))
                    .text_color(theme::color(theme::ACCENT_AMBER))
                    .child(format!("\u{2191} {}", telemetry::format_rate(nic.tx_bps, unit)))
            }))
            .child(
                div()
                    .px_2p5()
                    .py_1()
                    .rounded(px(theme::RADIUS_CONTROL))
                    .bg(theme::color_alpha(theme::ACCENT_EMERALD, 22))
                    .text_color(theme::color(theme::ACCENT_EMERALD))
                    .child(format!("\u{2193} {}", telemetry::format_rate(nic.rx_bps, unit))),
            ),
    )
    .into_any_element()
}

fn range_pill(
    id: &'static str,
    label: &'static str,
    active: bool,
    cx: &mut Context<NetFlashDashboard>,
    on_click: impl Fn(&mut NetFlashDashboard, &mut Context<NetFlashDashboard>) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex_shrink_0()
        .px_3()
        .py_1()
        .rounded(px(6.0))
        .bg(if active {
            theme::color(theme::BG_PANEL)
        } else {
            theme::color_alpha(0x000000, 0)
        })
        .border_1()
        .border_color(if active {
            theme::hairline_border()
        } else {
            theme::color_alpha(0x000000, 0)
        })
        .text_size(px(theme::TEXT_SECONDARY_PX))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(if active {
            theme::color(theme::TEXT_PRIMARY)
        } else {
            theme::color(theme::TEXT_SECONDARY)
        })
        .cursor_pointer()
        .hover(|s| s.bg(theme::color(theme::BG_ELEVATED)))
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
        .child(label)
}

fn segmented_group(items: Vec<AnyElement>) -> impl IntoElement {
    div()
        .p(px(2.0))
        .rounded(px(theme::RADIUS_CONTROL))
        .bg(theme::color(theme::BG_SURFACE))
        .border_1()
        .border_color(theme::hairline_border())
        .flex()
        .flex_row()
        .items_center()
        .gap(px(2.0))
        .children(items)
}

fn segmented_option(
    id: &'static str,
    label: impl Into<SharedString>,
    active: bool,
    cx: &mut Context<NetFlashDashboard>,
    on_click: impl Fn(&mut NetFlashDashboard, &mut Context<NetFlashDashboard>) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex_shrink_0()
        .px_2p5()
        .py_1()
        .rounded(px(6.0))
        .bg(if active {
            theme::color(theme::BG_ELEVATED)
        } else {
            theme::color_alpha(0x000000, 0)
        })
        .border_1()
        .border_color(if active {
            theme::color_alpha(theme::ACCENT_CYAN, 110)
        } else {
            theme::color_alpha(0x000000, 0)
        })
        .text_size(px(theme::TEXT_SECONDARY_PX))
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(if active {
            theme::color(theme::TEXT_PRIMARY)
        } else {
            theme::color(theme::TEXT_SECONDARY)
        })
        .cursor_pointer()
        .hover(|s| s.bg(theme::color(theme::BG_HOVER)))
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
        .child(label.into())
}

fn settings_group_card(
    title: &'static str,
    subtitle: impl Into<SharedString>,
    rows: Vec<AnyElement>,
) -> impl IntoElement {
    div()
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .p(px(theme::SPACE_4))
        .rounded(px(theme::RADIUS_CARD))
        .bg(theme::panel_gradient())
        .border_1()
        .border_color(theme::hairline_border())
        .shadow(theme::card_shadow())
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .pb(px(theme::SPACE_3))
                .child(
                    div()
                        .text_size(px(theme::TEXT_CARD_TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT_PRIMARY))
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(theme::TEXT_SECONDARY_PX))
                        .text_color(theme::color(theme::TEXT_MUTED))
                        .truncate()
                        .child(subtitle.into()),
                ),
        )
        .children(rows)
}

fn grouped_row(
    stacked: bool,
    with_top_divider: bool,
    title: &'static str,
    subtitle: impl Into<SharedString>,
    controls: impl IntoElement,
) -> impl IntoElement {
    let label_block = div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .text_size(px(theme::TEXT_BODY))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::TEXT_PRIMARY))
                .child(title),
        )
        .child(
            div()
                .text_size(px(theme::TEXT_SECONDARY_PX))
                .text_color(theme::color(theme::TEXT_MUTED))
                .truncate()
                .child(subtitle.into()),
        );

    let mut base = div().w_full().flex_shrink_0().py(px(theme::SPACE_3)).flex();
    if with_top_divider {
        base = base.border_t_1().border_color(theme::hairline_border());
    }

    if stacked {
        base.flex_col()
            .gap(px(theme::SPACE_2))
            .child(label_block)
            .child(div().w_full().flex().flex_row().items_center().child(controls))
    } else {
        base.flex_row()
            .items_center()
            .justify_between()
            .gap(px(theme::SPACE_4))
            .child(label_block.flex_1().min_w_0())
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .child(controls),
            )
    }
}

fn exact_tracking_setting_row(
    enabled: bool,
    mode: AppTrackingMode,
    cx: &mut Context<NetFlashDashboard>,
) -> impl IntoElement {
    let (badge_text, badge_hex) = match mode {
        AppTrackingMode::Estimate => ("Estimate", theme::TEXT_SECONDARY),
        AppTrackingMode::ExactActive => ("Exact Active", theme::ACCENT_EMERALD),
        AppTrackingMode::ExactRequestedButNotElevated => ("Not Elevated", theme::ACCENT_AMBER),
    };

    div()
        .id("set-exact-app-tracking")
        .w_full()
        .flex_shrink_0()
        .py(px(theme::SPACE_3))
        .border_t_1()
        .border_color(theme::hairline_border())
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(theme::SPACE_4))
        .cursor_pointer()
        .hover(|s| s.bg(theme::hsla_alpha(theme::TEXT_PRIMARY, 0.03)))
        .on_click(cx.listener(|this, _, _, cx| {
            let mut next = this.config.clone();
            next.exact_app_tracking = !next.exact_app_tracking;
            this.apply_config_change(next, cx);
        }))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(theme::TEXT_BODY))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::color(theme::TEXT_PRIMARY))
                        .child("Exact Per-App Tracking (Requires Administrator)"),
                )
                .child(
                    div()
                        .text_size(px(theme::TEXT_SECONDARY_PX))
                        .text_color(theme::color(theme::TEXT_MUTED))
                        .truncate()
                        .child("Uses TCP EStats when elevated; otherwise shows estimates"),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(theme::SPACE_2))
                .child(
                    div()
                        .flex_shrink_0()
                        .px_2p5()
                        .py_0p5()
                        .rounded_full()
                        .bg(theme::color_alpha(badge_hex, 24))
                        .text_size(px(theme::TEXT_CAPTION))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(badge_hex))
                        .child(badge_text),
                )
                .child(toggle_switch(enabled)),
        )
}

fn grouped_toggle_row(
    id: &'static str,
    with_top_divider: bool,
    title: &'static str,
    subtitle: &'static str,
    enabled: bool,
    cx: &mut Context<NetFlashDashboard>,
    on_click: impl Fn(&mut NetFlashDashboard, &mut Context<NetFlashDashboard>) + 'static,
) -> impl IntoElement {
    let mut base = div()
        .id(id)
        .w_full()
        .flex_shrink_0()
        .py(px(theme::SPACE_3))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(theme::SPACE_4))
        .cursor_pointer()
        .hover(|s| s.bg(theme::hsla_alpha(theme::TEXT_PRIMARY, 0.03)))
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)));

    if with_top_divider {
        base = base.border_t_1().border_color(theme::hairline_border());
    }

    base.child(
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .child(
                div()
                    .text_size(px(theme::TEXT_BODY))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(theme::color(theme::TEXT_PRIMARY))
                    .child(title),
            )
            .child(
                div()
                    .text_size(px(theme::TEXT_SECONDARY_PX))
                    .text_color(theme::color(theme::TEXT_MUTED))
                    .truncate()
                    .child(subtitle),
            ),
    )
    .child(toggle_switch(enabled))
}

fn toggle_switch(enabled: bool) -> impl IntoElement {
    let track = div()
        .flex_shrink_0()
        .w(px(42.0))
        .h(px(22.0))
        .p(px(2.0))
        .rounded_full()
        .bg(if enabled {
            theme::color(theme::ACCENT_EMERALD)
        } else {
            theme::color(theme::BG_ELEVATED)
        })
        .border_1()
        .border_color(if enabled {
            theme::color(theme::ACCENT_EMERALD)
        } else {
            theme::hairline_border()
        })
        .flex()
        .flex_row()
        .items_center();
    let track = if enabled {
        track.justify_end()
    } else {
        track.justify_start()
    };
    track.child(div().size_4().rounded_full().bg(if enabled {
        theme::color(0xffffff)
    } else {
        theme::color(theme::TEXT_SECONDARY)
    }))
}

fn responsive_card(stacked: bool, body: impl IntoElement) -> impl IntoElement {
    let base = div()
        .overflow_hidden()
        .p(px(theme::SPACE_4))
        .rounded(px(theme::RADIUS_CARD))
        .bg(theme::panel_gradient())
        .border_1()
        .border_color(theme::hairline_border())
        .shadow(theme::card_shadow())
        .flex()
        .flex_col()
        .child(body);

    if stacked {
        base.w_full().flex_shrink_0()
    } else {
        base.flex_1().min_w_0()
    }
}

fn panel_card(
    title: impl Into<SharedString>,
    badge_chip: Option<&'static str>,
    right_content: AnyElement,
    body: impl IntoElement,
) -> impl IntoElement {
    let left_title = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(theme::SPACE_2))
        .child(
            div()
                .text_size(px(theme::TEXT_CARD_TITLE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(theme::TEXT_PRIMARY))
                .child(title.into()),
        )
        .children(badge_chip.map(|label| {
            div()
                .flex_shrink_0()
                .px_2()
                .py_0p5()
                .rounded_full()
                .bg(theme::color_alpha(theme::ACCENT_AMBER, 22))
                .text_size(px(theme::TEXT_CAPTION))
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::ACCENT_AMBER))
                .child(label)
        }));

    let header = div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(px(theme::SPACE_3))
        .child(left_title)
        .child(div().flex_shrink_0().child(right_content));

    div()
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .p(px(theme::SPACE_4))
        .rounded(px(theme::RADIUS_CARD))
        .bg(theme::panel_gradient())
        .border_1()
        .border_color(theme::hairline_border())
        .shadow(theme::card_shadow())
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap(px(theme::SPACE_3))
                .child(header)
                .child(body),
        )
}

fn vital_chip(dot_hex: u32, label: &'static str, value: String) -> impl IntoElement {
    div()
        .flex_shrink_0()
        .px_2p5()
        .py_1()
        .rounded_full()
        .bg(theme::color(theme::BG_PANEL))
        .border_1()
        .border_color(theme::hairline_border())
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .text_size(px(theme::TEXT_CAPTION))
        .child(div().size_2().rounded_full().bg(theme::color(dot_hex)))
        .child(div().text_color(theme::color(theme::TEXT_MUTED)).child(label))
        .child(
            div()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(theme::TEXT_PRIMARY))
                .child(value),
        )
}

fn spec_row(label: &'static str, value: String) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .text_size(px(theme::TEXT_CAPTION))
        .child(
            div()
                .text_color(theme::color(theme::TEXT_MUTED))
                .flex_shrink_0()
                .child(label),
        )
        .child(
            div()
                .text_color(theme::color(theme::TEXT_SECONDARY))
                .truncate()
                .child(value),
        )
}

fn metric_kv(label: &'static str, value: String) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_2()
        .text_size(px(theme::TEXT_SECONDARY_PX))
        .child(
            div()
                .text_color(theme::color(theme::TEXT_MUTED))
                .flex_shrink_0()
                .child(label),
        )
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::TEXT_SECONDARY))
                .truncate()
                .child(value),
        )
}

fn legend_dot(hex: u32, label: String) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .text_size(px(theme::TEXT_SECONDARY_PX))
        .text_color(theme::color(theme::TEXT_SECONDARY))
        .child(div().size_2().rounded_full().bg(theme::color(hex)))
        .child(label)
}
