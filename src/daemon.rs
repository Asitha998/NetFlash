use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

use crate::config::{self, AppConfig};
use crate::ipc::{
    self, HistoryPayload, HistoryRange, IpcRequest, IpcResponse, LiveSnapshot,
};
use crate::taskbar_widget::{
    self, SendHwnd, WM_APP_CONFIG_CHANGED, WM_APP_OPEN_DASHBOARD, WM_APP_QUIT,
    WM_APP_UPDATE_METRICS, WidgetHooks,
};
use crate::telemetry::{
    PersistentHistory, RING_CAPACITY, TelemetryCollector, TelemetrySample,
    aggregate_last_hour_buckets, current_unix_secs,
};

struct DaemonShared {
    config: AppConfig,
    collector: TelemetryCollector,
    history: PersistentHistory,
    latest_sample: TelemetrySample,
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
        if let Ok(mut flag) = self.lock.lock() {
            if !*flag {
                let (mut guard, _) = self.cvar.wait_timeout(flag, duration).unwrap_or_else(|e| e.into_inner());
                *guard = false;
            } else {
                *flag = false;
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
    startup_item: CheckMenuItem,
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

    let _mutex_guard = match acquire_singleton_mutex() {
        SingletonState::Primary(guard) => guard,
        SingletonState::AlreadyRunning => {
            let _ = ipc::send_request(&IpcRequest::FocusDashboard);
            return;
        }
    };

    let initial_config = AppConfig::load();
    let history_file = config::history_path();
    let history = PersistentHistory::load_from_path(&history_file);

    let mut collector = TelemetryCollector::new();
    let initial_sample = collector.poll(initial_config.selected_adapter.as_deref());

    let shared = Arc::new(Mutex::new(DaemonShared {
        config: initial_config.clone(),
        collector,
        history,
        latest_sample: initial_sample,
    }));

    let tray_menu = Menu::new();
    let open_item = MenuItem::new("Open Dashboard", true, None);
    let sep1 = PredefinedMenuItem::separator();
    let show_widget_item = CheckMenuItem::new(
        "Show Taskbar Speed Widget",
        true,
        initial_config.show_taskbar_widget,
        None,
    );
    let show_cpu_item = CheckMenuItem::new(
        "Show CPU in Taskbar",
        true,
        initial_config.show_cpu,
        None,
    );
    let show_ram_item = CheckMenuItem::new(
        "Show RAM in Taskbar",
        true,
        initial_config.show_ram,
        None,
    );
    let sep2 = PredefinedMenuItem::separator();
    let startup_item = CheckMenuItem::new(
        "Launch at Windows Sign-In",
        true,
        initial_config.launch_at_startup,
        None,
    );
    let sep3 = PredefinedMenuItem::separator();
    let quit_item = MenuItem::new("Quit", true, None);

    let _ = tray_menu.append_items(&[
        &open_item,
        &sep1,
        &show_widget_item,
        &show_cpu_item,
        &show_ram_item,
        &sep2,
        &startup_item,
        &sep3,
        &quit_item,
    ]);

    let icon = build_tray_icon();
    let _tray_icon = TrayIconBuilder::new()
        .with_icon(icon)
        .with_tooltip("NetFlash \u{2014} Network & System Monitor")
        .with_menu(Box::new(tray_menu))
        .build()
        .ok();

    let menu_handles = Rc::new(TrayMenuHandles {
        open_item,
        show_widget_item,
        show_cpu_item,
        show_ram_item,
        startup_item,
        quit_item,
    });

    let launch_throttle = Arc::new(LaunchThrottle::new());
    let shared_for_read = Arc::clone(&shared);
    let shared_for_menu = Arc::clone(&shared);
    let menu_for_poll = Rc::clone(&menu_handles);
    let menu_for_sync = Rc::clone(&menu_handles);
    let throttle_for_click = Arc::clone(&launch_throttle);
    let throttle_for_tray = Arc::clone(&launch_throttle);

    // Late-bound widget handle shared with UI-thread callbacks via `Rc<Mutex<Option<SendHwnd>>>`.
    let hwnd_slot: Rc<Mutex<Option<SendHwnd>>> = Rc::new(Mutex::new(None));
    let hwnd_slot_tray = Rc::clone(&hwnd_slot);

    let hooks = WidgetHooks {
        read_state: Box::new(move || {
            let guard = shared_for_read.lock().unwrap_or_else(|e| e.into_inner());
            (guard.config.clone(), guard.latest_sample)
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

            while let Ok(menu_ev) = MenuEvent::receiver().try_recv() {
                let id = &menu_ev.id;
                if id == menu_for_poll.open_item.id() {
                    open_or_focus_dashboard(&throttle_for_tray);
                } else if id == menu_for_poll.quit_item.id() {
                    if let Some(hwnd) = *hwnd_slot_tray.lock().unwrap_or_else(|e| e.into_inner()) {
                        hwnd.post_message(WM_APP_QUIT);
                    }
                } else if id == menu_for_poll.show_widget_item.id() {
                    update_daemon_flag(&shared_for_menu, &hwnd_slot_tray, |cfg| {
                        cfg.show_taskbar_widget = !cfg.show_taskbar_widget;
                    });
                } else if id == menu_for_poll.show_cpu_item.id() {
                    update_daemon_flag(&shared_for_menu, &hwnd_slot_tray, |cfg| {
                        cfg.show_cpu = !cfg.show_cpu;
                    });
                } else if id == menu_for_poll.show_ram_item.id() {
                    update_daemon_flag(&shared_for_menu, &hwnd_slot_tray, |cfg| {
                        cfg.show_ram = !cfg.show_ram;
                    });
                } else if id == menu_for_poll.startup_item.id() {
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
                        menu_for_poll.startup_item.set_checked(prev_startup);
                    }
                }
            }
        }),
        sync_config_to_menu: Box::new(move |cfg| {
            menu_for_sync
                .show_widget_item
                .set_checked(cfg.show_taskbar_widget);
            menu_for_sync.show_cpu_item.set_checked(cfg.show_cpu);
            menu_for_sync.show_ram_item.set_checked(cfg.show_ram);
            menu_for_sync
                .startup_item
                .set_checked(cfg.launch_at_startup);
        }),
    };

    let widget_hwnd = match taskbar_widget::create_widget_window(hooks) {
        Ok(hwnd) => hwnd,
        Err(_) => return,
    };
    *hwnd_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(widget_hwnd);

    let stop_flag = Arc::new(AtomicBool::new(false));
    let wake_signal = Arc::new(WakeSignal::new());

    // Spawn 1 Hz / configurable telemetry polling thread.
    let shared_poll = Arc::clone(&shared);
    let stop_poll = Arc::clone(&stop_flag);
    let wake_poll = Arc::clone(&wake_signal);
    let history_path_poll = history_file.clone();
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
                let sample = guard.collector.poll(adapter_filter.as_deref());
                guard.latest_sample = sample;

                if guard.collector.should_flush_history(60) {
                    let (rx_d, tx_d, max_rx, max_tx) = guard.collector.take_pending_history_delta();
                    guard.history.record_and_append(
                        &history_path_poll,
                        sample.timestamp_unix,
                        rx_d,
                        tx_d,
                        max_rx,
                        max_tx,
                    );
                }
            }

            widget_hwnd.post_message(WM_APP_UPDATE_METRICS);
        }
    });

    // Spawn Named Pipe IPC server thread.
    let shared_ipc = Arc::clone(&shared);
    let stop_ipc = Arc::clone(&stop_flag);
    let wake_ipc = Arc::clone(&wake_signal);
    let ipc_thread = std::thread::spawn(move || {
        ipc::run_pipe_server(stop_ipc, move |req| match req {
            IpcRequest::FocusDashboard => {
                widget_hwnd.post_message(WM_APP_OPEN_DASHBOARD);
                IpcResponse::Ok
            }
            IpcRequest::GetLiveSnapshot => {
                let guard = shared_ipc.lock().unwrap_or_else(|e| e.into_inner());
                IpcResponse::Live(LiveSnapshot {
                    sample: guard.latest_sample,
                    stats: guard.collector.ring.session_stats(),
                    adapters: guard.collector.adapter_snapshots(),
                    config: guard.config.clone(),
                    uptime_secs: guard.collector.uptime_secs(),
                    recent_samples: guard.collector.ring.copy_recent(120),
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

                IpcResponse::History(HistoryPayload {
                    range,
                    buckets,
                    session_samples,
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
                    guard.config = clean_cfg;
                }
                wake_ipc.wake();
                widget_hwnd.post_message(WM_APP_CONFIG_CHANGED);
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
        let (rx_d, tx_d, max_rx, max_tx) = guard.collector.take_pending_history_delta();
        let ts = guard.latest_sample.timestamp_unix.max(current_unix_secs());
        guard
            .history
            .record_and_append(&history_file, ts, rx_d, tx_d, max_rx, max_tx);
    }
}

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
    if focus_existing_dashboard() {
        return;
    }
    if !throttle.can_spawn_now() {
        return;
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--dashboard").spawn();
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

/// Procedurally builds a crisp 32x32 RGBA tray icon with zero external asset files.
fn build_tray_icon() -> Icon {
    const SIZE: u32 = 32;
    let mut rgba = vec![0_u8; (SIZE * SIZE * 4) as usize];

    for y in 0..SIZE {
        for x in 0..SIZE {
            let fx = x as f32 + 0.5;
            let fy = y as f32 + 0.5;
            let dx = (fx - 16.0).abs() - 10.5;
            let dy = (fy - 16.0).abs() - 10.5;
            let sdf = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - 4.5;

            if sdf > 0.5 {
                continue;
            }
            let cov = (0.5 - sdf).clamp(0.0, 1.0);
            let idx = ((y * SIZE + x) * 4) as usize;

            let (mut r, mut g, mut b) = if sdf > -1.3 {
                // Cyan-to-indigo accent rim
                let t = (fx + fy) / 64.0;
                (
                    (56.0 * (1.0 - t) + 99.0 * t) as u8,
                    (189.0 * (1.0 - t) + 102.0 * t) as u8,
                    (248.0 * (1.0 - t) + 241.0 * t) as u8,
                )
            } else {
                (10, 15, 24)
            };

            // Center pulse bolt polygon approximation
            let in_top_bolt = fy >= 6.5
                && fy <= 17.5
                && fx >= (18.5 - (fy - 6.5) * 0.72)
                && fx <= (21.5 - (fy - 6.5) * 0.35);
            let in_bot_bolt = fy >= 14.5
                && fy <= 25.5
                && fx >= (14.5 - (fy - 14.5) * 0.35)
                && fx <= (21.0 - (fy - 14.5) * 0.72);

            if in_top_bolt || in_bot_bolt {
                let grad = ((fy - 6.5) / 19.0).clamp(0.0, 1.0);
                r = (56.0 * (1.0 - grad) + 52.0 * grad) as u8;
                g = (189.0 * (1.0 - grad) + 211.0 * grad) as u8;
                b = (248.0 * (1.0 - grad) + 153.0 * grad) as u8;
            }

            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = (cov * 255.0).round() as u8;
        }
    }

    Icon::from_rgba(rgba, SIZE, SIZE).expect("valid procedural tray icon")
}
