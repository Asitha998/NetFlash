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

- **Taskbar speed pill:** Renders live download and upload throughput next to the Windows system tray, matches Windows light and dark taskbar themes, scales with Per-Monitor DPI v2, and hides automatically when fullscreen applications run.
- **System tray menu:** Lets you open the dashboard, toggle the taskbar pill, toggle optional **CPU** and **RAM** segments, toggle launch at Windows sign-in, or quit the daemon.
- **Overview view:** Displays live download and upload hero cards, an overlaid smooth Bezier spline waveform, 270-degree GPU radial gauges for CPU and physical RAM, and an active network adapter table.
- **History view:** Switches between **Last Hour (1s)**, **Today (Hourly)**, **7 Days**, and **30 Days** buckets stored in `%APPDATA%\NetFlash\history.jsonl`, alongside session CPU and RAM load trends.
- **Settings view:** Persists changes atomically to `%APPDATA%\NetFlash\config.toml` and pushes updates to the running daemon and taskbar widget in real time.

## Project structure

Each file in the repository isolates one component of the application or build pipeline:

| Path | Role |
|---|---|
| `Cargo.toml` | Crate manifest (`edition = "2024"`), minimal `windows-sys` features, and stripped LTO release profile |
| `.cargo/config.toml` | Statically links the MSVC C runtime (`+crt-static`) for standalone portability |
| `.github/workflows/build-portable-exe.yml` | Runs `cargo test` and builds `netflash.exe` on `windows-latest` |
| `build-portable.ps1` | Locates Windows SDK `fxc.exe`, runs tests, and outputs `dist\netflash.exe` locally |
| `src/main.rs` | Routes startup between daemon mode and `--dashboard` mode with `windows_subsystem = "windows"` |
| `src/config.rs` | Manages `AppConfig`, atomic TOML persistence, and the `HKCU\...\Run` startup entry |
| `src/telemetry.rs` | Polls `GetIfTable2`, `GetSystemTimes`, and `GlobalMemoryStatusEx` with zero steady-state allocations |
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
