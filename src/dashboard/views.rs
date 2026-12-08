use std::sync::Arc;

use gpui::{
    AnyElement, Context, FontWeight, Image, ImageSource, ObjectFit, SharedString, div, img,
    prelude::*, px,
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
        let compact = viewport_w > 0.0 && viewport_w < 1040.0;
        let sidebar_w = if compact { px(204.0) } else { px(236.0) };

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
            .unwrap_or_else(|| "Auto Physical".to_string());

        let order_label = match self.config.speed_order {
            SpeedRowOrder::UploadTop => "\u{2191} Top / \u{2193} Bottom",
            SpeedRowOrder::DownloadTop => "\u{2193} Top / \u{2191} Bottom",
        };

        div()
            .w(sidebar_w)
            .h_full()
            .flex_shrink_0()
            .bg(theme::color(theme::BG_SIDEBAR))
            .border_r_1()
            .border_color(theme::color(theme::BORDER))
            .p_4()
            .flex()
            .flex_col()
            .justify_between()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_5()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .px_1()
                            .child(charts::brand_logo(36.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(theme::color(theme::TEXT_PRIMARY))
                                            .child("NetFlash"),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .text_color(theme::color(theme::TEXT_MUTED))
                                            .truncate()
                                            .child("Taskbar Telemetry"),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1p5()
                            .child(
                                div()
                                    .px_2()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::color(theme::TEXT_MUTED))
                                    .child("CONSOLE"),
                            )
                            .child(sidebar_nav_item(
                                "nav-overview",
                                0,
                                "Overview",
                                "1",
                                self.active_tab == DashboardTab::Overview,
                                cx,
                                |this, cx| this.switch_tab(DashboardTab::Overview, cx),
                            ))
                            .child(sidebar_nav_item(
                                "nav-history",
                                1,
                                "History",
                                "2",
                                self.active_tab == DashboardTab::History,
                                cx,
                                |this, cx| this.switch_tab(DashboardTab::History, cx),
                            ))
                            .child(sidebar_nav_item(
                                "nav-settings",
                                2,
                                "Settings",
                                "3",
                                self.active_tab == DashboardTab::Settings,
                                cx,
                                |this, cx| this.switch_tab(DashboardTab::Settings, cx),
                            )),
                    )
                    .child(
                        div()
                            .p_3()
                            .rounded_xl()
                            .bg(theme::color(theme::BG_PANEL))
                            .border_1()
                            .border_color(theme::color(theme::BORDER))
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme::color(theme::TEXT_MUTED))
                                            .child("DAEMON"),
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
                                            .bg(theme::color_alpha(status_hex, 28))
                                            .child(
                                                div()
                                                    .size_1p5()
                                                    .rounded_full()
                                                    .bg(theme::color(status_hex)),
                                            )
                                            .child(
                                                div()
                                                    .text_xs()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(theme::color(status_hex))
                                                    .child(status_label),
                                            ),
                                    ),
                            )
                            .child(spec_row("Adapter", adapter_label))
                            .child(spec_row("Cadence", poll_label.to_string()))
                            .child(spec_row(
                                "Today",
                                telemetry::format_bytes(
                                    self.live
                                        .today_rx_bytes
                                        .saturating_add(self.live.today_tx_bytes),
                                ),
                            ))
                            .child(spec_row(
                                "Session",
                                telemetry::format_uptime(self.live.uptime_secs),
                            )),
                    ),
            )
            .child(
                div()
                    .p_3()
                    .rounded_xl()
                    .bg(theme::color(theme::BG_PANEL))
                    .border_1()
                    .border_color(theme::color(theme::BORDER))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(theme::TEXT_MUTED))
                            .child("TASKBAR PILL"),
                    )
                    .child(spec_row(
                        "Widget",
                        if self.config.show_taskbar_widget {
                            "Visible".to_string()
                        } else {
                            "Hidden".to_string()
                        },
                    ))
                    .child(spec_row("Order", order_label.to_string()))
                    .child(spec_row(
                        "Type",
                        format!(
                            "{} {}",
                            self.config.font_weight.label(),
                            self.config.font_size_px
                        ),
                    ))
                    .child(spec_row(
                        "Style",
                        self.config.color_style.label().to_string(),
                    )),
            )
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
                    .text_xs()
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
                "Hourly, 7-day, and 30-day transfer totals alongside per-app history",
            ),
            DashboardTab::Settings => (
                "Settings",
                "Live-synced taskbar widget typography, layout, hover flyout, and startup",
            ),
        };

        let sample = &self.live.sample;
        let unit = self.config.rate_unit;
        let cpu_hex = theme::usage_hex(sample.cpu_pct, theme::ACCENT_CYAN);
        let mem_hex = theme::usage_hex(sample.mem_pct, theme::ACCENT_VIOLET);

        let mut left = div()
            .flex()
            .flex_col()
            .gap_0p5()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_lg()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::color(theme::TEXT_PRIMARY))
                    .child(title),
            );

        if !narrow {
            left = left.child(
                div()
                    .text_xs()
                    .text_color(theme::color(theme::TEXT_MUTED))
                    .truncate()
                    .child(subtitle),
            );
        }

        div()
            .w_full()
            .h(px(62.0))
            .flex_shrink_0()
            .px(if compact { px(16.0) } else { px(24.0) })
            .bg(theme::color(theme::BG_SIDEBAR))
            .border_b_1()
            .border_color(theme::color(theme::BORDER))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_3()
            .child(left)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .flex_shrink_0()
                    .children(update_pill)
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
                    )),
            )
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
                .px_6()
                .py_2()
                .bg(theme::color_alpha(accent, 28))
                .border_b_1()
                .border_color(theme::color_alpha(accent, 90))
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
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
                        .py_0p5()
                        .rounded_md()
                        .text_xs()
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
        let mut live_app_rows: Vec<AnyElement> = Vec::with_capacity(top_apps.len().min(8));
        for app in top_apps.iter().take(8) {
            let icon = self.icon_cache.get(app.exe_path.as_deref());
            live_app_rows.push(app_usage_row(
                app,
                max_app_bytes,
                unit,
                true,
                compact,
                icon,
            ));
        }

        let mut adapter_rows: Vec<AnyElement> = Vec::with_capacity(adapters.len());
        for nic in adapters {
            adapter_rows.push(adapter_row(nic, unit, compact));
        }

        let app_mode_badge = if !self.config.track_app_usage {
            "Disabled in Settings"
        } else {
            match self.live.app_tracking_mode {
                AppTrackingMode::ExactActive => "Exact TCP EStats",
                AppTrackingMode::ExactRequestedButNotElevated => "Estimate (Not Elevated)",
                AppTrackingMode::Estimate => "Estimate (Socket + Process I/O)",
            }
        };
        let show_estimate_badge = self.live.app_tracking_mode != AppTrackingMode::ExactActive;

        let mut col = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(if compact { px(16.0) } else { px(20.0) })
            .child(responsive_two_col(
                narrow,
                speed_hero_card(
                    "Download Throughput",
                    "\u{2193}",
                    telemetry::format_rate(sample.rx_bps, unit),
                    telemetry::format_rate(stats.peak_rx_bps, unit),
                    telemetry::format_rate(stats.avg_rx_bps, unit),
                    theme::ACCENT_EMERALD,
                    narrow,
                ),
                speed_hero_card(
                    "Upload Throughput",
                    "\u{2191}",
                    telemetry::format_rate(sample.tx_bps, unit),
                    telemetry::format_rate(stats.peak_tx_bps, unit),
                    telemetry::format_rate(stats.avg_tx_bps, unit),
                    theme::ACCENT_AMBER,
                    narrow,
                ),
            ));

        if budget_gb > 0 {
            let budget_bytes = (budget_gb as u64) * 1024 * 1024 * 1024;
            let pct = ((today_total as f64 / budget_bytes.max(1) as f64) * 100.0) as f32;
            col = col.child(panel(
                "Daily Data Budget",
                Some(SharedString::from(format!(
                    "{} / {} GB ({:.1}%)",
                    telemetry::format_bytes(today_total),
                    budget_gb,
                    pct
                ))),
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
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
                            .text_xs()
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
            .child(panel(
                "Live Bandwidth Waveform",
                Some(SharedString::from(format!(
                    "Today {}  \u{2022}  Peak \u{2193} {}",
                    telemetry::format_bytes(today_total),
                    telemetry::format_rate(stats.peak_rx_bps, unit)
                ))),
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_4()
                            .child(legend_dot(
                                theme::ACCENT_EMERALD,
                                format!("Download {}", telemetry::format_rate(sample.rx_bps, unit)),
                            ))
                            .child(legend_dot(
                                theme::ACCENT_AMBER,
                                format!("Upload {}", telemetry::format_rate(sample.tx_bps, unit)),
                            )),
                    )
                    .child(charts::dual_bandwidth_chart(rx_series, tx_series, 185.0)),
            ))
            .child(responsive_two_col(
                narrow,
                responsive_card(
                    narrow,
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_4()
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
                                .gap_2()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(theme::color(theme::TEXT_PRIMARY))
                                        .child("Processor Load"),
                                )
                                .child(metric_kv(
                                    "Current",
                                    format!("{:.1}%", sample.cpu_pct),
                                ))
                                .child(metric_kv(
                                    "Session Peak",
                                    format!("{:.1}%", stats.peak_cpu_pct),
                                ))
                                .child(charts::usage_bar(
                                    sample.cpu_pct,
                                    theme::ACCENT_CYAN,
                                    theme::ACCENT_INDIGO,
                                    6.0,
                                )),
                        ),
                ),
                responsive_card(
                    narrow,
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_4()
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
                                .gap_2()
                                .child(
                                    div()
                                        .text_sm()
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
            .child(panel(
                "Live Network Applications",
                Some(SharedString::from(app_mode_badge)),
                if !self.config.track_app_usage {
                    div()
                        .py_3()
                        .text_xs()
                        .text_color(theme::color(theme::TEXT_MUTED))
                        .child("Per-app network tracking is disabled. Enable it in Settings to inspect app traffic.")
                        .into_any_element()
                } else if live_app_rows.is_empty() {
                    div()
                        .py_3()
                        .text_xs()
                        .text_color(theme::color(theme::TEXT_MUTED))
                        .child("No active application traffic detected yet.")
                        .into_any_element()
                } else {
                    app_table_container(true, compact, show_estimate_badge, live_app_rows)
                        .into_any_element()
                },
            ))
            .child(panel(
                "Active Network Adapters",
                Some(SharedString::from(format!(
                    "{active_adapter_count} up / {} detected",
                    adapters.len()
                ))),
                if adapter_rows.is_empty() {
                    div()
                        .py_3()
                        .text_xs()
                        .text_color(theme::color(theme::TEXT_MUTED))
                        .child("No active network adapters reported yet.")
                        .into_any_element()
                } else {
                    div()
                        .w_full()
                        .rounded_xl()
                        .bg(theme::color(theme::BG_SURFACE))
                        .border_1()
                        .border_color(theme::color(theme::BORDER_SUBTLE))
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .children(adapter_rows)
                        .into_any_element()
                },
            ));

        scroll_page("overview-scroll", compact, col)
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

        let buckets = payload.map(|h| h.buckets.clone()).unwrap_or_default();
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
        let mut history_app_rows: Vec<AnyElement> = Vec::with_capacity(app_usage.len());
        for app in app_usage {
            let icon = self.icon_cache.get(app.exe_path.as_deref());
            history_app_rows.push(app_usage_row(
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
                .gap_3()
        } else {
            div()
                .w_full()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
        }
        .child(
            div()
                .p_1()
                .rounded_xl()
                .bg(theme::color(theme::BG_PANEL))
                .border_1()
                .border_color(theme::color(theme::BORDER))
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                    .child(range_pill(
                        "range-hour",
                        "Last Hour (1s)",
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
                    .gap_2()
                    .child(
                        div()
                            .px_3()
                            .py_1p5()
                            .rounded_full()
                            .bg(theme::color(theme::BG_PANEL))
                            .border_1()
                            .border_color(theme::color(theme::BORDER))
                            .text_xs()
                            .text_color(theme::color(theme::TEXT_SECONDARY))
                            .child(format!("{} buckets", buckets.len())),
                    )
                    .child(
                        div()
                            .id("export-csv-btn")
                            .px_3()
                            .py_1p5()
                            .rounded_lg()
                            .bg(theme::color(theme::BG_PANEL))
                            .border_1()
                            .border_color(theme::color(theme::BORDER_HIGHLIGHT))
                            .text_xs()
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
                .gap_3()
                .child(summary_stat_card(
                    "Downloaded",
                    telemetry::format_bytes(total_rx),
                    format!("Peak {}", telemetry::format_rate(peak_rx, unit)),
                    theme::ACCENT_EMERALD,
                    true,
                ))
                .child(summary_stat_card(
                    "Uploaded",
                    telemetry::format_bytes(total_tx),
                    format!("Peak {}", telemetry::format_rate(peak_tx, unit)),
                    theme::ACCENT_AMBER,
                    true,
                ))
                .child(summary_stat_card(
                    "Combined Volume",
                    telemetry::format_bytes(combined),
                    "RX + TX Total".to_string(),
                    theme::ACCENT_CYAN,
                    true,
                ))
        } else {
            div()
                .w_full()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .gap_4()
                .child(summary_stat_card(
                    "Downloaded",
                    telemetry::format_bytes(total_rx),
                    format!("Peak {}", telemetry::format_rate(peak_rx, unit)),
                    theme::ACCENT_EMERALD,
                    false,
                ))
                .child(summary_stat_card(
                    "Uploaded",
                    telemetry::format_bytes(total_tx),
                    format!("Peak {}", telemetry::format_rate(peak_tx, unit)),
                    theme::ACCENT_AMBER,
                    false,
                ))
                .child(summary_stat_card(
                    "Combined Volume",
                    telemetry::format_bytes(combined),
                    "RX + TX Total".to_string(),
                    theme::ACCENT_CYAN,
                    false,
                ))
        };

        let col = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(if compact { px(16.0) } else { px(20.0) })
            .child(controls_bar)
            .child(stats_row)
            .child(panel(
                range_title,
                Some(SharedString::from("Download vs. Upload")),
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_4()
                            .child(legend_dot(theme::ACCENT_EMERALD, "Download".to_string()))
                            .child(legend_dot(theme::ACCENT_AMBER, "Upload".to_string())),
                    )
                    .child(charts::transfer_bar_chart(buckets, 200.0)),
            ))
            .child(panel(
                "Application Data Usage History",
                Some(SharedString::from(if !self.config.track_app_usage {
                    "Tracking Disabled".to_string()
                } else {
                    format!("Top {} apps", history_app_rows.len())
                })),
                if !self.config.track_app_usage {
                    div()
                        .py_3()
                        .text_xs()
                        .text_color(theme::color(theme::TEXT_MUTED))
                        .child("Enable \"Track Per-App Network Usage\" in Settings to record application totals.")
                        .into_any_element()
                } else if history_app_rows.is_empty() {
                    div()
                        .py_3()
                        .text_xs()
                        .text_color(theme::color(theme::TEXT_MUTED))
                        .child("No application network history recorded for this period yet.")
                        .into_any_element()
                } else {
                    app_table_container(
                        false,
                        compact,
                        self.live.app_tracking_mode != AppTrackingMode::ExactActive,
                        history_app_rows,
                    )
                    .into_any_element()
                },
            ))
            .child(panel(
                "Session CPU & Memory Load Trend",
                Some(SharedString::from(format!("{} samples", cpu_trend.len()))),
                div()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_4()
                            .child(legend_dot(
                                theme::ACCENT_CYAN,
                                format!("CPU {:.1}%", self.live.sample.cpu_pct),
                            ))
                            .child(legend_dot(
                                theme::ACCENT_VIOLET,
                                format!("RAM {:.1}%", self.live.sample.mem_pct),
                            )),
                    )
                    .child(charts::dual_percent_chart(cpu_trend, mem_trend, 175.0)),
            ));

        scroll_page("history-scroll", compact, col)
    }

    pub(super) fn render_settings(
        &self,
        viewport_w: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let compact = viewport_w > 0.0 && viewport_w < 1040.0;

        let cfg = &self.config;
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

        let per_row = if compact { 3 } else { 4 };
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
                        .gap_2()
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
                    .gap_2()
                    .children(current_row)
                    .into_any_element(),
            );
        }

        let col = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(if compact { px(16.0) } else { px(20.0) })
            .child(panel(
                "NetFlash App UI Theme",
                Some(SharedString::from(format!(
                    "Dark, OLED Black & Light \u{2022} {}",
                    cfg.dashboard_theme.label()
                ))),
                option_row(
                    compact,
                    "Dashboard Window & Cards Theme",
                    "Switch the entire NetFlash dashboard window between Obsidian Dark, OLED Black, Midnight Slate, and Light modes",
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap_1p5()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .child(segmented_option(
                                    "dash-theme-obsidian",
                                    DashboardTheme::ObsidianDark.label(),
                                    cfg.dashboard_theme == DashboardTheme::ObsidianDark,
                                    cx,
                                    |this, cx| {
                                        let mut next = this.config.clone();
                                        next.dashboard_theme = DashboardTheme::ObsidianDark;
                                        this.apply_config_change(next, cx);
                                    },
                                ))
                                .child(segmented_option(
                                    "dash-theme-oled",
                                    DashboardTheme::OledBlack.label(),
                                    cfg.dashboard_theme == DashboardTheme::OledBlack,
                                    cx,
                                    |this, cx| {
                                        let mut next = this.config.clone();
                                        next.dashboard_theme = DashboardTheme::OledBlack;
                                        this.apply_config_change(next, cx);
                                    },
                                ))
                                .child(segmented_option(
                                    "dash-theme-midnight",
                                    DashboardTheme::MidnightSlate.label(),
                                    cfg.dashboard_theme == DashboardTheme::MidnightSlate,
                                    cx,
                                    |this, cx| {
                                        let mut next = this.config.clone();
                                        next.dashboard_theme = DashboardTheme::MidnightSlate;
                                        this.apply_config_change(next, cx);
                                    },
                                )),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_1p5()
                                .child(segmented_option(
                                    "dash-theme-daylight",
                                    DashboardTheme::DaylightLight.label(),
                                    cfg.dashboard_theme == DashboardTheme::DaylightLight,
                                    cx,
                                    |this, cx| {
                                        let mut next = this.config.clone();
                                        next.dashboard_theme = DashboardTheme::DaylightLight;
                                        this.apply_config_change(next, cx);
                                    },
                                ))
                                .child(segmented_option(
                                    "dash-theme-paper",
                                    DashboardTheme::PaperWarm.label(),
                                    cfg.dashboard_theme == DashboardTheme::PaperWarm,
                                    cx,
                                    |this, cx| {
                                        let mut next = this.config.clone();
                                        next.dashboard_theme = DashboardTheme::PaperWarm;
                                        this.apply_config_change(next, cx);
                                    },
                                )),
                        ),
                ),
            ))
            .child(panel(
                "Taskbar Speed Widget",
                Some(SharedString::from("Live-synced via Named Pipe")),
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(render_taskbar_pill_preview(cfg, &self.live.sample))
                    .child(toggle_setting_row(
                        "set-show-widget",
                        "Show Taskbar Speed Widget",
                        "Display the native DPI-aware overlay next to the Windows system tray",
                        cfg.show_taskbar_widget,
                        cx,
                        |this, cx| {
                            let mut next = this.config.clone();
                            next.show_taskbar_widget = !next.show_taskbar_widget;
                            this.apply_config_change(next, cx);
                        },
                    ))
                    .child(toggle_setting_row(
                        "set-show-net",
                        "Show Network Speed",
                        "Include real-time upload and download throughput in the taskbar pill",
                        cfg.show_network,
                        cx,
                        |this, cx| {
                            let mut next = this.config.clone();
                            next.show_network = !next.show_network;
                            this.apply_config_change(next, cx);
                        },
                    ))
                    .child(toggle_setting_row(
                        "set-show-cpu",
                        "Show CPU % in Taskbar",
                        "Append processor utilization segment beside network speed",
                        cfg.show_cpu,
                        cx,
                        |this, cx| {
                            let mut next = this.config.clone();
                            next.show_cpu = !next.show_cpu;
                            this.apply_config_change(next, cx);
                        },
                    ))
                    .child(toggle_setting_row(
                        "set-show-ram",
                        "Show RAM % in Taskbar",
                        "Append physical memory utilization segment beside network speed",
                        cfg.show_ram,
                        cx,
                        |this, cx| {
                            let mut next = this.config.clone();
                            next.show_ram = !next.show_ram;
                            this.apply_config_change(next, cx);
                        },
                    ))
                    .child(toggle_setting_row(
                        "set-hover-flyout",
                        "Show Taskbar Hover Summary Flyout",
                        "Show today totals, CPU/RAM vitals, and top network apps on hover (0 MB when closed)",
                        cfg.show_hover_flyout,
                        cx,
                        |this, cx| {
                            let mut next = this.config.clone();
                            next.show_hover_flyout = !next.show_hover_flyout;
                            this.apply_config_change(next, cx);
                        },
                    ))
                    .child(toggle_setting_row(
                        "set-autohide",
                        "Auto-Hide in Fullscreen Apps",
                        "Hide the taskbar overlay automatically during fullscreen games or video",
                        cfg.auto_hide_fullscreen,
                        cx,
                        |this, cx| {
                            let mut next = this.config.clone();
                            next.auto_hide_fullscreen = !next.auto_hide_fullscreen;
                            this.apply_config_change(next, cx);
                        },
                    ))
                    .child(option_row(
                        compact,
                        "Speed Row Order",
                        "Place Upload above Download or Download above Upload",
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(segmented_option(
                                "order-up-top",
                                "\u{2191} Upload Top",
                                cfg.speed_order == SpeedRowOrder::UploadTop,
                                cx,
                                |this, cx| {
                                    let mut next = this.config.clone();
                                    next.speed_order = SpeedRowOrder::UploadTop;
                                    this.apply_config_change(next, cx);
                                },
                            ))
                            .child(segmented_option(
                                "order-down-top",
                                "\u{2193} Download Top",
                                cfg.speed_order == SpeedRowOrder::DownloadTop,
                                cx,
                                |this, cx| {
                                    let mut next = this.config.clone();
                                    next.speed_order = SpeedRowOrder::DownloadTop;
                                    this.apply_config_change(next, cx);
                                },
                            )),
                    ))
                    .child(option_row(
                        compact,
                        "Taskbar & Hover Summary Theme",
                        "Choose the color theme for both the taskbar speed pill and hover summary flyout",
                        div()
                            .flex()
                            .flex_col()
                            .items_start()
                            .gap_1p5()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1p5()
                                    .child(segmented_option(
                                        "style-mono",
                                        WidgetColorStyle::CleanMonochrome.label(),
                                        cfg.color_style == WidgetColorStyle::CleanMonochrome,
                                        cx,
                                        |this, cx| {
                                            let mut next = this.config.clone();
                                            next.color_style = WidgetColorStyle::CleanMonochrome;
                                            this.apply_config_change(next, cx);
                                        },
                                    ))
                                    .child(segmented_option(
                                        "style-accent",
                                        WidgetColorStyle::SubtleAccent.label(),
                                        cfg.color_style == WidgetColorStyle::SubtleAccent,
                                        cx,
                                        |this, cx| {
                                            let mut next = this.config.clone();
                                            next.color_style = WidgetColorStyle::SubtleAccent;
                                            this.apply_config_change(next, cx);
                                        },
                                    ))
                                    .child(segmented_option(
                                        "style-oled",
                                        WidgetColorStyle::OledBlack.label(),
                                        cfg.color_style == WidgetColorStyle::OledBlack,
                                        cx,
                                        |this, cx| {
                                            let mut next = this.config.clone();
                                            next.color_style = WidgetColorStyle::OledBlack;
                                            this.apply_config_change(next, cx);
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1p5()
                                    .child(segmented_option(
                                        "style-ocean",
                                        WidgetColorStyle::OceanBreeze.label(),
                                        cfg.color_style == WidgetColorStyle::OceanBreeze,
                                        cx,
                                        |this, cx| {
                                            let mut next = this.config.clone();
                                            next.color_style = WidgetColorStyle::OceanBreeze;
                                            this.apply_config_change(next, cx);
                                        },
                                    ))
                                    .child(segmented_option(
                                        "style-frosted",
                                        WidgetColorStyle::FrostedLight.label(),
                                        cfg.color_style == WidgetColorStyle::FrostedLight,
                                        cx,
                                        |this, cx| {
                                            let mut next = this.config.clone();
                                            next.color_style = WidgetColorStyle::FrostedLight;
                                            this.apply_config_change(next, cx);
                                        },
                                    )),
                            ),
                    ))
                    .child(option_row(
                        compact,
                        "Layout Mode",
                        "Arrange network and resource metrics across one or two rows",
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(segmented_option(
                                "layout-two",
                                "Compact Two-Line",
                                cfg.layout == WidgetLayout::CompactTwoLine,
                                cx,
                                |this, cx| {
                                    let mut next = this.config.clone();
                                    next.layout = WidgetLayout::CompactTwoLine;
                                    this.apply_config_change(next, cx);
                                },
                            ))
                            .child(segmented_option(
                                "layout-one",
                                "Single-Line",
                                cfg.layout == WidgetLayout::SingleLine,
                                cx,
                                |this, cx| {
                                    let mut next = this.config.clone();
                                    next.layout = WidgetLayout::SingleLine;
                                    this.apply_config_change(next, cx);
                                },
                            )),
                    ))
                    .child(option_row(
                        compact,
                        "Font Family",
                        "Select Windows UI sans-serif, compact variable, or monospace digits",
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(font_family_btn(
                                "ff-segoe",
                                TaskbarFont::SegoeUi,
                                cfg.font_family,
                                cx,
                            ))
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
                    ))
                    .child(option_row(
                        compact,
                        "Font Weight",
                        "Control stroke thickness in the taskbar pill (Regular recommended)",
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(font_weight_btn(
                                "fw-light",
                                TaskbarFontWeight::Light,
                                cfg.font_weight,
                                cx,
                            ))
                            .child(font_weight_btn(
                                "fw-regular",
                                TaskbarFontWeight::Regular,
                                cfg.font_weight,
                                cx,
                            ))
                            .child(font_weight_btn(
                                "fw-medium",
                                TaskbarFontWeight::Medium,
                                cfg.font_weight,
                                cx,
                            ))
                            .child(font_weight_btn(
                                "fw-semi",
                                TaskbarFontWeight::Semibold,
                                cfg.font_weight,
                                cx,
                            ))
                            .child(font_weight_btn(
                                "fw-bold",
                                TaskbarFontWeight::Bold,
                                cfg.font_weight,
                                cx,
                            )),
                    ))
                    .child(option_row(
                        compact,
                        "Font Size",
                        "Base font height scaled automatically by monitor DPI",
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(font_size_btn("fs-10", 10, cfg.font_size_px, cx))
                            .child(font_size_btn("fs-11", 11, cfg.font_size_px, cx))
                            .child(font_size_btn("fs-12", 12, cfg.font_size_px, cx))
                            .child(font_size_btn("fs-13", 13, cfg.font_size_px, cx))
                            .child(font_size_btn("fs-14", 14, cfg.font_size_px, cx)),
                    ))
                    .child(option_row(
                        compact,
                        "Speed Unit Format",
                        "Choose bytes per second or bits per second scaling",
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(segmented_option(
                                "unit-bytes",
                                "B/s \u{2013} GB/s",
                                cfg.rate_unit == RateUnit::BytesPerSec,
                                cx,
                                |this, cx| {
                                    let mut next = this.config.clone();
                                    next.rate_unit = RateUnit::BytesPerSec;
                                    this.apply_config_change(next, cx);
                                },
                            ))
                            .child(segmented_option(
                                "unit-bits",
                                "bps \u{2013} Gbps",
                                cfg.rate_unit == RateUnit::BitsPerSec,
                                cx,
                                |this, cx| {
                                    let mut next = this.config.clone();
                                    next.rate_unit = RateUnit::BitsPerSec;
                                    this.apply_config_change(next, cx);
                                },
                            )),
                    ))
                    .child(option_row(
                        compact,
                        "Background Opacity",
                        "Adjust frosted pill surface translucency on the Windows taskbar",
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(opacity_btn("op-0", 0, cfg.background_opacity, cx))
                            .child(opacity_btn("op-35", 35, cfg.background_opacity, cx))
                            .child(opacity_btn("op-65", 65, cfg.background_opacity, cx))
                            .child(opacity_btn("op-82", 82, cfg.background_opacity, cx))
                            .child(opacity_btn("op-100", 100, cfg.background_opacity, cx)),
                    )),
            ))
            .child(panel(
                "Per-App Tracking & Data Budget",
                Some(SharedString::from("Disable to eliminate socket polling")),
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(toggle_setting_row(
                        "set-track-apps",
                        "Track Per-App Network Usage",
                        "Attributes traffic across active applications for History and Hover Flyout (turn off for minimum CPU/RAM)",
                        cfg.track_app_usage,
                        cx,
                        |this, cx| {
                            let mut next = this.config.clone();
                            next.track_app_usage = !next.track_app_usage;
                            this.apply_config_change(next, cx);
                        },
                    ))
                    .child(exact_tracking_setting_row(
                        cfg.exact_app_tracking,
                        self.live.app_tracking_mode,
                        cx,
                    ))
                    .child(option_row(
                        compact,
                        "Daily Data Usage Budget",
                        "Show a daily progress bar in Overview and the taskbar hover summary",
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(budget_btn("bud-0", 0, cfg.daily_budget_gb, cx))
                            .child(budget_btn("bud-5", 5, cfg.daily_budget_gb, cx))
                            .child(budget_btn("bud-10", 10, cfg.daily_budget_gb, cx))
                            .child(budget_btn("bud-25", 25, cfg.daily_budget_gb, cx))
                            .child(budget_btn("bud-50", 50, cfg.daily_budget_gb, cx)),
                    ))
                    .child(option_row(
                        compact,
                        "Reset Application History",
                        "Clear all stored per-application usage totals in app_history.jsonl",
                        div()
                            .id("reset-app-history-btn")
                            .px_3()
                            .py_1p5()
                            .rounded_lg()
                            .bg(theme::color_alpha(theme::STATUS_CRIT, 26))
                            .border_1()
                            .border_color(theme::color_alpha(theme::STATUS_CRIT, 100))
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(theme::TEXT_PRIMARY))
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::color_alpha(theme::STATUS_CRIT, 45)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.reset_app_history(cx);
                            }))
                            .child("Clear App History"),
                    )),
            ))
            .child(panel(
                "Telemetry & Adapter Selection",
                Some(SharedString::from("Zero-allocation Win32 polling")),
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_3()
                    .child(option_row(
                        compact,
                        "Polling Interval",
                        "Controls both taskbar widget updates and 1-hour ring cadence",
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_1p5()
                            .child(segmented_option(
                                "poll-500",
                                "500ms",
                                cfg.poll_interval_ms == 500,
                                cx,
                                |this, cx| {
                                    let mut next = this.config.clone();
                                    next.poll_interval_ms = 500;
                                    this.apply_config_change(next, cx);
                                },
                            ))
                            .child(segmented_option(
                                "poll-1000",
                                "1s",
                                cfg.poll_interval_ms == 1000,
                                cx,
                                |this, cx| {
                                    let mut next = this.config.clone();
                                    next.poll_interval_ms = 1000;
                                    this.apply_config_change(next, cx);
                                },
                            ))
                            .child(segmented_option(
                                "poll-2000",
                                "2s",
                                cfg.poll_interval_ms == 2000,
                                cx,
                                |this, cx| {
                                    let mut next = this.config.clone();
                                    next.poll_interval_ms = 2000;
                                    this.apply_config_change(next, cx);
                                },
                            )),
                    ))
                    .child(
                        div()
                            .w_full()
                            .flex_shrink_0()
                            .p_3()
                            .rounded_lg()
                            .bg(theme::color(theme::BG_SURFACE))
                            .border_1()
                            .border_color(theme::color(theme::BORDER_SUBTLE))
                            .flex()
                            .flex_col()
                            .gap_2p5()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(theme::color(theme::TEXT_PRIMARY))
                                    .child("Monitored Network Interface"),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .children(nic_rows),
                            ),
                    ),
            ))
            .child(panel(
                "System Startup",
                Some(SharedString::from(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run")),
                toggle_setting_row(
                    "set-startup",
                    "Launch Automatically at Windows Sign-In",
                    "Start the silent NetFlash background service automatically after login",
                    cfg.launch_at_startup,
                    cx,
                    |this, cx| {
                        let mut next = this.config.clone();
                        next.launch_at_startup = !next.launch_at_startup;
                        this.apply_config_change(next, cx);
                    },
                ),
            ))
            .child(self.render_updates_section(compact, cx))
            .child(self.render_remove_section(compact, cx));

        scroll_page("settings-scroll", compact, col)
    }

    fn render_updates_section(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let current_ver = updater::current_semver();
        let busy = matches!(
            self.update_status,
            updater::UpdateStatus::Checking | updater::UpdateStatus::Installing(_)
        ) || self.uninstall_in_progress;

        let (status_label, status_color) = match &self.update_status {
            updater::UpdateStatus::Idle => (
                "Automatic update nagging is off; check manually anytime".to_string(),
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
            updater::UpdateStatus::Available(tag) => (
                format!("Update available: {tag}"),
                theme::ACCENT_CYAN,
            ),
            updater::UpdateStatus::Installing(tag) => (
                format!("Downloading & verifying {tag}..."),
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
                    .rounded_md()
                    .bg(theme::color_alpha(theme::ACCENT_AMBER, 24))
                    .border_1()
                    .border_color(theme::color_alpha(theme::ACCENT_AMBER, 85))
                    .text_xs()
                    .text_color(theme::color(theme::ACCENT_AMBER))
                    .child("Pre-release")
            });

            let action_el = if !rel.is_installable() {
                div()
                    .flex_shrink_0()
                    .px_2p5()
                    .py_1()
                    .rounded_md()
                    .bg(theme::color(theme::BG_ELEVATED))
                    .text_xs()
                    .text_color(theme::color(theme::TEXT_MUTED))
                    .child("Unavailable")
                    .into_any_element()
            } else if is_current {
                div()
                    .flex_shrink_0()
                    .px_2p5()
                    .py_1()
                    .rounded_md()
                    .bg(theme::color_alpha(theme::ACCENT_EMERALD, 26))
                    .border_1()
                    .border_color(theme::color_alpha(theme::ACCENT_EMERALD, 90))
                    .text_xs()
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
                    .rounded_md()
                    .bg(theme::color_alpha(accent, 26))
                    .border_1()
                    .border_color(theme::color_alpha(accent, 100))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::color(theme::TEXT_PRIMARY));
                if !busy {
                    btn = btn
                        .cursor_pointer()
                        .hover(move |s| s.bg(theme::color_alpha(accent, 44)))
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
                    .px_3()
                    .py_2()
                    .border_t_1()
                    .border_color(theme::color(theme::BORDER_SUBTLE))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_3()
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
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::color(theme::TEXT_PRIMARY))
                                    .child(rel.tag_name.clone()),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::color(theme::TEXT_MUTED))
                                    .child(rel.published_date.clone()),
                            )
                            .children(pre_badge),
                    )
                    .child(action_el)
                    .into_any_element(),
            );
        }

        let downgrade_confirm_el = if let Some(ref target) = self.pending_downgrade {
            let target_clone = target.clone();
            Some(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .p_3()
                    .rounded_lg()
                    .bg(theme::color_alpha(theme::ACCENT_AMBER, 20))
                    .border_1()
                    .border_color(theme::color_alpha(theme::ACCENT_AMBER, 100))
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(theme::ACCENT_AMBER))
                            .child(format!("Confirm downgrade to {}?", target.tag_name)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::color(theme::TEXT_SECONDARY))
                            .child("Older versions may ignore newer settings. config.toml will be backed up to config.toml.bak before replacing the executable."),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .id("confirm-downgrade-btn")
                                    .px_3()
                                    .py_1p5()
                                    .rounded_lg()
                                    .bg(theme::color_alpha(theme::ACCENT_AMBER, 38))
                                    .border_1()
                                    .border_color(theme::color_alpha(theme::ACCENT_AMBER, 120))
                                    .text_xs()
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
                                    .rounded_lg()
                                    .bg(theme::color(theme::BG_SURFACE))
                                    .border_1()
                                    .border_color(theme::color(theme::BORDER))
                                    .text_xs()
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
            )
        } else {
            None
        };

        let mut check_btn = div()
            .id("check-updates-btn")
            .px_3()
            .py_1p5()
            .rounded_lg()
            .bg(theme::color_alpha(theme::ACCENT_CYAN, 26))
            .border_1()
            .border_color(theme::color_alpha(theme::ACCENT_CYAN, 100))
            .text_xs()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme::color(theme::TEXT_PRIMARY));
        if !busy {
            check_btn = check_btn
                .cursor_pointer()
                .hover(|s| s.bg(theme::color_alpha(theme::ACCENT_CYAN, 45)))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.check_for_updates_async(true, cx);
                }));
        }
        let check_btn = check_btn.child(if matches!(self.update_status, updater::UpdateStatus::Checking) {
            "Checking..."
        } else {
            "Check for updates"
        });

        let releases_box = if release_rows.is_empty() {
            div()
                .w_full()
                .p_3()
                .rounded_lg()
                .bg(theme::color(theme::BG_SURFACE))
                .border_1()
                .border_color(theme::color(theme::BORDER_SUBTLE))
                .text_xs()
                .text_color(theme::color(theme::TEXT_MUTED))
                .child("No releases loaded yet. Click \"Check for updates\" to list up to 10 recent GitHub versions.")
                .into_any_element()
        } else {
            div()
                .w_full()
                .rounded_lg()
                .bg(theme::color(theme::BG_SURFACE))
                .border_1()
                .border_color(theme::color(theme::BORDER_SUBTLE))
                .overflow_hidden()
                .flex()
                .flex_col()
                .children(release_rows)
                .into_any_element()
        };

        let update_note_el = self.last_update_note.as_ref().map(|note| {
            let partial_warn = note.contains("Could not update");
            let accent = if partial_warn {
                theme::ACCENT_AMBER
            } else {
                theme::ACCENT_EMERALD
            };
            div()
                .w_full()
                .flex_shrink_0()
                .p_3()
                .rounded_lg()
                .bg(theme::color_alpha(accent, 22))
                .border_1()
                .border_color(theme::color_alpha(accent, 95))
                .text_xs()
                .text_color(theme::color(theme::TEXT_PRIMARY))
                .child(note.clone())
                .into_any_element()
        });

        panel(
            "Updates & Versions",
            Some(SharedString::from(format!("Current: v{}", updater::CURRENT_VERSION))),
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap_3()
                .children(update_note_el)
                .child(option_row(
                    compact,
                    "GitHub Releases (Asitha998/NetFlash)",
                    status_label,
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .size_2()
                                .rounded_full()
                                .bg(theme::color(status_color)),
                        )
                        .child(check_btn),
                ))
                .child(toggle_setting_row(
                    "set-show-prereleases",
                    "Show test / pre-release versions",
                    "Include GitHub pre-release builds when listing versions",
                    self.config.show_prerelease_updates,
                    cx,
                    |this, cx| {
                        let mut next = this.config.clone();
                        next.show_prerelease_updates = !next.show_prerelease_updates;
                        this.apply_config_change(next, cx);
                        this.check_for_updates_async(false, cx);
                    },
                ))
                .children(downgrade_confirm_el)
                .child(releases_box),
        )
        .into_any_element()
    }

    fn render_remove_section(&self, compact: bool, cx: &mut Context<Self>) -> AnyElement {
        let mut inner = div()
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .child(option_row(
                compact,
                "Remove NetFlash from This PC",
                "Stop the background daemon, remove startup registration, and delete NetFlash executables",
                div()
                    .id("expand-remove-btn")
                    .px_3()
                    .py_1p5()
                    .rounded_lg()
                    .bg(theme::color_alpha(theme::STATUS_CRIT, 26))
                    .border_1()
                    .border_color(theme::color_alpha(theme::STATUS_CRIT, 100))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::color(theme::TEXT_PRIMARY))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::color_alpha(theme::STATUS_CRIT, 45)))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_uninstall_confirm = !this.show_uninstall_confirm;
                        cx.notify();
                    }))
                    .child("Remove NetFlash..."),
            ));

        if self.show_uninstall_confirm {
            let delete_checked = self.uninstall_delete_data;
            let busy = self.uninstall_in_progress
                || matches!(self.update_status, updater::UpdateStatus::Installing(_));

            let mut confirm_btn = div()
                .id("confirm-remove-btn")
                .px_3()
                .py_1p5()
                .rounded_lg()
                .bg(theme::color_alpha(theme::STATUS_CRIT, 42))
                .border_1()
                .border_color(theme::color_alpha(theme::STATUS_CRIT, 130))
                .text_xs()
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

            let installed_exe = config::installed_exe_path();
            let portable_line = self.portable_origin.as_ref().and_then(|p| {
                (!config::is_same_exe_path(p, &installed_exe)).then(|| {
                    let clean_p = config::strip_verbatim_path(p);
                    let folder = p
                        .parent()
                        .and_then(|d| d.file_name())
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "portable folder".to_string());
                    div()
                        .text_xs()
                        .text_color(theme::color(theme::TEXT_SECONDARY))
                        .child(format!("Portable copy ({folder}): {clean_p}"))
                        .into_any_element()
                })
            });

            inner = inner.child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .p_3p5()
                    .rounded_lg()
                    .bg(theme::color_alpha(theme::STATUS_CRIT, 16))
                    .border_1()
                    .border_color(theme::color_alpha(theme::STATUS_CRIT, 95))
                    .flex()
                    .flex_col()
                    .gap_2p5()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(theme::STATUS_CRIT))
                            .child("Are you sure you want to remove NetFlash?"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::color(theme::TEXT_SECONDARY))
                            .child("Removes Windows Run startup entry, stops the running daemon, and deletes %LOCALAPPDATA%\\NetFlash\\netflash.exe plus the current netflash.exe."),
                    )
                    .children(portable_line)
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
                                    .rounded_sm()
                                    .bg(if delete_checked {
                                        theme::color(theme::STATUS_CRIT)
                                    } else {
                                        theme::color(theme::BG_SURFACE)
                                    })
                                    .border_1()
                                    .border_color(if delete_checked {
                                        theme::color(theme::STATUS_CRIT)
                                    } else {
                                        theme::color(theme::BORDER_HIGHLIGHT)
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::color(theme::TEXT_PRIMARY))
                                    .child(if delete_checked { "\u{2713}" } else { "" }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme::color(theme::TEXT_PRIMARY))
                                    .child("Also delete my history and settings (%APPDATA%\\NetFlash\\)"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(confirm_btn)
                            .child(
                                div()
                                    .id("cancel-remove-btn")
                                    .px_3()
                                    .py_1p5()
                                    .rounded_lg()
                                    .bg(theme::color(theme::BG_SURFACE))
                                    .border_1()
                                    .border_color(theme::color(theme::BORDER))
                                    .text_xs()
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
                    ),
            );
        }

        panel("Remove NetFlash", None, inner).into_any_element()
    }
}

/// Two-layer scroll wrapper so top cards never clip when flex content overflows.
fn scroll_page(id: &'static str, compact: bool, content: impl IntoElement) -> impl IntoElement {
    div()
        .id(id)
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_y_scroll()
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .p(if compact { px(16.0) } else { px(24.0) })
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
            .gap_4()
            .child(a)
            .child(b)
    } else {
        div()
            .w_full()
            .flex_shrink_0()
            .flex()
            .flex_row()
            .gap_5()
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

    let (bg_hex, border_hex, up_col, down_col, cpu_col, ram_col) = match cfg.color_style {
        WidgetColorStyle::CleanMonochrome => (
            0x16191f,
            0x444c5c,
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
        ),
        WidgetColorStyle::OledBlack => (
            0x000000,
            0x2c3444,
            0xfbbf24,
            0x34d399,
            0x38bdf8,
            0xc084fc,
        ),
        WidgetColorStyle::OceanBreeze => (
            0x091b29,
            0x246280,
            0xfde047,
            0x34d399,
            0x67e8f9,
            0xa5f3fc,
        ),
        WidgetColorStyle::FrostedLight => (
            0xf7fafe,
            0xbac6d8,
            0xd97706,
            0x059669,
            0x0284c7,
            0x7c3aed,
        ),
    };

    let bg_alpha = ((cfg.background_opacity as u32 * 235) / 100).clamp(12, 240) as u8;
    let font_px = px(cfg.font_size_px as f32);

    let mut pill = div()
        .px_3()
        .py_1p5()
        .rounded_lg()
        .bg(theme::color_alpha(bg_hex, bg_alpha))
        .border_1()
        .border_color(theme::color_alpha(border_hex, if cfg.background_opacity == 0 { 28 } else { 160 }))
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

    div()
        .w_full()
        .flex_shrink_0()
        .px_4()
        .py_3()
        .rounded_lg()
        .bg(theme::color(theme::BG_BASE))
        .border_1()
        .border_color(theme::color(theme::BORDER_SUBTLE))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            div()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT_SECONDARY))
                        .child("LIVE TASKBAR PREVIEW"),
                )
                .child(
                    div()
                        .text_xs()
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
                .rounded_lg()
                .bg(theme::color(0x0c111b))
                .border_1()
                .border_color(theme::color(theme::BORDER))
                .flex()
                .flex_row()
                .items_center()
                .child(pill),
        )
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
        .rounded_lg()
        .border_1()
        .border_color(if active {
            theme::color(theme::ACCENT_CYAN)
        } else {
            theme::color(theme::BORDER)
        })
        .bg(if active {
            theme::color_alpha(theme::ACCENT_CYAN, 28)
        } else {
            theme::color(theme::BG_PANEL)
        })
        .text_xs()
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
    cx: &mut Context<NetFlashDashboard>,
    on_click: impl Fn(&mut NetFlashDashboard, &mut Context<NetFlashDashboard>) + 'static,
) -> impl IntoElement {
    let bg = if active {
        theme::color_alpha(theme::ACCENT_CYAN, 22)
    } else {
        theme::color_alpha(0x000000, 0)
    };
    let border = if active {
        theme::color_alpha(theme::ACCENT_CYAN, 70)
    } else {
        theme::color_alpha(0x000000, 0)
    };
    let text_col = if active {
        theme::color(theme::TEXT_PRIMARY)
    } else {
        theme::color(theme::TEXT_SECONDARY)
    };

    div()
        .id(id)
        .w_full()
        .px_3()
        .py_2()
        .rounded_lg()
        .bg(bg)
        .border_1()
        .border_color(border)
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .cursor_pointer()
        .hover(|s| s.bg(theme::color(theme::BG_SURFACE)))
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2p5()
                .child(charts::nav_icon(icon_kind, active))
                .child(
                    div()
                        .text_sm()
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
                .px_1p5()
                .py_0p5()
                .rounded_md()
                .bg(theme::color(theme::BG_BASE))
                .border_1()
                .border_color(theme::color(theme::BORDER_SUBTLE))
                .text_xs()
                .text_color(theme::color(theme::TEXT_MUTED))
                .child(shortcut),
        )
}

fn speed_hero_card(
    title: &'static str,
    arrow: &'static str,
    current_speed: String,
    peak_speed: String,
    avg_speed: String,
    accent_hex: u32,
    stacked: bool,
) -> impl IntoElement {
    responsive_card(
        stacked,
        div()
            .flex()
            .flex_col()
            .gap_3()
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
                            .gap_2()
                            .min_w_0()
                            .child(
                                div()
                                    .size_6()
                                    .flex_shrink_0()
                                    .rounded_lg()
                                    .bg(theme::color_alpha(accent_hex, 32))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::color(accent_hex))
                                    .child(arrow),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(theme::color(theme::TEXT_SECONDARY))
                                    .truncate()
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .px_2p5()
                            .py_0p5()
                            .rounded_full()
                            .bg(theme::color_alpha(accent_hex, 24))
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::color(accent_hex))
                            .child(format!("Peak {peak_speed}")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .justify_between()
                    .gap_3()
                    .child(
                        div()
                            .text_2xl()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::color(theme::TEXT_PRIMARY))
                            .child(current_speed),
                    )
                    .child(
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded_md()
                            .bg(theme::color(theme::BG_SURFACE))
                            .border_1()
                            .border_color(theme::color(theme::BORDER_SUBTLE))
                            .text_xs()
                            .text_color(theme::color(theme::TEXT_SECONDARY))
                            .child(format!("Avg {avg_speed}")),
                    ),
            ),
    )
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
            .gap_1p5()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().size_2().rounded_full().bg(theme::color(accent_hex)))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme::color(theme::TEXT_MUTED))
                            .child(title),
                    ),
            )
            .child(
                div()
                    .text_xl()
                    .font_weight(FontWeight::BOLD)
                    .text_color(theme::color(theme::TEXT_PRIMARY))
                    .child(value),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme::color(theme::TEXT_SECONDARY))
                    .child(subtitle),
            ),
    )
}

fn app_table_container(
    show_live_rates: bool,
    compact: bool,
    show_estimate_badge: bool,
    rows: Vec<AnyElement>,
) -> impl IntoElement {
    let header = div()
        .w_full()
        .px_3p5()
        .py_2()
        .bg(theme::color(theme::BG_PANEL))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .text_xs()
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::color(theme::TEXT_MUTED))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child("APPLICATION")
                .children(show_estimate_badge.then(|| {
                    div()
                        .flex_shrink_0()
                        .px_1p5()
                        .py_0p5()
                        .rounded_md()
                        .bg(theme::color_alpha(theme::ACCENT_AMBER, 24))
                        .border_1()
                        .border_color(theme::color_alpha(theme::ACCENT_AMBER, 85))
                        .text_color(theme::color(theme::ACCENT_AMBER))
                        .child("Estimate")
                })),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .children((show_live_rates && !compact).then(|| {
                    div().w(px(138.0)).text_right().child("LIVE RATE")
                }))
                .children((!compact).then(|| div().w(px(82.0)).text_right().child("DOWN")))
                .children((!compact).then(|| div().w(px(82.0)).text_right().child("UP")))
                .child(div().w(px(78.0)).text_right().child("TOTAL")),
        );

    div()
        .w_full()
        .rounded_xl()
        .bg(theme::color(theme::BG_SURFACE))
        .border_1()
        .border_color(theme::color(theme::BORDER_SUBTLE))
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(header)
        .children(rows)
}

fn plain_default_app_icon() -> AnyElement {
    div()
        .size(px(20.0))
        .rounded_sm()
        .bg(theme::color(theme::BG_SURFACE))
        .border_1()
        .border_color(theme::color(theme::BORDER_HIGHLIGHT))
        .flex()
        .flex_col()
        .overflow_hidden()
        .child(
            div()
                .w_full()
                .h(px(5.0))
                .bg(theme::color_alpha(theme::TEXT_MUTED, 90)),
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
                        .bg(theme::color_alpha(theme::TEXT_MUTED, 110)),
                ),
        )
        .into_any_element()
}

fn app_usage_row(
    app: &AppUsageEntry,
    max_total_bytes: u64,
    unit: RateUnit,
    show_live_rates: bool,
    compact: bool,
    icon: Option<Arc<Image>>,
) -> AnyElement {
    let combined = app.total_rx_bytes.saturating_add(app.total_tx_bytes);
    let share_pct = ((combined as f64 / max_total_bytes.max(1) as f64) * 100.0) as f32;
    let icon_content = match icon {
        Some(image) => img(ImageSource::Image(image))
            .size(px(20.0))
            .object_fit(ObjectFit::Contain)
            .into_any_element(),
        None => plain_default_app_icon(),
    };

    div()
        .w_full()
        .flex_shrink_0()
        .px_3p5()
        .py_2p5()
        .border_t_1()
        .border_color(theme::color(theme::BORDER_SUBTLE))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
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
                        .size_7()
                        .flex_shrink_0()
                        .rounded_lg()
                        .bg(theme::color(theme::BG_ELEVATED))
                        .border_1()
                        .border_color(theme::color(theme::BORDER))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon_content),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::MEDIUM)
                                        .text_color(theme::color(theme::TEXT_PRIMARY))
                                        .truncate()
                                        .child(app.name.clone()),
                                )
                                .children((app.active_connections > 0).then(|| {
                                    div()
                                        .px_1p5()
                                        .py_0p5()
                                        .rounded_md()
                                        .bg(theme::color(theme::BG_ELEVATED))
                                        .text_xs()
                                        .text_color(theme::color(theme::TEXT_MUTED))
                                        .child(format!("{}", app.active_connections))
                                })),
                        )
                        .child(charts::usage_bar(
                            share_pct,
                            theme::ACCENT_CYAN,
                            theme::ACCENT_EMERALD,
                            3.0,
                        )),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .gap_3()
                .text_xs()
                .children((show_live_rates && !compact).then(|| {
                    div()
                        .w(px(138.0))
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
                        .w(px(82.0))
                        .text_right()
                        .text_color(theme::color(theme::ACCENT_EMERALD))
                        .child(format!(
                            "\u{2193} {}",
                            telemetry::format_bytes(app.total_rx_bytes)
                        ))
                }))
                .children((!compact).then(|| {
                    div()
                        .w(px(82.0))
                        .text_right()
                        .text_color(theme::color(theme::ACCENT_AMBER))
                        .child(format!(
                            "\u{2191} {}",
                            telemetry::format_bytes(app.total_tx_bytes)
                        ))
                }))
                .child(
                    div()
                        .w(px(78.0))
                        .text_right()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT_PRIMARY))
                        .child(telemetry::format_bytes(combined)),
                ),
        )
        .into_any_element()
}

fn adapter_row(nic: &AdapterSnapshot, unit: RateUnit, compact: bool) -> AnyElement {
    let status_hex = if nic.is_up {
        theme::STATUS_OK
    } else {
        theme::TEXT_MUTED
    };
    let status_text = if nic.is_up { "Connected" } else { "Offline" };
    let kind_text = if nic.is_physical { "Physical" } else { "Virtual" };

    div()
        .w_full()
        .flex_shrink_0()
        .px_3p5()
        .py_3()
        .border_b_1()
        .border_color(theme::color(theme::BORDER_SUBTLE))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(div().size_2().flex_shrink_0().rounded_full().bg(theme::color(status_hex)))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme::color(theme::TEXT_PRIMARY))
                                .truncate()
                                .child(nic.name.clone()),
                        )
                        .child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded_md()
                                .bg(theme::color(theme::BG_ELEVATED))
                                .text_xs()
                                .text_color(theme::color(theme::TEXT_MUTED))
                                .child(kind_text),
                        )
                        .child(
                            div()
                                .px_1p5()
                                .py_0p5()
                                .rounded_full()
                                .bg(theme::color_alpha(status_hex, 24))
                                .text_xs()
                                .text_color(theme::color(status_hex))
                                .child(status_text),
                        ),
                )
                .child(
                    div()
                        .text_xs()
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
                .gap_2()
                .flex_shrink_0()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .children((!compact).then(|| {
                    div()
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .bg(theme::color_alpha(theme::ACCENT_AMBER, 24))
                        .text_color(theme::color(theme::ACCENT_AMBER))
                        .child(format!(
                            "\u{2191} {}",
                            telemetry::format_rate(nic.tx_bps, unit)
                        ))
                }))
                .child(
                    div()
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .bg(theme::color_alpha(theme::ACCENT_EMERALD, 24))
                        .text_color(theme::color(theme::ACCENT_EMERALD))
                        .child(format!(
                            "\u{2193} {}",
                            telemetry::format_rate(nic.rx_bps, unit)
                        )),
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
        .py_1p5()
        .rounded_lg()
        .bg(if active {
            theme::color(theme::BG_ELEVATED)
        } else {
            theme::color_alpha(0x000000, 0)
        })
        .text_xs()
        .font_weight(if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        })
        .text_color(if active {
            theme::color(theme::ACCENT_CYAN)
        } else {
            theme::color(theme::TEXT_SECONDARY)
        })
        .cursor_pointer()
        .hover(|s| s.bg(theme::color(theme::BG_SURFACE)))
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
        .child(label)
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
        .px_3()
        .py_1p5()
        .rounded_lg()
        .border_1()
        .border_color(if active {
            theme::color(theme::ACCENT_CYAN)
        } else {
            theme::color(theme::BORDER)
        })
        .bg(if active {
            theme::color_alpha(theme::ACCENT_CYAN, 28)
        } else {
            theme::color(theme::BG_PANEL)
        })
        .text_xs()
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

fn option_row(
    stacked: bool,
    title: &'static str,
    subtitle: impl Into<SharedString>,
    controls: impl IntoElement,
) -> impl IntoElement {
    let label_block = div()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::color(theme::TEXT_PRIMARY))
                .child(title),
        )
        .child(
            div()
                .text_xs()
                .text_color(theme::color(theme::TEXT_MUTED))
                .child(subtitle.into()),
        );

    if stacked {
        div()
            .w_full()
            .flex_shrink_0()
            .p_3()
            .rounded_lg()
            .bg(theme::color(theme::BG_SURFACE))
            .border_1()
            .border_color(theme::color(theme::BORDER_SUBTLE))
            .flex()
            .flex_col()
            .gap_2p5()
            .child(label_block)
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .child(controls),
            )
    } else {
        div()
            .w_full()
            .flex_shrink_0()
            .p_3()
            .rounded_lg()
            .bg(theme::color(theme::BG_SURFACE))
            .border_1()
            .border_color(theme::color(theme::BORDER_SUBTLE))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_4()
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
        .p_3()
        .rounded_lg()
        .bg(theme::color(theme::BG_SURFACE))
        .border_1()
        .border_color(theme::color(theme::BORDER_SUBTLE))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .cursor_pointer()
        .hover(|s| s.bg(theme::color(theme::BG_ELEVATED)))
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
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::color(theme::TEXT_PRIMARY))
                        .child("Exact per-app tracking (requires administrator permission)"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::color(theme::TEXT_MUTED))
                        .child("Without administrator rights, per-app numbers are estimates while total usage stays exact."),
                ),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .gap_2p5()
                .child(
                    div()
                        .flex_shrink_0()
                        .px_2p5()
                        .py_0p5()
                        .rounded_full()
                        .bg(theme::color_alpha(badge_hex, 26))
                        .border_1()
                        .border_color(theme::color_alpha(badge_hex, 90))
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(badge_hex))
                        .child(badge_text),
                )
                .child({
                    let track = div()
                        .flex_shrink_0()
                        .w(px(44.0))
                        .h(px(24.0))
                        .p_0p5()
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
                            theme::color(theme::BORDER_HIGHLIGHT)
                        })
                        .flex()
                        .flex_row()
                        .items_center();
                    let track = if enabled {
                        track.justify_end()
                    } else {
                        track.justify_start()
                    };
                    track.child(
                        div()
                            .size_4()
                            .rounded_full()
                            .bg(theme::color(theme::TEXT_PRIMARY)),
                    )
                }),
        )
}

fn toggle_setting_row(
    id: &'static str,
    title: &'static str,
    subtitle: &'static str,
    enabled: bool,
    cx: &mut Context<NetFlashDashboard>,
    on_click: impl Fn(&mut NetFlashDashboard, &mut Context<NetFlashDashboard>) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .w_full()
        .flex_shrink_0()
        .p_3()
        .rounded_lg()
        .bg(theme::color(theme::BG_SURFACE))
        .border_1()
        .border_color(theme::color(theme::BORDER_SUBTLE))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_4()
        .cursor_pointer()
        .hover(|s| s.bg(theme::color(theme::BG_ELEVATED)))
        .on_click(cx.listener(move |this, _, _, cx| on_click(this, cx)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(theme::color(theme::TEXT_PRIMARY))
                        .child(title),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::color(theme::TEXT_MUTED))
                        .child(subtitle),
                ),
        )
        .child({
            let track = div()
                .flex_shrink_0()
                .w(px(44.0))
                .h(px(24.0))
                .p_0p5()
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
                    theme::color(theme::BORDER_HIGHLIGHT)
                })
                .flex()
                .flex_row()
                .items_center();
            let track = if enabled {
                track.justify_end()
            } else {
                track.justify_start()
            };
            track.child(
                div()
                    .size_4()
                    .rounded_full()
                    .bg(theme::color(theme::TEXT_PRIMARY)),
            )
        })
}

fn responsive_card(stacked: bool, body: impl IntoElement) -> impl IntoElement {
    let base = div()
        .overflow_hidden()
        .p_4()
        .rounded_xl()
        .bg(theme::panel_gradient())
        .border_1()
        .border_color(theme::color(theme::BORDER))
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

fn panel(
    title: impl Into<SharedString>,
    right_meta: Option<SharedString>,
    body: impl IntoElement,
) -> impl IntoElement {
    let mut header = div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::color(theme::TEXT_PRIMARY))
                .child(title.into()),
        );

    if let Some(meta) = right_meta {
        header = header.child(
            div()
                .flex_shrink_0()
                .px_2p5()
                .py_0p5()
                .rounded_full()
                .bg(theme::color(theme::BG_SURFACE))
                .border_1()
                .border_color(theme::color(theme::BORDER_SUBTLE))
                .text_xs()
                .text_color(theme::color(theme::TEXT_SECONDARY))
                .truncate()
                .child(meta),
        );
    }

    div()
        .w_full()
        .flex_shrink_0()
        .overflow_hidden()
        .p_4()
        .rounded_xl()
        .bg(theme::panel_gradient())
        .border_1()
        .border_color(theme::color(theme::BORDER))
        .shadow(theme::card_shadow())
        .child(
            div()
                .w_full()
                .flex()
                .flex_col()
                .gap_3()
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
        .border_color(theme::color(theme::BORDER))
        .flex()
        .flex_row()
        .items_center()
        .gap_1p5()
        .text_xs()
        .child(div().size_2().rounded_full().bg(theme::color(dot_hex)))
        .child(
            div()
                .text_color(theme::color(theme::TEXT_MUTED))
                .child(label),
        )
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
        .text_xs()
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
        .text_xs()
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
        .text_xs()
        .text_color(theme::color(theme::TEXT_SECONDARY))
        .child(div().size_2().rounded_full().bg(theme::color(hex)))
        .child(label)
}
