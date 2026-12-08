#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};

mod app_tracker;
mod config;
mod daemon;
mod dashboard;
mod ipc;
mod taskbar_widget;
mod telemetry;

const MAX_CRASH_LOG_BYTES: usize = 256 * 1024;

fn main() {
    install_panic_hook();

    let mut open_dashboard = false;
    let mut open_settings = false;
    let mut expand_uninstall = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--dashboard" => open_dashboard = true,
            "--settings" => {
                open_dashboard = true;
                open_settings = true;
            }
            "--uninstall" => {
                open_dashboard = true;
                open_settings = true;
                expand_uninstall = true;
            }
            _ => {}
        }
    }

    if open_dashboard {
        dashboard::run_dashboard(dashboard::DashboardLaunchOptions {
            open_settings,
            expand_uninstall,
        });
    } else {
        daemon::run_daemon();
    }
}

fn crash_log_path() -> PathBuf {
    config::config_dir().join("crash.log")
}

/// Appends a panic entry to `crash.log`, keeping total size capped at 256 KB.
pub fn append_crash_log(path: &Path, entry: &str) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut buf = std::fs::read(path).unwrap_or_default();
    buf.extend_from_slice(entry.as_bytes());
    if buf.len() > MAX_CRASH_LOG_BYTES {
        let excess = buf.len() - MAX_CRASH_LOG_BYTES;
        let mut kept = &buf[excess..];
        if let Some(nl) = kept.iter().position(|&b| b == b'\n') {
            if nl + 1 < kept.len() {
                kept = &kept[nl + 1..];
            }
        }
        let _ = std::fs::write(path, kept);
    } else {
        let _ = std::fs::write(path, &buf);
    }
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let location = info
            .location()
            .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let msg = if let Some(s) = info.payload().downcast_ref::<&str>() {
            *s
        } else if let Some(s) = info.payload().downcast_ref::<String>() {
            s.as_str()
        } else {
            "panic payload"
        };
        let mode = if std::env::args().any(|a| a == "--dashboard") {
            "dashboard"
        } else {
            "daemon"
        };
        let entry = format!("[unix={ts}] [{mode}] panic at {location}: {msg}\n");
        append_crash_log(&crash_log_path(), &entry);
        default_hook(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_log_truncates_oldest_entries_above_256kb() {
        let dir = std::env::temp_dir().join(format!("netflash_crash_test_{}", std::process::id()));
        let path = dir.join("crash.log");
        let _ = std::fs::remove_dir_all(&dir);

        let filler_line = format!("[unix=1] old {}\n", "x".repeat(200));
        let mut initial = String::new();
        for _ in 0..1400 {
            initial.push_str(&filler_line);
        }
        append_crash_log(&path, &initial);
        append_crash_log(&path, "[unix=999999] latest-panic-sentinel\n");

        let final_bytes = std::fs::read(&path).expect("read capped crash.log");
        assert!(final_bytes.len() <= MAX_CRASH_LOG_BYTES);
        let text = String::from_utf8_lossy(&final_bytes);
        assert!(text.contains("latest-panic-sentinel"));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
