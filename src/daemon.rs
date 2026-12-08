use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
};

use crate::app_tracker::{
    AppNetworkTracker, AppTrackingMode, FlyoutAppSlot, PersistentAppHistory,
};
use crate::config::{self, AppConfig};
use crate::ipc::{
    self, HistoryPayload, HistoryRange, IpcRequest, IpcResponse, LiveSnapshot,
};
use crate::taskbar_widget::{
    self, SendHwnd, WM_APP_CONFIG_CHANGED, WM_APP_OPEN_DASHBOARD, WM_APP_QUIT,
    WM_APP_UPDATE_METRICS, WidgetHooks, WidgetSnapshot,
};
use crate::telemetry::{
    PersistentHistory, RING_CAPACITY, TelemetryCollector, TelemetrySample,
    aggregate_last_hour_buckets, current_unix_secs,
};

struct DaemonShared {
    config: AppConfig,
    collector: TelemetryCollector,
    history: PersistentHistory,
    app_tracker: AppNetworkTracker,
    app_history: PersistentAppHistory,
    latest_sample: TelemetrySample,
    today_base_rx: u64,
    today_base_tx: u64,
    flyout_apps: [FlyoutAppSlot; 4],
    flyout_app_count: usize,
    app_accum_rx: u64,
    app_accum_tx: u64,
    app_last_poll: Instant,
    app_tick_counter: u64,
    pending_open_uninstall: bool,
}

struct WakeSignal {
    lock: Mutex<bool>,
    cvar: Condvar,
}

impl WakeSignal {
    fn new() -> Self {
        Self {
            lock: Mutex::new(false),
            cvar: Condvar::new(),
        }
    }

    fn wake(&self) {
        if let Ok(mut flag) = self.lock.lock() {
            *flag = true;
            self.cvar.notify_all();
        }
    }

    fn wait_timeout(&self, duration: Duration) {
        if let Ok(flag) = self.lock.lock() {
            if !*flag {
                let (mut guard, _) = self
                    .cvar
                    .wait_timeout(flag, duration)
                    .unwrap_or_else(|e| e.into_inner());
                *guard = false;
            } else {
                let mut guard = flag;
                *guard = false;
            }
        } else {
            std::thread::sleep(duration);
        }
    }
}

struct TrayMenuHandles {
    open_item: MenuItem,
    show_widget_item: CheckMenuItem,
    show_cpu_item: CheckMenuItem,
    show_ram_item: CheckMenuItem,
    show_flyout_item: CheckMenuItem,
    startup_item: CheckMenuItem,
    remove_item: MenuItem,
    quit_item: MenuItem,
}

struct LaunchThrottle {
    last_spawn: Mutex<Option<Instant>>,
}

impl LaunchThrottle {
    fn new() -> Self {
        Self {
            last_spawn: Mutex::new(None),
        }
    }

    fn can_spawn_now(&self) -> bool {
        let mut guard = self.last_spawn.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if let Some(prev) = *guard {
            if now.duration_since(prev) < Duration::from_millis(1200) {
                return false;
            }
        }
        *guard = Some(now);
        true
    }
}

/// Runs the lightweight background daemon (zero GPUI / Direct3D initialization).
pub fn run_daemon() {
    taskbar_widget::enable_per_monitor_dpi_v2();
    config::cleanup_old_exe();

    let initial_config = AppConfig::load();
    let installed_exe = config::installed_exe_path();
    let origin_file = config::portable_origin_file_path();
    let version_file = config::installed_version_file_path();
    let no_handoff = std::env::args().any(|arg| arg == "--no-handoff");
    let current_exe = std::env::current_exe().ok();
    let outside_installed = current_exe
        .as_ref()
        .is_some_and(|p| !config::is_same_exe_path(p, &installed_exe));
    let needs_handoff = initial_config.launch_at_startup && !no_handoff && outside_installed;
    let allow_handoff_overwrite = !needs_handoff
        || config::should_handoff_overwrite_installed(
            env!("CARGO_PKG_VERSION"),
            &version_file,
            &installed_exe,
        );

    let mut mutex_guard = match acquire_singleton_mutex() {
        SingletonState::Primary(guard) => guard,
        SingletonState::AlreadyRunning => {
            let is_newer_binary = needs_handoff
                && allow_handoff_overwrite
                && current_exe
                    .as_ref()
                    .is_some_and(|cur| !config::files_identical(cur, &installed_exe));

            if is_newer_binary {
                if ipc::send_request(&IpcRequest::QuitDaemon).is_err() {
                    let _ = ipc::send_request_to_legacy_pipe(&IpcRequest::QuitDaemon);
                }
                let mut acquired = None;
                for _ in 0..30 {
                    std::thread::sleep(Duration::from_millis(100));
                    if let SingletonState::Primary(guard) = acquire_singleton_mutex() {
                        acquired = Some(guard);
                        break;
                    }
                }
                match acquired {
                    Some(guard) => guard,
                    None => {
                        if let Some(ref cur) = current_exe {
                            let _ = config::install_to_appdata_with_metadata(
                                cur,
                                &installed_exe,
                                env!("CARGO_PKG_VERSION"),
                                &origin_file,
                                &version_file,
                            );
                        }
                        let _ = ipc::send_request(&IpcRequest::FocusDashboard);
                        return;
                    }
                }
            } else {
                let _ = ipc::send_request(&IpcRequest::FocusDashboard);
                return;
            }
        }
    };

    if needs_handoff {
        let ready_to_launch = if allow_handoff_overwrite {
            current_exe.as_ref().is_some_and(|cur| {
                config::install_to_appdata_with_metadata(
                    cur,
                    &installed_exe,
                    env!("CARGO_PKG_VERSION"),
                    &origin_file,
                    &version_file,
                )
                .is_ok()
            }) && installed_exe.exists()
        } else {
            installed_exe.exists()
        };

        if ready_to_launch {
            drop(mutex_guard);
            if std::process::Command::new(&installed_exe)
                .arg("--no-handoff")
                .spawn()
                .is_ok()
            {
                return;
            }
            mutex_guard = match acquire_singleton_mutex() {
                SingletonState::Primary(guard) => guard,
                SingletonState::AlreadyRunning => return,
            };
        }
    }
    let _mutex_guard = mutex_guard;
    let history_file = config::history_path();
    let history = PersistentHistory::load_from_path(&history_file);
    let app_history_file = config::app_history_path();
    let app_history = PersistentAppHistory::load_from_path(&app_history_file);

    let (today_base_rx, today_base_tx) = history.today_totals(current_unix_secs());

    let mut collector = TelemetryCollector::new();
    let initial_sample = collector.poll(initial_config.selected_adapter.as_deref());

    let mut app_tracker = AppNetworkTracker::new();
    let mut flyout_apps = [FlyoutAppSlot::default(); 4];
    let mut flyout_app_count = 0;
    if initial_config.track_app_usage {
        app_tracker.poll(0, 0, 1.0, initial_config.exact_app_tracking);
        flyout_app_count = app_tracker.fill_flyout_slots(&mut flyout_apps);
    }

    let shared = Arc::new(Mutex::new(DaemonShared {
        config: initial_config.clone(),
        collector,
        history,
        app_tracker,
        app_history,
        latest_sample: initial_sample,
        today_base_rx,
        today_base_tx,
        flyout_apps,
        flyout_app_count,
        app_accum_rx: 0,
        app_accum_tx: 0,
        app_last_poll: Instant::now(),
        app_tick_counter: 0,
        pending_open_uninstall: false,
    }));

    wait_for_shell_tray_ready(Duration::from_secs(10));

    let tray_glyph = build_tray_icon();
    let (initial_tray, initial_handles) = build_tray_with_retries(&initial_config, &tray_glyph, 5);
    let tray_icon_cell = Rc::new(RefCell::new(initial_tray));
    let menu_handles = Rc::new(RefCell::new(initial_handles));

    let launch_throttle = Arc::new(LaunchThrottle::new());
    let shared_for_read = Arc::clone(&shared);
    let shared_for_menu = Arc::clone(&shared);
    let shared_for_taskbar = Arc::clone(&shared);
    let menu_for_poll = Rc::clone(&menu_handles);
    let menu_for_sync = Rc::clone(&menu_handles);
    let menu_for_taskbar = Rc::clone(&menu_handles);
    let tray_for_taskbar = Rc::clone(&tray_icon_cell);
    let glyph_for_taskbar = tray_glyph.clone();
    let throttle_for_click = Arc::clone(&launch_throttle);
    let throttle_for_tray = Arc::clone(&launch_throttle);

    let hwnd_slot: Rc<Mutex<Option<SendHwnd>>> = Rc::new(Mutex::new(None));
    let hwnd_slot_tray = Rc::clone(&hwnd_slot);

    let hooks = WidgetHooks {
        read_state: Box::new(move || {
            let guard = shared_for_read.lock().unwrap_or_else(|e| e.into_inner());
            WidgetSnapshot {
                config: guard.config.clone(),
                sample: guard.latest_sample,
                today_rx_bytes: guard
                    .today_base_rx
                    .saturating_add(guard.collector.unflushed_rx_bytes()),
                today_tx_bytes: guard
                    .today_base_tx
                    .saturating_add(guard.collector.unflushed_tx_bytes()),
                top_apps: guard.flyout_apps,
                top_app_count: guard.flyout_app_count,
            }
        }),
        open_dashboard: Box::new(move || {
            open_or_focus_dashboard(&throttle_for_click);
        }),
        poll_tray_events: Box::new(move || {
            while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
                match ev {
                    TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    }
                    | TrayIconEvent::DoubleClick {
                        button: MouseButton::Left,
                        ..
                    } => {
                        open_or_focus_dashboard(&throttle_for_tray);
                    }
                    _ => {}
                }
            }

            let handles = menu_for_poll.borrow();
            while let Ok(menu_ev) = MenuEvent::receiver().try_recv() {
                let id = &menu_ev.id;
                if id == handles.open_item.id() {
                    open_or_focus_dashboard(&throttle_for_tray);
                } else if id == handles.remove_item.id() {
                    if focus_existing_dashboard() {
                        let mut guard = shared_for_menu.lock().unwrap_or_else(|e| e.into_inner());
                        guard.pending_open_uninstall = true;
                    } else {
                        open_or_focus_dashboard_with_args(&throttle_for_tray, &["--uninstall"]);
                    }
                } else if id == handles.quit_item.id() {
                    if let Some(hwnd) = *hwnd_slot_tray.lock().unwrap_or_else(|e| e.into_inner()) {
                        hwnd.post_message(WM_APP_QUIT);
                    }
                } else if id == handles.show_widget_item.id() {
                    update_daemon_flag(&shared_for_menu, &hwnd_slot_tray, |cfg| {
                        cfg.show_taskbar_widget = !cfg.show_taskbar_widget;
                    });
                } else if id == handles.show_cpu_item.id() {
                    update_daemon_flag(&shared_for_menu, &hwnd_slot_tray, |cfg| {
                        cfg.show_cpu = !cfg.show_cpu;
                    });
                } else if id == handles.show_ram_item.id() {
                    update_daemon_flag(&shared_for_menu, &hwnd_slot_tray, |cfg| {
                        cfg.show_ram = !cfg.show_ram;
                    });
                } else if id == handles.show_flyout_item.id() {
                    update_daemon_flag(&shared_for_menu, &hwnd_slot_tray, |cfg| {
                        cfg.show_hover_flyout = !cfg.show_hover_flyout;
                    });
                } else if id == handles.startup_item.id() {
                    let prev_startup = {
                        let guard = shared_for_menu.lock().unwrap_or_else(|e| e.into_inner());
                        guard.config.launch_at_startup
                    };
                    let desired = !prev_startup;
                    if config::sync_windows_startup(desired).is_ok() {
                        update_daemon_flag(&shared_for_menu, &hwnd_slot_tray, |cfg| {
                            cfg.launch_at_startup = desired;
                        });
                    } else {
                        handles.startup_item.set_checked(prev_startup);
                    }
                }
            }
        }),
        sync_config_to_menu: Box::new(move |cfg| {
            let handles = menu_for_sync.borrow();
            handles.show_widget_item.set_checked(cfg.show_taskbar_widget);
            handles.show_cpu_item.set_checked(cfg.show_cpu);
            handles.show_ram_item.set_checked(cfg.show_ram);
            handles.show_flyout_item.set_checked(cfg.show_hover_flyout);
            handles.startup_item.set_checked(cfg.launch_at_startup);
        }),
        on_taskbar_created: Box::new(move || {
            let cfg_snap = {
                let guard = shared_for_taskbar.lock().unwrap_or_else(|e| e.into_inner());
                guard.config.clone()
            };
            *tray_for_taskbar.borrow_mut() = None;
            wait_for_shell_tray_ready(Duration::from_secs(3));
            let (new_tray, new_handles) = build_tray_with_retries(&cfg_snap, &glyph_for_taskbar, 3);
            *tray_for_taskbar.borrow_mut() = new_tray;
            *menu_for_taskbar.borrow_mut() = new_handles;
        }),
    };

    let widget_hwnd = match taskbar_widget::create_widget_window(hooks) {
        Ok(hwnd) => hwnd,
        Err(_) => return,
    };
    *hwnd_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(widget_hwnd);

    let stop_flag = Arc::new(AtomicBool::new(false));
    let wake_signal = Arc::new(WakeSignal::new());

    // Telemetry polling thread (adaptive 2s cadence for per-app socket attribution).
    let shared_poll = Arc::clone(&shared);
    let stop_poll = Arc::clone(&stop_flag);
    let wake_poll = Arc::clone(&wake_signal);
    let history_path_poll = history_file.clone();
    let app_history_path_poll = app_history_file.clone();
    let poll_thread = std::thread::spawn(move || {
        while !stop_poll.load(Ordering::Acquire) {
            let interval_ms = {
                let guard = shared_poll.lock().unwrap_or_else(|e| e.into_inner());
                guard.config.poll_interval_ms
            };
            wake_poll.wait_timeout(Duration::from_millis(interval_ms));
            if stop_poll.load(Ordering::Acquire) {
                break;
            }

            {
                let mut guard = shared_poll.lock().unwrap_or_else(|e| e.into_inner());
                let adapter_filter = guard.config.selected_adapter.clone();
                let track_apps = guard.config.track_app_usage;
                let sample = guard.collector.poll(adapter_filter.as_deref());
                guard.latest_sample = sample;

                let rx_d = guard.collector.last_rx_delta;
                let tx_d = guard.collector.last_tx_delta;
                guard.app_tick_counter = guard.app_tick_counter.wrapping_add(1);

                if track_apps {
                    guard.app_accum_rx = guard.app_accum_rx.saturating_add(rx_d);
                    guard.app_accum_tx = guard.app_accum_tx.saturating_add(tx_d);

                    let stride = match interval_ms {
                        0..=600 => 4,
                        601..=1200 => 2,
                        _ => 1,
                    };
                    if guard.app_tick_counter % stride == 0 {
                        let elapsed = guard.app_last_poll.elapsed().as_secs_f64();
                        guard.app_last_poll = Instant::now();
                        let acc_rx = guard.app_accum_rx;
                        let acc_tx = guard.app_accum_tx;
                        guard.app_accum_rx = 0;
                        guard.app_accum_tx = 0;

                        let exact_req = guard.config.exact_app_tracking;
                        guard.app_tracker.poll(acc_rx, acc_tx, elapsed, exact_req);
                        let mut flyout_buf = [FlyoutAppSlot::default(); 4];
                        let flyout_len = guard.app_tracker.fill_flyout_slots(&mut flyout_buf);
                        guard.flyout_apps = flyout_buf;
                        guard.flyout_app_count = flyout_len;
                    }
                } else {
                    guard.app_tracker.clear_when_disabled();
                    guard.flyout_app_count = 0;
                    guard.app_accum_rx = 0;
                    guard.app_accum_tx = 0;
                }

                if guard.collector.should_flush_history(60) {
                    let (h_rx, h_tx, max_rx, max_tx) = guard.collector.take_pending_history_delta();
                    guard.history.record_and_append(
                        &history_path_poll,
                        sample.timestamp_unix,
                        h_rx,
                        h_tx,
                        max_rx,
                        max_tx,
                    );
                    let (base_rx, base_tx) = guard.history.today_totals(sample.timestamp_unix);
                    guard.today_base_rx = base_rx;
                    guard.today_base_tx = base_tx;

                    if track_apps {
                        let app_deltas = guard.app_tracker.take_pending_deltas();
                        guard.app_history.record_deltas_and_append(
                            &app_history_path_poll,
                            sample.timestamp_unix,
                            &app_deltas,
                        );
                    }
                }
            }

            widget_hwnd.post_message(WM_APP_UPDATE_METRICS);
        }
    });

    // Named Pipe IPC server thread.
    let shared_ipc = Arc::clone(&shared);
    let stop_ipc = Arc::clone(&stop_flag);
    let wake_ipc = Arc::clone(&wake_signal);
    let app_history_file_ipc = app_history_file.clone();
    let ipc_thread = std::thread::spawn(move || {
        ipc::run_pipe_server(stop_ipc, move |req| match req {
            IpcRequest::FocusDashboard => {
                widget_hwnd.post_message(WM_APP_OPEN_DASHBOARD);
                IpcResponse::Ok
            }
            IpcRequest::GetLiveSnapshot => {
                let mut guard = shared_ipc.lock().unwrap_or_else(|e| e.into_inner());
                let open_uninstall_pending =
                    core::mem::take(&mut guard.pending_open_uninstall);
                let top_apps = if guard.config.track_app_usage {
                    guard.app_tracker.top_entries(20)
                } else {
                    Vec::new()
                };
                let app_tracking_mode = guard
                    .app_tracker
                    .tracking_mode(guard.config.exact_app_tracking);
                IpcResponse::Live(LiveSnapshot {
                    sample: guard.latest_sample,
                    stats: guard.collector.ring.session_stats(),
                    adapters: guard.collector.adapter_snapshots(),
                    config: guard.config.clone(),
                    uptime_secs: guard.collector.uptime_secs(),
                    recent_samples: guard.collector.ring.copy_recent(120),
                    today_rx_bytes: guard
                        .today_base_rx
                        .saturating_add(guard.collector.unflushed_rx_bytes()),
                    today_tx_bytes: guard
                        .today_base_tx
                        .saturating_add(guard.collector.unflushed_tx_bytes()),
                    top_apps,
                    exact_app_counters: app_tracking_mode == AppTrackingMode::ExactActive,
                    app_tracking_mode,
                    open_uninstall_pending,
                })
            }
            IpcRequest::GetHistory { range } => {
                let guard = shared_ipc.lock().unwrap_or_else(|e| e.into_inner());
                let now_unix = current_unix_secs();
                let (buckets, session_samples) = match range {
                    HistoryRange::LastHour => {
                        let samples = guard.collector.ring.copy_recent(RING_CAPACITY);
                        let b = aggregate_last_hour_buckets(&samples);
                        (b, samples)
                    }
                    HistoryRange::TodayHourly => (
                        guard.history.aggregate_today_hourly(now_unix),
                        guard.collector.ring.copy_recent(300),
                    ),
                    HistoryRange::Last7Days => (
                        guard.history.aggregate_last_n_days(now_unix, 7),
                        guard.collector.ring.copy_recent(300),
                    ),
                    HistoryRange::Last30Days => (
                        guard.history.aggregate_last_n_days(now_unix, 30),
                        guard.collector.ring.copy_recent(300),
                    ),
                };

                let mut total_rx_bytes: u64 = 0;
                let mut total_tx_bytes: u64 = 0;
                let mut peak_rx_bps: u64 = 0;
                let mut peak_tx_bps: u64 = 0;
                for bucket in &buckets {
                    total_rx_bytes = total_rx_bytes.saturating_add(bucket.rx_bytes);
                    total_tx_bytes = total_tx_bytes.saturating_add(bucket.tx_bytes);
                    peak_rx_bps = peak_rx_bps.max(bucket.peak_rx_bps);
                    peak_tx_bps = peak_tx_bps.max(bucket.peak_tx_bps);
                }

                let app_usage = if guard.config.track_app_usage {
                    let live_apps = guard.app_tracker.top_entries(64);
                    guard
                        .app_history
                        .aggregate_for_range(range, &live_apps, now_unix)
                } else {
                    Vec::new()
                };

                IpcResponse::History(HistoryPayload {
                    range,
                    buckets,
                    session_samples,
                    app_usage,
                    total_rx_bytes,
                    total_tx_bytes,
                    peak_rx_bps,
                    peak_tx_bps,
                })
            }
            IpcRequest::UpdateConfig(new_cfg) => {
                let clean_cfg = new_cfg.sanitized();
                let prev_startup = {
                    let guard = shared_ipc.lock().unwrap_or_else(|e| e.into_inner());
                    guard.config.launch_at_startup
                };

                if clean_cfg.launch_at_startup != prev_startup {
                    if let Err(err) = config::sync_windows_startup(clean_cfg.launch_at_startup) {
                        return IpcResponse::Error(format!(
                            "Failed to update Windows startup entry: {err}"
                        ));
                    }
                }

                if let Err(err) = clean_cfg.save() {
                    return IpcResponse::Error(format!("Failed to save config: {err}"));
                }

                {
                    let mut guard = shared_ipc.lock().unwrap_or_else(|e| e.into_inner());
                    if !clean_cfg.track_app_usage {
                        guard.app_tracker.clear_when_disabled();
                        guard.flyout_app_count = 0;
                    }
                    guard.config = clean_cfg;
                }
                wake_ipc.wake();
                widget_hwnd.post_message(WM_APP_CONFIG_CHANGED);
                IpcResponse::Ok
            }
            IpcRequest::ResetAppHistory => {
                {
                    let mut guard = shared_ipc.lock().unwrap_or_else(|e| e.into_inner());
                    guard.app_tracker.reset_totals();
                    let _ = guard.app_history.clear_all(&app_history_file_ipc);
                    guard.flyout_apps = [FlyoutAppSlot::default(); 4];
                    guard.flyout_app_count = 0;
                    guard.app_accum_rx = 0;
                    guard.app_accum_tx = 0;
                }
                widget_hwnd.post_message(WM_APP_UPDATE_METRICS);
                IpcResponse::Ok
            }
            IpcRequest::QuitDaemon => {
                widget_hwnd.post_message(WM_APP_QUIT);
                IpcResponse::Ok
            }
        });
    });

    taskbar_widget::run_message_loop();

    stop_flag.store(true, Ordering::Release);
    wake_signal.wake();
    ipc::wake_pipe_server();

    let _ = poll_thread.join();
    let _ = ipc_thread.join();

    if let Ok(mut guard) = shared.lock() {
        let ts = guard.latest_sample.timestamp_unix.max(current_unix_secs());
        let (rx_d, tx_d, max_rx, max_tx) = guard.collector.take_pending_history_delta();
        guard
            .history
            .record_and_append(&history_file, ts, rx_d, tx_d, max_rx, max_tx);
        let app_deltas = guard.app_tracker.take_pending_deltas();
        guard
            .app_history
            .record_deltas_and_append(&app_history_file, ts, &app_deltas);
    }
}

fn build_tray_with_retries(
    cfg: &AppConfig,
    icon_glyph: &Icon,
    attempts: usize,
) -> (Option<TrayIcon>, TrayMenuHandles) {
    let mut last_handles = None;
    for attempt in 0..attempts.max(1) {
        let (tray_menu, handles) = create_tray_menu(cfg);
        match TrayIconBuilder::new()
            .with_icon(icon_glyph.clone())
            .with_tooltip("NetFlash \u{2014} Network & System Monitor")
            .with_menu(Box::new(tray_menu))
            .build()
        {
            Ok(icon) => return (Some(icon), handles),
            Err(_) if attempt + 1 < attempts => {
                last_handles = Some(handles);
                std::thread::sleep(Duration::from_millis(500));
            }
            Err(_) => {
                last_handles = Some(handles);
            }
        }
    }
    (None, last_handles.unwrap_or_else(|| create_tray_menu(cfg).1))
}

fn create_tray_menu(cfg: &AppConfig) -> (Menu, TrayMenuHandles) {
    let tray_menu = Menu::new();
    let open_item = MenuItem::new("Open Dashboard", true, None);
    let sep1 = PredefinedMenuItem::separator();
    let show_widget_item = CheckMenuItem::new(
        "Show Taskbar Speed Widget",
        true,
        cfg.show_taskbar_widget,
        None,
    );
    let show_cpu_item = CheckMenuItem::new("Show CPU in Taskbar", true, cfg.show_cpu, None);
    let show_ram_item = CheckMenuItem::new("Show RAM in Taskbar", true, cfg.show_ram, None);
    let show_flyout_item = CheckMenuItem::new(
        "Show Taskbar Hover Summary",
        true,
        cfg.show_hover_flyout,
        None,
    );
    let sep2 = PredefinedMenuItem::separator();
    let startup_item = CheckMenuItem::new(
        "Launch at Windows Sign-In",
        true,
        cfg.launch_at_startup,
        None,
    );
    let sep3 = PredefinedMenuItem::separator();
    let remove_item = MenuItem::new("Remove NetFlash...", true, None);
    let quit_item = MenuItem::new("Quit", true, None);

    let _ = tray_menu.append_items(&[
        &open_item,
        &sep1,
        &show_widget_item,
        &show_cpu_item,
        &show_ram_item,
        &show_flyout_item,
        &sep2,
        &startup_item,
        &sep3,
        &remove_item,
        &quit_item,
    ]);

    let handles = TrayMenuHandles {
        open_item,
        show_widget_item,
        show_cpu_item,
        show_ram_item,
        show_flyout_item,
        startup_item,
        remove_item,
        quit_item,
    };
    (tray_menu, handles)
}

#[cfg(windows)]
fn wait_for_shell_tray_ready(max_wait: Duration) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowExW, FindWindowW};

    let shell_tray_w: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    let notify_tray_w: Vec<u16> = "TrayNotifyWnd\0".encode_utf16().collect();
    let deadline = Instant::now() + max_wait;

    loop {
        let tb_hwnd = unsafe { FindWindowW(shell_tray_w.as_ptr(), core::ptr::null()) };
        if !tb_hwnd.is_null() {
            let notify_hwnd = unsafe {
                FindWindowExW(
                    tb_hwnd,
                    core::ptr::null_mut(),
                    notify_tray_w.as_ptr(),
                    core::ptr::null(),
                )
            };
            if !notify_hwnd.is_null() {
                return;
            }
        }
        if Instant::now() >= deadline {
            return;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

#[cfg(not(windows))]
fn wait_for_shell_tray_ready(_max_wait: Duration) {}

fn update_daemon_flag(
    shared: &Arc<Mutex<DaemonShared>>,
    hwnd_slot: &Rc<Mutex<Option<SendHwnd>>>,
    mutate: impl FnOnce(&mut AppConfig),
) {
    let updated = {
        let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
        mutate(&mut guard.config);
        guard.config = guard.config.clone().sanitized();
        guard.config.clone()
    };
    let _ = updated.save();
    if let Some(hwnd) = *hwnd_slot.lock().unwrap_or_else(|e| e.into_inner()) {
        hwnd.post_message(WM_APP_CONFIG_CHANGED);
    }
}

fn open_or_focus_dashboard(throttle: &LaunchThrottle) {
    open_or_focus_dashboard_with_args(throttle, &["--dashboard"]);
}

fn open_or_focus_dashboard_with_args(throttle: &LaunchThrottle, args: &[&str]) {
    if focus_existing_dashboard() {
        return;
    }
    if !throttle.can_spawn_now() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).args(args).spawn();
    }
}

#[cfg(windows)]
fn focus_existing_dashboard() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SW_RESTORE, SetForegroundWindow, ShowWindow,
    };

    let title_w: Vec<u16> = "NetFlash Dashboard\0".encode_utf16().collect();
    let hwnd = unsafe { FindWindowW(core::ptr::null(), title_w.as_ptr()) };
    if hwnd.is_null() {
        return false;
    }
    unsafe {
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
    }
    true
}

#[cfg(not(windows))]
fn focus_existing_dashboard() -> bool {
    false
}

#[cfg(windows)]
struct MutexGuardHandle(windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for MutexGuardHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

#[cfg(not(windows))]
struct MutexGuardHandle;

enum SingletonState {
    Primary(MutexGuardHandle),
    AlreadyRunning,
}

#[cfg(windows)]
fn acquire_singleton_mutex() -> SingletonState {
    use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    let name_w: Vec<u16> = "Local\\NetFlashDaemonSingleton\0".encode_utf16().collect();
    let handle = unsafe { CreateMutexW(core::ptr::null(), 0, name_w.as_ptr()) };
    if handle.is_null() {
        return SingletonState::Primary(MutexGuardHandle(core::ptr::null_mut()));
    }
    if unsafe { GetLastError() == ERROR_ALREADY_EXISTS } {
        unsafe {
            CloseHandle(handle);
        }
        return SingletonState::AlreadyRunning;
    }
    SingletonState::Primary(MutexGuardHandle(handle))
}

#[cfg(not(windows))]
fn acquire_singleton_mutex() -> SingletonState {
    SingletonState::Primary(MutexGuardHandle)
}

/// Procedurally builds a crisp 32x32 RGBA minimalist tray icon matching the embedded .exe icon.
fn build_tray_icon() -> Icon {
    const SIZE: u32 = 32;
    let mut rgba = vec![0_u8; (SIZE * SIZE * 4) as usize];
    let scale = SIZE as f32;

    for py in 0..SIZE {
        for px in 0..SIZE {
            let mut acc_r = 0.0_f32;
            let mut acc_g = 0.0_f32;
            let mut acc_b = 0.0_f32;
            let mut acc_a = 0.0_f32;

            for sy in 0..2 {
                for sx in 0..2 {
                    let u = (px as f32 + (sx as f32 + 0.5) * 0.5) / scale;
                    let v = (py as f32 + (sy as f32 + 0.5) * 0.5) / scale;
                    let dx = (u - 0.5).abs() - 0.25;
                    let dy = (v - 0.5).abs() - 0.25;
                    let sdf = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt()
                        + dx.max(dy).min(0.0)
                        - 0.20;
                    if sdf > 0.0 {
                        continue;
                    }

                    let in_upper = v >= 0.20
                        && v <= 0.53
                        && u >= (0.55 - (v - 0.20) * 0.78)
                        && u <= (0.65 - (v - 0.20) * 0.34);
                    let in_lower = v >= 0.47
                        && v <= 0.80
                        && u >= (0.45 - (v - 0.47) * 0.34)
                        && u <= (0.63 - (v - 0.47) * 0.78);

                    let (r, g, b) = if in_upper || in_lower {
                        let t = ((v - 0.20) / 0.60).clamp(0.0, 1.0);
                        (
                            248.0 * (1.0 - t) + 125.0 * t,
                            250.0 * (1.0 - t) + 211.0 * t,
                            252.0 * (1.0 - t) + 252.0 * t,
                        )
                    } else if sdf > -0.045 {
                        (46.0, 58.0, 80.0)
                    } else {
                        (17.0, 22.0, 34.0)
                    };

                    acc_r += r;
                    acc_g += g;
                    acc_b += b;
                    acc_a += 1.0;
                }
            }

            let idx = ((py * SIZE + px) * 4) as usize;
            if acc_a > 0.0 {
                rgba[idx] = (acc_r / acc_a).round() as u8;
                rgba[idx + 1] = (acc_g / acc_a).round() as u8;
                rgba[idx + 2] = (acc_b / acc_a).round() as u8;
                rgba[idx + 3] = ((acc_a / 4.0) * 255.0).round() as u8;
            }
        }
    }

    Icon::from_rgba(rgba, SIZE, SIZE).expect("valid procedural tray icon")
}
