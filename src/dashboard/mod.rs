mod app_icons;
mod charts;
mod theme;
mod updater;
mod views;

use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{
    App, Application, Bounds, Context, FocusHandle, Focusable, KeyDownEvent, SharedString,
    TitlebarOptions, Window, WindowBounds, WindowOptions, div, prelude::*, px, size,
};

use crate::app_tracker::{self, AppTrackingMode, PersistentAppHistory};
use crate::config::{self, AppConfig};
use crate::ipc::{
    self, HistoryPayload, HistoryRange, IpcRequest, IpcResponse, LiveSnapshot,
};
use crate::telemetry::{
    PersistentHistory, RING_CAPACITY, TelemetryCollector, aggregate_last_hour_buckets,
    current_unix_secs,
};

#[derive(Clone, Copy, Debug, Default)]
pub struct DashboardLaunchOptions {
    pub open_settings: bool,
    pub expand_uninstall: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DashboardTab {
    Overview,
    History,
    Settings,
}

/// Root GPUI dashboard entity connected to the NetFlash background daemon via Named Pipe.
pub struct NetFlashDashboard {
    pub(super) active_tab: DashboardTab,
    pub(super) history_range: HistoryRange,
    pub(super) live: LiveSnapshot,
    pub(super) history: Option<HistoryPayload>,
    pub(super) config: AppConfig,
    pub(super) connected_to_daemon: bool,
    pub(super) status_message: Option<(SharedString, bool)>,
    pub(super) focus_handle: FocusHandle,
    pub(super) icon_cache: app_icons::AppIconCache,
    pub(super) update_status: updater::UpdateStatus,
    pub(super) releases: Vec<updater::ReleaseInfo>,
    pub(super) pending_downgrade: Option<updater::ReleaseInfo>,
    pub(super) last_update_note: Option<String>,
    pub(super) portable_origin: Option<PathBuf>,
    pub(super) show_uninstall_confirm: bool,
    pub(super) uninstall_delete_data: bool,
    pub(super) uninstall_in_progress: bool,
    fallback_collector: Arc<Mutex<TelemetryCollector>>,
    tick_count: u64,
}

impl Focusable for NetFlashDashboard {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl NetFlashDashboard {
    pub fn new(options: DashboardLaunchOptions, cx: &mut Context<Self>) -> Self {
        let mut fallback = TelemetryCollector::new();
        let initial_cfg = AppConfig::load();

        let (live, connected) = match ipc::send_request(&IpcRequest::GetLiveSnapshot) {
            Ok(IpcResponse::Live(snapshot)) => (snapshot, true),
            _ => {
                let sample = fallback.poll(initial_cfg.selected_adapter.as_deref());
                let hist = PersistentHistory::load_from_path(&config::history_path());
                let (today_rx, today_tx) = hist.today_totals(current_unix_secs());
                let snap = LiveSnapshot {
                    sample,
                    stats: fallback.ring.session_stats(),
                    adapters: fallback.adapter_snapshots(),
                    config: initial_cfg.clone(),
                    uptime_secs: fallback.uptime_secs(),
                    recent_samples: fallback.ring.copy_recent(120),
                    today_rx_bytes: today_rx,
                    today_tx_bytes: today_tx,
                    top_apps: Vec::new(),
                    exact_app_counters: false,
                    app_tracking_mode: standalone_app_tracking_mode(&initial_cfg),
                    open_uninstall_pending: false,
                };
                (snap, false)
            }
        };

        let config = live.config.clone();
        let open_uninstall = options.expand_uninstall || live.open_uninstall_pending;
        let initial_tab = if options.open_settings || open_uninstall {
            DashboardTab::Settings
        } else {
            DashboardTab::Overview
        };
        let initial_history = match ipc::send_request(&IpcRequest::GetHistory {
            range: HistoryRange::LastHour,
        }) {
            Ok(IpcResponse::History(payload)) => Some(payload),
            _ => Some(build_standalone_history(&fallback, HistoryRange::LastHour)),
        };

        let last_update_note = config::take_last_update_note();
        let portable_origin = config::load_portable_origin().filter(|p| p.exists());

        let fallback_collector = Arc::new(Mutex::new(fallback));
        let mut view = Self {
            active_tab: initial_tab,
            history_range: HistoryRange::LastHour,
            live,
            history: initial_history,
            config,
            connected_to_daemon: connected,
            status_message: None,
            focus_handle: cx.focus_handle(),
            icon_cache: app_icons::AppIconCache::new(),
            update_status: updater::UpdateStatus::Idle,
            releases: Vec::new(),
            pending_downgrade: None,
            last_update_note,
            portable_origin,
            show_uninstall_confirm: open_uninstall,
            uninstall_delete_data: false,
            uninstall_in_progress: false,
            fallback_collector,
            tick_count: 0,
        };
        view.enqueue_missing_icons(cx);
        view.check_for_updates_async(false, cx);
        view.start_live_loop(cx);
        view
    }

    pub(super) fn check_for_updates_async(&mut self, manual: bool, cx: &mut Context<Self>) {
        if matches!(
            self.update_status,
            updater::UpdateStatus::Checking | updater::UpdateStatus::Installing(_)
        ) || self.uninstall_in_progress
        {
            return;
        }

        if manual {
            self.last_update_note = None;
            if self.config.suppressed_update_version.is_some() {
                let mut next = self.config.clone();
                next.suppressed_update_version = None;
                self.apply_config_change(next, cx);
            }
        }

        let include_prereleases = self.config.show_prerelease_updates;
        self.update_status = updater::UpdateStatus::Checking;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { updater::fetch_releases(include_prereleases) })
                .await;

            let _ = this.update(cx, |view, cx| {
                match result {
                    Ok(list) => {
                        view.releases = list;
                        let suppressed = if manual {
                            None
                        } else {
                            view.config.suppressed_update_version.as_deref()
                        };
                        if let Some(newer) = updater::latest_available_update(
                            &view.releases,
                            updater::current_semver(),
                            suppressed,
                        ) {
                            view.update_status =
                                updater::UpdateStatus::Available(newer.tag_name.clone());
                        } else {
                            view.update_status = updater::UpdateStatus::UpToDate;
                        }
                    }
                    Err(err) => {
                        view.update_status = if manual {
                            updater::UpdateStatus::Error(err)
                        } else {
                            updater::UpdateStatus::Idle
                        };
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn install_release_async(
        &mut self,
        release: updater::ReleaseInfo,
        is_downgrade: bool,
        cx: &mut Context<Self>,
    ) {
        if matches!(self.update_status, updater::UpdateStatus::Installing(_))
            || self.uninstall_in_progress
        {
            return;
        }
        self.pending_downgrade = None;
        self.update_status = updater::UpdateStatus::Installing(release.tag_name.clone());
        cx.notify();

        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { updater::download_and_install_release(&release, is_downgrade) })
                .await;

            let _ = this.update(cx, |view, cx| {
                match outcome {
                    Ok((exe_path, _summary)) => {
                        let _ = std::process::Command::new(exe_path).spawn();
                        cx.quit();
                    }
                    Err(err) => {
                        view.update_status = updater::UpdateStatus::Error(err.clone());
                        view.status_message = Some((err.into(), false));
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub(super) fn confirm_uninstall_async(&mut self, cx: &mut Context<Self>) {
        if self.uninstall_in_progress
            || matches!(self.update_status, updater::UpdateStatus::Installing(_))
        {
            return;
        }
        self.uninstall_in_progress = true;
        let delete_data = self.uninstall_delete_data;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { updater::perform_uninstall(delete_data) })
                .await;

            let warning = this
                .update(cx, |view, cx| match outcome {
                    Ok(None) => {
                        cx.quit();
                        None
                    }
                    Ok(Some(warn)) => {
                        view.uninstall_in_progress = false;
                        view.show_uninstall_confirm = false;
                        view.status_message = Some((warn.clone().into(), false));
                        cx.notify();
                        Some(warn)
                    }
                    Err(err) => {
                        view.uninstall_in_progress = false;
                        view.status_message = Some((err.into(), false));
                        cx.notify();
                        None
                    }
                })
                .ok()
                .flatten();

            if warning.is_some() {
                cx.background_executor()
                    .timer(Duration::from_millis(2500))
                    .await;
                let _ = cx.update(|app| app.quit());
            }
        })
        .detach();
    }

    /// Lazily extracts missing 20px icons off the UI thread for rows visible in the active tab.
    pub(super) fn enqueue_missing_icons(&mut self, cx: &mut Context<Self>) {
        let visible_apps = match self.active_tab {
            DashboardTab::Overview => self.live.top_apps.as_slice(),
            DashboardTab::History => self
                .history
                .as_ref()
                .map(|h| h.app_usage.as_slice())
                .unwrap_or(&[]),
            DashboardTab::Settings => &[],
        };
        let pending = self.icon_cache.collect_pending(visible_apps);
        if pending.is_empty() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let results = cx
                .background_executor()
                .spawn(async move {
                    pending
                        .into_iter()
                        .map(|path| {
                            let img = app_icons::extract_exe_icon_image(&path);
                            (path, img)
                        })
                        .collect::<Vec<_>>()
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                view.icon_cache.finish_batch(results);
                cx.notify();
            });
        })
        .detach();
    }

    fn start_live_loop(&mut self, cx: &mut Context<Self>) {
        let fallback_bg = Arc::clone(&self.fallback_collector);
        cx.spawn(async move |this, cx| {
            loop {
                let Ok((delay_ms, tab, range, cfg_adapter)) = this.update(cx, |view, _| {
                    (
                        view.config.poll_interval_ms.clamp(500, 2000),
                        view.active_tab,
                        view.history_range,
                        view.config.selected_adapter.clone(),
                    )
                }) else {
                    break;
                };

                cx.background_executor()
                    .timer(Duration::from_millis(delay_ms))
                    .await;

                let fallback_ref = Arc::clone(&fallback_bg);
                let live_result = cx
                    .background_executor()
                    .spawn(async move {
                        match ipc::send_request(&IpcRequest::GetLiveSnapshot) {
                            Ok(IpcResponse::Live(snap)) => (snap, true),
                            _ => {
                                let mut guard =
                                    fallback_ref.lock().unwrap_or_else(|e| e.into_inner());
                                let sample = guard.poll(cfg_adapter.as_deref());
                                let cfg = AppConfig::load();
                                let hist =
                                    PersistentHistory::load_from_path(&config::history_path());
                                let (today_rx, today_tx) = hist.today_totals(current_unix_secs());
                                let snap = LiveSnapshot {
                                    sample,
                                    stats: guard.ring.session_stats(),
                                    adapters: guard.adapter_snapshots(),
                                    config: cfg,
                                    uptime_secs: guard.uptime_secs(),
                                    recent_samples: guard.ring.copy_recent(120),
                                    today_rx_bytes: today_rx,
                                    today_tx_bytes: today_tx,
                                    top_apps: Vec::new(),
                                    exact_app_counters: false,
                                    app_tracking_mode: standalone_app_tracking_mode(
                                        &AppConfig::load(),
                                    ),
                                    open_uninstall_pending: false,
                                };
                                (snap, false)
                            }
                        }
                    })
                    .await;

                let should_refresh_history = this
                    .update(cx, |view, cx| {
                        let (snap, is_connected) = live_result;
                        view.connected_to_daemon = is_connected;
                        view.config = snap.config.clone();
                        let open_uninstall = snap.open_uninstall_pending;
                        view.live = snap;
                        if open_uninstall {
                            view.active_tab = DashboardTab::Settings;
                            view.show_uninstall_confirm = true;
                            view.pending_downgrade = None;
                        }
                        view.tick_count = view.tick_count.wrapping_add(1);
                        view.enqueue_missing_icons(cx);
                        let do_hist = tab == DashboardTab::History && view.tick_count % 3 == 0;
                        cx.notify();
                        do_hist
                    })
                    .unwrap_or(false);

                if should_refresh_history {
                    let fallback_hist = Arc::clone(&fallback_bg);
                    let hist_payload = cx
                        .background_executor()
                        .spawn(async move {
                            match ipc::send_request(&IpcRequest::GetHistory { range }) {
                                Ok(IpcResponse::History(payload)) => payload,
                                _ => {
                                    let guard =
                                        fallback_hist.lock().unwrap_or_else(|e| e.into_inner());
                                    build_standalone_history(&guard, range)
                                }
                            }
                        })
                        .await;

                    let _ = this.update(cx, |view, cx| {
                        view.history = Some(hist_payload);
                        view.enqueue_missing_icons(cx);
                        cx.notify();
                    });
                }
            }
        })
        .detach();
    }

    pub(super) fn switch_tab(&mut self, tab: DashboardTab, cx: &mut Context<Self>) {
        self.active_tab = tab;
        if tab == DashboardTab::History {
            self.fetch_history_async(cx);
        }
        self.enqueue_missing_icons(cx);
        cx.notify();
    }

    pub(super) fn set_history_range(&mut self, range: HistoryRange, cx: &mut Context<Self>) {
        self.history_range = range;
        self.fetch_history_async(cx);
        cx.notify();
    }

    pub(super) fn fetch_history_async(&mut self, cx: &mut Context<Self>) {
        let range = self.history_range;
        let fallback_bg = Arc::clone(&self.fallback_collector);
        cx.spawn(async move |this, cx| {
            let payload = cx
                .background_executor()
                .spawn(async move {
                    match ipc::send_request(&IpcRequest::GetHistory { range }) {
                        Ok(IpcResponse::History(hist)) => (hist, true),
                        _ => {
                            let guard = fallback_bg.lock().unwrap_or_else(|e| e.into_inner());
                            (build_standalone_history(&guard, range), false)
                        }
                    }
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                view.history = Some(payload.0);
                view.connected_to_daemon = payload.1;
                view.enqueue_missing_icons(cx);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn export_history_csv(&mut self, cx: &mut Context<Self>) {
        let Some(ref hist) = self.history else {
            self.status_message = Some(("No history data loaded yet to export.".into(), false));
            cx.notify();
            return;
        };

        let target_dir = std::env::var_os("USERPROFILE")
            .filter(|v| !v.is_empty())
            .map(|p| PathBuf::from(p).join("Downloads"))
            .filter(|p| p.exists())
            .unwrap_or_else(config::config_dir);

        let filename = match hist.range {
            HistoryRange::LastHour => "netflash-history-1h.csv",
            HistoryRange::TodayHourly => "netflash-history-today.csv",
            HistoryRange::Last7Days => "netflash-history-7d.csv",
            HistoryRange::Last30Days => "netflash-history-30d.csv",
        };
        let path = target_dir.join(filename);

        let mut csv = String::from(
            "Section,NameOrBucket,DownloadBytes,UploadBytes,PeakOrLiveRxBps,PeakOrLiveTxBps,Connections\n",
        );
        for b in &hist.buckets {
            csv.push_str(&format!(
                "TrafficBucket,\"{}\",{},{},{},{},0\n",
                b.label.replace('"', "\"\""),
                b.rx_bytes,
                b.tx_bytes,
                b.peak_rx_bps,
                b.peak_tx_bps
            ));
        }
        for app in &hist.app_usage {
            csv.push_str(&format!(
                "Application,\"{}\",{},{},{},{},{}\n",
                app.name.replace('"', "\"\""),
                app.total_rx_bytes,
                app.total_tx_bytes,
                app.rx_bps,
                app.tx_bps,
                app.active_connections
            ));
        }

        let res = std::fs::create_dir_all(&target_dir)
            .and_then(|_| File::create(&path))
            .and_then(|mut f| f.write_all(csv.as_bytes()));

        self.status_message = Some(match res {
            Ok(()) => (format!("Exported CSV to {}", path.display()).into(), true),
            Err(err) => (format!("CSV export failed: {err}").into(), false),
        });
        cx.notify();
    }

    pub(super) fn apply_config_change(&mut self, new_cfg: AppConfig, cx: &mut Context<Self>) {
        let clean = new_cfg.sanitized();
        let prev_startup = self.config.launch_at_startup;
        self.config = clean.clone();
        self.live.config = clean.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    match ipc::send_request(&IpcRequest::UpdateConfig(clean.clone())) {
                        Ok(IpcResponse::Ok) => Ok(true),
                        Ok(IpcResponse::Error(msg)) => Err(msg),
                        Ok(_) => Ok(true),
                        Err(_) => {
                            if clean.launch_at_startup != prev_startup {
                                config::sync_windows_startup(clean.launch_at_startup)
                                    .map_err(|e| format!("Startup setting failed: {e}"))?;
                            }
                            clean
                                .save()
                                .map_err(|e| format!("Failed to save config: {e}"))?;
                            Ok(false)
                        }
                    }
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                match outcome {
                    Ok(daemon_ok) => {
                        view.connected_to_daemon = daemon_ok;
                        view.status_message = None;
                    }
                    Err(err_msg) => {
                        view.status_message = Some((err_msg.into(), false));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn reset_app_history(&mut self, cx: &mut Context<Self>) {
        self.live.top_apps.clear();
        if let Some(ref mut hist) = self.history {
            hist.app_usage.clear();
        }
        cx.notify();

        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    match ipc::send_request(&IpcRequest::ResetAppHistory) {
                        Ok(IpcResponse::Ok) => Ok(true),
                        Ok(IpcResponse::Error(msg)) => Err(msg),
                        Ok(_) => Ok(true),
                        Err(_) => {
                            let mut hist =
                                PersistentAppHistory::load_from_path(&config::app_history_path());
                            hist.clear_all(&config::app_history_path())
                                .map_err(|e| format!("Failed to clear app history: {e}"))?;
                            Ok(false)
                        }
                    }
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                match outcome {
                    Ok(daemon_ok) => {
                        view.connected_to_daemon = daemon_ok;
                        view.status_message = Some((
                            "Cleared per-application data usage history.".into(),
                            true,
                        ));
                    }
                    Err(err_msg) => {
                        view.status_message = Some((err_msg.into(), false));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn handle_key_down(
        &mut self,
        event: &KeyDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let mods = &event.keystroke.modifiers;
        if mods.control || mods.alt || mods.platform {
            return;
        }
        match event.keystroke.key.as_str() {
            "1" => self.switch_tab(DashboardTab::Overview, cx),
            "2" => self.switch_tab(DashboardTab::History, cx),
            "3" => self.switch_tab(DashboardTab::Settings, cx),
            "escape" => {
                if self.status_message.is_some() {
                    self.status_message = None;
                    cx.notify();
                }
            }
            _ => {}
        }
    }
}

fn standalone_app_tracking_mode(cfg: &AppConfig) -> AppTrackingMode {
    if !cfg.exact_app_tracking {
        AppTrackingMode::Estimate
    } else if app_tracker::is_process_elevated() {
        AppTrackingMode::ExactActive
    } else {
        AppTrackingMode::ExactRequestedButNotElevated
    }
}

fn build_standalone_history(collector: &TelemetryCollector, range: HistoryRange) -> HistoryPayload {
    let now_unix = current_unix_secs();
    let persistent = PersistentHistory::load_from_path(&config::history_path());
    let app_persistent = PersistentAppHistory::load_from_path(&config::app_history_path());

    let (buckets, session_samples) = match range {
        HistoryRange::LastHour => {
            let samples = collector.ring.copy_recent(RING_CAPACITY);
            let b = aggregate_last_hour_buckets(&samples);
            (b, samples)
        }
        HistoryRange::TodayHourly => (
            persistent.aggregate_today_hourly(now_unix),
            collector.ring.copy_recent(300),
        ),
        HistoryRange::Last7Days => (
            persistent.aggregate_last_n_days(now_unix, 7),
            collector.ring.copy_recent(300),
        ),
        HistoryRange::Last30Days => (
            persistent.aggregate_last_n_days(now_unix, 30),
            collector.ring.copy_recent(300),
        ),
    };

    let mut total_rx_bytes: u64 = 0;
    let mut total_tx_bytes: u64 = 0;
    let mut peak_rx_bps: u64 = 0;
    let mut peak_tx_bps: u64 = 0;
    for b in &buckets {
        total_rx_bytes = total_rx_bytes.saturating_add(b.rx_bytes);
        total_tx_bytes = total_tx_bytes.saturating_add(b.tx_bytes);
        peak_rx_bps = peak_rx_bps.max(b.peak_rx_bps);
        peak_tx_bps = peak_tx_bps.max(b.peak_tx_bps);
    }

    let app_usage = app_persistent.aggregate_for_range(range, &[], now_unix);

    HistoryPayload {
        range,
        buckets,
        session_samples,
        app_usage,
        total_rx_bytes,
        total_tx_bytes,
        peak_rx_bps,
        peak_tx_bps,
    }
}

#[cfg(windows)]
fn apply_dashboard_window_icon() {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, ICON_BIG, ICON_SMALL, LoadIconW, SendMessageW, WM_SETICON,
    };

    let title_w: Vec<u16> = "NetFlash Dashboard\0".encode_utf16().collect();
    let hwnd = unsafe { FindWindowW(core::ptr::null(), title_w.as_ptr()) };
    if hwnd.is_null() {
        return;
    }
    let hinst = unsafe { GetModuleHandleW(core::ptr::null()) };
    let hicon = unsafe { LoadIconW(hinst, 1_usize as *const u16) };
    if !hicon.is_null() {
        unsafe {
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, hicon as isize);
            SendMessageW(hwnd, WM_SETICON, ICON_BIG as usize, hicon as isize);
        }
    }
}

#[cfg(not(windows))]
fn apply_dashboard_window_icon() {}

impl Render for NetFlashDashboard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        theme::set_active(self.config.dashboard_theme);
        let viewport_w = f32::from(window.viewport_size().width);
        let body = match self.active_tab {
            DashboardTab::Overview => self.render_overview(viewport_w).into_any_element(),
            DashboardTab::History => self.render_history(viewport_w, cx).into_any_element(),
            DashboardTab::Settings => self.render_settings(viewport_w, cx).into_any_element(),
        };

        div()
            .flex()
            .flex_row()
            .size_full()
            .bg(theme::color(theme::BG_BASE))
            .text_color(theme::color(theme::TEXT_PRIMARY))
            .overflow_hidden()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::handle_key_down))
            .child(self.render_sidebar(viewport_w, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .child(self.render_top_bar(viewport_w, cx))
                    .children(self.render_status_banner(cx))
                    .child(body),
            )
    }
}

/// Launches the on-demand GPUI dashboard window and exits the child process completely on close.
pub fn run_dashboard(launch_options: DashboardLaunchOptions) {
    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1220.0), px(780.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("NetFlash Dashboard".into()),
                    ..Default::default()
                }),
                window_min_size: Some(size(px(760.0), px(540.0))),
                ..Default::default()
            },
            |window, cx| {
                let view = cx.new(|cx| NetFlashDashboard::new(launch_options, cx));
                window.focus(&view.focus_handle(cx));
                view
            },
        )
        .expect("failed to open NetFlash Dashboard window");

        apply_dashboard_window_icon();

        cx.on_window_closed(|cx| {
            cx.quit();
        })
        .detach();

        cx.activate(true);
    });
}
