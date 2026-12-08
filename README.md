# NetFlash

NetFlash is an ultra-lightweight Windows desktop network and system monitor written in Rust. It pairs a silent Win32 background daemon (native DPI-aware taskbar speed pill and system tray menu) with an on-demand GPU-accelerated [GPUI](https://www.gpui.rs/) (`0.2.2`) visual dashboard compiled into a single portable executable (`netflash.exe`).

## Runtime architecture

NetFlash splits background monitoring from GPU rendering inside one binary so closing the dashboard returns all GPU and UI memory to Windows immediately:

| Mode | Trigger | Stack | Purpose |
|---|---|---|---|
| Background daemon | `netflash.exe` | `windows-sys` + `tray-icon` | Runs the taskbar widget, tray icon, 1 Hz polling ring buffer, persistent logger, and Named Pipe server |
| Visual dashboard | `netflash.exe --dashboard` | `gpui 0.2.2` (DirectX 11 + DirectWrite) | Connects over `\\.\pipe\NetFlashTelemetry` to display live waveforms, history charts, and live-synced settings |

## Features

The taskbar pill and on-demand dashboard provide real-time and historical telemetry:

- **Taskbar speed pill:** Renders live upload and download throughput (upload on top by default, configurable) in a clean monochrome Windows 11 pill next to the system tray with selectable font family, weight (`Regular` default), size, and optional pastel accents; scales with Per-Monitor DPI v2, skips idle GDI repaints, and hides automatically during fullscreen apps.
- **Taskbar hover summary:** Displays today's network totals, optional daily budget progress, CPU and RAM vitals, and top active network apps when hovering the taskbar pill, freeing its surface memory when closed.
- **System tray menu:** Lets you open the dashboard, toggle the taskbar pill, toggle optional **CPU** and **RAM** segments, toggle the hover summary flyout, toggle launch at Windows sign-in (copies `netflash.exe` cleanly into `%LOCALAPPDATA%\NetFlash\` and updates it automatically when newer versions are run), or quit the daemon.
- **Overview view:** Displays live download and upload hero cards, optional daily budget tracker, a smooth Bezier spline waveform, 270-degree GPU radial gauges for CPU and RAM, live per-application network traffic, and an active adapter table.
- **History view:** Switches between **Last Hour (1s)**, **Today (Hourly)**, **7 Days**, and **30 Days** buckets stored in `%APPDATA%\NetFlash\history.jsonl` and `%APPDATA%\NetFlash\app_history.jsonl`, ranks per-application data usage, and exports CSV reports.
- **Settings view:** Persists changes atomically to `%APPDATA%\NetFlash\config.toml` and pushes updates to the running daemon and taskbar widget in real time, including a live pill preview, speed order, font family/weight/size selectors, and controls to reset or disable hover summary and per-app tracking.

## Project structure

Each file in the repository isolates one component of the application or build pipeline:

| Path | Role |
|---|---|
| `Cargo.toml` | Crate manifest (`edition = "2024"`), minimal `windows-sys` features, and stripped LTO release profile |
| `.cargo/config.toml` | Statically links the MSVC C runtime (`+crt-static`) for standalone portability |
| `.github/workflows/build-portable-exe.yml` | Runs `cargo test` and builds `netflash.exe` on `windows-latest` |
| `build.rs` | Procedurally generates and embeds the multi-size minimalist `.ico` resource into `netflash.exe` |
| `build-portable.ps1` | Locates Windows SDK `fxc.exe`, runs tests, and outputs `dist\netflash.exe` locally |
| `src/main.rs` | Routes startup between daemon mode and `--dashboard` mode with `windows_subsystem = "windows"` |
| `src/config.rs` | Manages `AppConfig`, atomic TOML persistence, and the `HKCU\...\Run` startup entry |
| `src/telemetry.rs` | Polls `GetIfTable2`, `GetSystemTimes`, and `GlobalMemoryStatusEx` with zero steady-state allocations |
| `src/app_tracker.rs` | Attributes live and historical network usage across active processes using IP Helper and process I/O counters |
| `src/ipc.rs` | Implements length-prefixed JSON framing over Windows Named Pipes |
| `src/taskbar_widget.rs` | Manages the DPI-aware layered Win32 taskbar window and anti-aliased GDI text composition |
| `src/daemon.rs` | Coordinates the singleton mutex, tray icon, polling thread, pipe server, and dashboard launcher |
| `src/dashboard/` | Implements the Midnight Obsidian theme, GPU charts, and Overview, History, and Settings views |

## Build the portable executable

### Option A: Build with GitHub Actions

Use the included workflow when you don't have Rust or Visual Studio C++ build tools installed locally:

1. Push the repository to GitHub (the workflow runs on pushes to `main` or `master`, or manually from the **Actions** tab).
2. Open the completed **Build Portable Windows Exe** workflow run.
3. Download the `netflash-windows-x64` artifact and run `netflash.exe` directly with no installer.

### Option B: Build locally on Windows

#### Before you begin

1. Open **Visual Studio Installer**, modify **Visual Studio 2022**, and enable the **Desktop development with C++** workload including MSVC build tools and a Windows 10 or Windows 11 SDK (`fxc.exe` and `rc.exe`).
2. Install Rust from [rustup](https://rustup.rs/) with the default `stable-x86_64-pc-windows-msvc` toolchain (`1.85` or newer for Edition `2024`).

#### Run the build script

1. Open PowerShell in the repository root and run the portable build script:

   ```powershell
   .\build-portable.ps1
   ```

2. Confirm that `cargo test` passes and `dist\netflash.exe` is created.
3. Launch `dist\netflash.exe` directly without installing additional files.
