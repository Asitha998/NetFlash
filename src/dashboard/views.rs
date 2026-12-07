use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};

use crate::app_tracker::AppUsageEntry;
use crate::config::{AppConfig, RateUnit, WidgetColorStyle, WidgetLayout};
use crate::dashboard::{DashboardTab, NetFlashDashboard, charts, theme};
use crate::ipc::HistoryRange;
use crate::telemetry::{self, AdapterSnapshot};

impl NetFlashDashboard {
    pub(super) fn render_sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let status_hex = if self.connected_to_daemon {
            theme::STATUS_OK
        } else {
            theme::STATUS_WARN
        };
        let status_label = if self.connected_to_daemon {
            "DAEMON LIVE"
        } else {
            "STANDALONE"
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

        let mut active_pills = Vec::new();
        if self.config.show_network {
            active_pills.push("Net");
        }
        if self.config.show_cpu {
            active_pills.push("CPU");
        }
        if self.config.show_ram {
            active_pills.push("RAM");
        }
        let pills_text = if active_pills.is_empty() {
            "None".to_string()
        } else {
            active_pills.join(" + ")
        };

        div()
            .w(px(230.0))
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
                            .child(
                                div()
                                    .size_9()
                                    .rounded_xl()
                                    .bg(theme::color(theme::BG_ELEVATED))
                                    .border_1()
                                    .border_color(theme::color(theme::BORDER_HIGHLIGHT))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(theme::color(theme::TEXT_PRIMARY))
                                    .child("NF"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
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
                                "Overview",
                                "1",
                                self.active_tab == DashboardTab::Overview,
                                cx,
                                |this, cx| this.switch_tab(DashboardTab::Overview, cx),
                            ))
                            .child(sidebar_nav_item(
                                "nav-history",
                                "History",
                                "2",
                                self.active_tab == DashboardTab::History,
                                cx,
                                |this, cx| this.switch_tab(DashboardTab::History, cx),
                            ))
                            .child(sidebar_nav_item(
                                "nav-settings",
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
                            .gap_2p5()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(theme::color(theme::TEXT_MUTED))
                                            .child("DAEMON LINK"),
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
                    .child(spec_row("Metrics", pills_text))
                    .child(spec_row(
                        "Style",
                        match self.config.color_style {
                            WidgetColorStyle::CleanMonochrome => "Monochrome",
                            WidgetColorStyle::SubtleAccent => "Accents",
                        }
                        .to_string(),
                    )),
            )
    }

    pub(super) fn render_top_bar(&self) -> impl IntoElement {
        let (title, subtitle) = match self.active_tab {
            DashboardTab::Overview => (
                "Overview",
                "Real-time network throughput, CPU, physical memory, and active applications",
            ),
            DashboardTab::History => (
                "History",
                "Hourly, 7-day, and 30-day network volume alongside per-application data usage",
            ),
            DashboardTab::Settings => (
                "Settings",
                "Live-synced taskbar style, hover summary flyout, app tracking, and startup",
            ),
        };

        let sample = &self.live.sample;
        let unit = self.config.rate_unit;
        let cpu_hex = theme::usage_hex(sample.cpu_pct, theme::ACCENT_CYAN);
        let mem_hex = theme::usage_hex(sample.mem_pct, theme::ACCENT_VIOLET);

        div()
            .w_full()
            .h(px(64.0))
            .flex_shrink_0()
            .px_6()
            .bg(theme::color(theme::BG_SIDEBAR))
            .border_b_1()
            .border_color(theme::color(theme::BORDER))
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
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::BOLD)
                            .text_color(theme::color(theme::TEXT_PRIMARY))
                            .child(title),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme::color(theme::TEXT_MUTED))
                            .truncate()
                            .child(subtitle),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .flex_shrink_0()
                    .child(vital_chip(
                        theme::ACCENT_EMERALD,
                        "DOWN",
                        telemetry::format_rate(sample.rx_bps, unit),
                    ))
                    .child(vital_chip(
                        theme::ACCENT_AMBER,
                        "UP",
                        telemetry::format_rate(sample.tx_bps, unit),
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

    pub(super) fn render_overview(&self) -> impl IntoElement {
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
            live_app_rows.push(app_usage_row(app, max_app_bytes, unit, true));
        }

        let mut adapter_rows: Vec<AnyElement> = Vec::with_capacity(adapters.len());
        for nic in adapters {
            adapter_rows.push(adapter_row(nic, unit));
        }

        let app_mode_badge = if !self.config.track_app_usage {
            "Disabled in Settings"
        } else if self.live.exact_app_counters {
            "Exact TCP EStats + Socket I/O"
        } else {
            "Socket + I/O Attribution"
        };

        let mut root = div()
            .id("overview-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_6()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .gap_5()
                    .child(speed_hero_card(
                        "Download Throughput",
                        "\u{2193}",
                        telemetry::format_rate(sample.rx_bps, unit),
                        telemetry::format_rate(stats.peak_rx_bps, unit),
                        telemetry::format_rate(stats.avg_rx_bps, unit),
                        theme::ACCENT_EMERALD,
                    ))
                    .child(speed_hero_card(
                        "Upload Throughput",
                        "\u{2191}",
                        telemetry::format_rate(sample.tx_bps, unit),
                        telemetry::format_rate(stats.peak_tx_bps, unit),
                        telemetry::format_rate(stats.avg_tx_bps, unit),
                        theme::ACCENT_AMBER,
                    )),
            );

        if budget_gb > 0 {
            let budget_bytes = (budget_gb as u64) * 1024 * 1024 * 1024;
            let pct = ((today_total as f64 / budget_bytes.max(1) as f64) * 100.0) as f32;
            root = root.child(panel(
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
                                "Today \u{2193} {}  \u{2022}  \u{2191} {}",
                                telemetry::format_bytes(self.live.today_rx_bytes),
                                telemetry::format_bytes(self.live.today_tx_bytes)
                            ))
                            .child(format!(
                                "Remaining {}",
                                telemetry::format_bytes(budget_bytes.saturating_sub(today_total))
                            )),
                    ),
            ));
        }

        root.child(panel(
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
        .child(
            div()
                .w_full()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .gap_5()
                .child(row_card(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_5()
                        .child(charts::radial_gauge(
                            sample.cpu_pct,
                            "CPU",
                            theme::ACCENT_CYAN,
                            theme::ACCENT_INDIGO,
                            108.0,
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
                ))
                .child(row_card(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_5()
                        .child(charts::radial_gauge(
                            sample.mem_pct,
                            "RAM",
                            theme::ACCENT_VIOLET,
                            theme::ACCENT_PINK,
                            108.0,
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
                )),
        )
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
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(live_app_rows)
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
                    .flex()
                    .flex_col()
                    .gap_2()
                    .children(adapter_rows)
                    .into_any_element()
            },
        ))
    }

    pub(super) fn render_history(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
            history_app_rows.push(app_usage_row(app, max_app_total, unit, false));
        }

        let range_title = match range {
            HistoryRange::LastHour => "Last Hour Throughput (1s Ring)",
            HistoryRange::TodayHourly => "Today Hourly Data Transfer",
            HistoryRange::Last7Days => "Last 7 Days Data Transfer",
            HistoryRange::Last30Days => "Last 30 Days Data Transfer",
        };

        div()
            .id("history-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_6()
            .flex()
            .flex_col()
            .gap_5()
            .child(
                div()
                    .w_full()
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .p_1()
                            .rounded_xl()
                            .bg(theme::color(theme::BG_PANEL))
                            .border_1()
                            .border_color(theme::color(theme::BORDER))
                            .flex()
                            .flex_row()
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
                    ),
            )
            .child(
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
                    ))
                    .child(summary_stat_card(
                        "Uploaded",
                        telemetry::format_bytes(total_tx),
                        format!("Peak {}", telemetry::format_rate(peak_tx, unit)),
                        theme::ACCENT_AMBER,
                    ))
                    .child(summary_stat_card(
                        "Combined Volume",
                        telemetry::format_bytes(combined),
                        "RX + TX Total".to_string(),
                        theme::ACCENT_CYAN,
                    )),
            )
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
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .children(history_app_rows)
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
            ))
    }

    pub(super) fn render_settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let cfg = &self.config;
        let adapters = &self.live.adapters;
        let mut adapter_chips: Vec<AnyElement> = Vec::with_capacity(adapters.len());
        for (idx, nic) in adapters.iter().enumerate() {
            let nic_name = nic.name.clone();
            let is_selected = cfg
                .selected_adapter
                .as_deref()
                .is_some_and(|s| s.eq_ignore_ascii_case(&nic_name));
            adapter_chips.push(adapter_select_chip(idx, nic_name, is_selected, cx));
        }

        div()
            .id("settings-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_6()
            .flex()
            .flex_col()
            .gap_5()
            .child(panel(
                "Taskbar Speed Widget",
                Some(SharedString::from("Changes sync live via Named Pipe")),
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap_3()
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
                        "Include real-time download and upload throughput in the taskbar pill",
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
                        "Color Theme",
                        "Choose clean monochrome Windows 11 styling or subtle pastel accents",
                        div()
                            .flex()
                            .flex_row()
                            .gap_1p5()
                            .child(segmented_option(
                                "style-mono",
                                "Clean Monochrome",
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
                                "Subtle Accents",
                                cfg.color_style == WidgetColorStyle::SubtleAccent,
                                cx,
                                |this, cx| {
                                    let mut next = this.config.clone();
                                    next.color_style = WidgetColorStyle::SubtleAccent;
                                    this.apply_config_change(next, cx);
                                },
                            )),
                    ))
                    .child(option_row(
                        "Layout Mode",
                        "Arrange network and resource metrics across one or two rows",
                        div()
                            .flex()
                            .flex_row()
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
                        "Speed Unit Format",
                        "Choose bytes per second or bits per second scaling",
                        div()
                            .flex()
                            .flex_row()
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
                        "Font Size",
                        "Base font height scaled by monitor DPI",
                        div()
                            .flex()
                            .flex_row()
                            .gap_1p5()
                            .child(font_size_btn("fs-11", 11, cfg.font_size_px, cx))
                            .child(font_size_btn("fs-12", 12, cfg.font_size_px, cx))
                            .child(font_size_btn("fs-13", 13, cfg.font_size_px, cx))
                            .child(font_size_btn("fs-14", 14, cfg.font_size_px, cx)),
                    ))
                    .child(option_row(
                        "Background Opacity",
                        "Adjust frosted pill surface translucency on the Windows taskbar",
                        div()
                            .flex()
                            .flex_row()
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
                    .child(option_row(
                        "Daily Data Usage Budget",
                        "Show a daily progress bar in Overview and the taskbar hover summary",
                        div()
                            .flex()
                            .flex_row()
                            .gap_1p5()
                            .child(budget_btn("bud-0", 0, cfg.daily_budget_gb, cx))
                            .child(budget_btn("bud-5", 5, cfg.daily_budget_gb, cx))
                            .child(budget_btn("bud-10", 10, cfg.daily_budget_gb, cx))
                            .child(budget_btn("bud-25", 25, cfg.daily_budget_gb, cx))
                            .child(budget_btn("bud-50", 50, cfg.daily_budget_gb, cx)),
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
                        "Polling Interval",
                        "Controls both taskbar widget updates and 1-hour ring cadence",
                        div()
                            .flex()
                            .flex_row()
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
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .gap_2()
                                    .child(segmented_option(
                                        "nic-auto",
                                        "Auto Physical",
                                        cfg.selected_adapter.is_none(),
                                        cx,
                                        |this, cx| {
                                            let mut next = this.config.clone();
                                            next.selected_adapter = None;
                                            this.apply_config_change(next, cx);
                                        },
                                    ))
                                    .children(adapter_chips),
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
    }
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
    label: &'static str,
    shortcut: &'static str,
    active: bool,
    cx: &mut Context<NetFlashDashboard>,
    on_click: impl Fn(&mut NetFlashDashboard, &mut Context<NetFlashDashboard>) + 'static,
) -> impl IntoElement {
    let bg = if active {
        theme::color_alpha(theme::ACCENT_CYAN, 24)
    } else {
        theme::color_alpha(0x000000, 0)
    };
    let border = if active {
        theme::color_alpha(theme::ACCENT_CYAN, 75)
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
                .child(
                    div()
                        .w(px(3.0))
                        .h_4()
                        .rounded_full()
                        .bg(if active {
                            theme::color(theme::ACCENT_CYAN)
                        } else {
                            theme::color_alpha(0x000000, 0)
                        }),
                )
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
) -> impl IntoElement {
    row_card(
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
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .size_6()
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
                                    .child(title),
                            ),
                    )
                    .child(
                        div()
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
) -> impl IntoElement {
    row_card(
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

fn app_usage_row(
    app: &AppUsageEntry,
    max_total_bytes: u64,
    unit: RateUnit,
    show_live_rates: bool,
) -> AnyElement {
    let combined = app.total_rx_bytes.saturating_add(app.total_tx_bytes);
    let share_pct = ((combined as f64 / max_total_bytes.max(1) as f64) * 100.0) as f32;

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
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap_1p5()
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
                                .child(format!("{} conn", app.active_connections))
                        })),
                )
                .child(charts::usage_bar(
                    share_pct,
                    theme::ACCENT_CYAN,
                    theme::ACCENT_EMERALD,
                    4.0,
                )),
        )
        .child(
            div()
                .flex_shrink_0()
                .flex()
                .flex_row()
                .items_center()
                .gap_2p5()
                .text_xs()
                .children(show_live_rates.then(|| {
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(theme::color(theme::BG_ELEVATED))
                        .text_color(theme::color(theme::TEXT_PRIMARY))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!(
                            "\u{2193} {}  \u{2191} {}",
                            telemetry::format_rate(app.rx_bps, unit),
                            telemetry::format_rate(app.tx_bps, unit)
                        ))
                }))
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(theme::color_alpha(theme::ACCENT_EMERALD, 20))
                        .text_color(theme::color(theme::ACCENT_EMERALD))
                        .child(format!(
                            "\u{2193} {}",
                            telemetry::format_bytes(app.total_rx_bytes)
                        )),
                )
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(theme::color_alpha(theme::ACCENT_AMBER, 20))
                        .text_color(theme::color(theme::ACCENT_AMBER))
                        .child(format!(
                            "\u{2191} {}",
                            telemetry::format_bytes(app.total_tx_bytes)
                        )),
                )
                .child(
                    div()
                        .min_w(px(70.0))
                        .text_right()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::color(theme::TEXT_PRIMARY))
                        .child(telemetry::format_bytes(combined)),
                ),
        )
        .into_any_element()
}

fn adapter_row(nic: &AdapterSnapshot, unit: RateUnit) -> AnyElement {
    let status_hex = if nic.is_up {
        theme::STATUS_OK
    } else {
        theme::TEXT_MUTED
    };
    let status_text = if nic.is_up { "Connected" } else { "Disconnected" };
    let kind_text = if nic.is_physical { "Physical" } else { "Virtual" };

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
                                .bg(theme::color_alpha(status_hex, 26))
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
                .gap_2p5()
                .flex_shrink_0()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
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
                )
                .child(
                    div()
                        .px_2p5()
                        .py_1()
                        .rounded_md()
                        .bg(theme::color_alpha(theme::ACCENT_AMBER, 24))
                        .text_color(theme::color(theme::ACCENT_AMBER))
                        .child(format!(
                            "\u{2191} {}",
                            telemetry::format_rate(nic.tx_bps, unit)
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
    title: &'static str,
    subtitle: &'static str,
    controls: impl IntoElement,
) -> impl IntoElement {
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
        .child(div().flex_shrink_0().child(controls))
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

fn row_card(body: impl IntoElement) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .p_4()
        .rounded_xl()
        .bg(theme::panel_gradient())
        .border_1()
        .border_color(theme::color(theme::BORDER))
        .shadow(theme::card_shadow())
        .child(body)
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
        .px_3()
        .py_1p5()
        .rounded_full()
        .bg(theme::color(theme::BG_PANEL))
        .border_1()
        .border_color(theme::color(theme::BORDER))
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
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
