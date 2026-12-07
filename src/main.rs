#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_tracker;
mod config;
mod daemon;
mod dashboard;
mod ipc;
mod taskbar_widget;
mod telemetry;

fn main() {
    let open_dashboard = std::env::args().any(|arg| arg == "--dashboard");
    if open_dashboard {
        dashboard::run_dashboard();
    } else {
        daemon::run_daemon();
    }
}
