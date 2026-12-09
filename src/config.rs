use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Taskbar widget visual layout options.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetLayout {
    CompactTwoLine,
    SingleLine,
}

impl Default for WidgetLayout {
    fn default() -> Self {
        Self::CompactTwoLine
    }
}

/// Network throughput display unit formatting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RateUnit {
    BytesPerSec,
    BitsPerSec,
}

impl Default for RateUnit {
    fn default() -> Self {
        Self::BytesPerSec
    }
}

/// Taskbar widget and hover summary color palette aesthetic.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum WidgetColorStyle {
    #[default]
    CleanMonochrome = 0,
    SubtleAccent = 1,
    OledBlack = 2,
    OceanBreeze = 3,
    FrostedLight = 4,
}

impl WidgetColorStyle {
    /// Returns the human-readable Settings label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::CleanMonochrome => "Clean Monochrome",
            Self::SubtleAccent => "Subtle Accents",
            Self::OledBlack => "OLED Black",
            Self::OceanBreeze => "Ocean Breeze",
            Self::FrostedLight => "Frosted Light",
        }
    }
}

/// Dashboard color theme preset supporting dark, OLED black, and light modes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum DashboardTheme {
    #[default]
    ObsidianDark = 0,
    OledBlack = 1,
    MidnightSlate = 2,
    DaylightLight = 3,
    PaperWarm = 4,
}

impl DashboardTheme {
    /// Converts a raw byte index (clamped/defaulting to `ObsidianDark`).
    pub const fn from_u8(val: u8) -> Self {
        match val {
            1 => Self::OledBlack,
            2 => Self::MidnightSlate,
            3 => Self::DaylightLight,
            4 => Self::PaperWarm,
            _ => Self::ObsidianDark,
        }
    }

    /// Returns the human-readable Settings label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::ObsidianDark => "Obsidian Dark",
            Self::OledBlack => "OLED Black",
            Self::MidnightSlate => "Midnight Slate",
            Self::DaylightLight => "Daylight Light",
            Self::PaperWarm => "Paper Warm",
        }
    }
}

/// Font family options for the native Win32 taskbar widget and hover flyout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum TaskbarFont {
    #[default]
    SegoeUi = 0,
    Bahnschrift = 1,
    Consolas = 2,
    CascadiaMono = 3,
}

impl TaskbarFont {
    /// Returns the Windows GDI typeface name.
    pub const fn face_name(self) -> &'static str {
        match self {
            Self::SegoeUi => "Segoe UI",
            Self::Bahnschrift => "Bahnschrift",
            Self::Consolas => "Consolas",
            Self::CascadiaMono => "Cascadia Mono",
        }
    }

    /// Returns the human-readable Settings label.
    pub const fn label(self) -> &'static str {
        self.face_name()
    }
}

/// Font weight options for the native Win32 taskbar widget.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum TaskbarFontWeight {
    Light = 0,
    #[default]
    Regular = 1,
    Medium = 2,
    Semibold = 3,
    Bold = 4,
}

impl TaskbarFontWeight {
    /// Returns the primary Win32 LOGFONT weight for speed and metric values.
    pub const fn gdi_weight(self) -> i32 {
        match self {
            Self::Light => 300,
            Self::Regular => 400,
            Self::Medium => 500,
            Self::Semibold => 600,
            Self::Bold => 700,
        }
    }

    /// Returns a balanced Win32 LOGFONT weight for arrows and secondary labels.
    pub const fn label_gdi_weight(self) -> i32 {
        match self {
            Self::Light => 300,
            Self::Regular => 400,
            Self::Medium => 400,
            Self::Semibold => 500,
            Self::Bold => 500,
        }
    }

    /// Returns the human-readable Settings label.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Regular => "Regular",
            Self::Medium => "Medium",
            Self::Semibold => "Semibold",
            Self::Bold => "Bold",
        }
    }
}

/// Vertical or horizontal ordering of upload vs. download speed rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
#[repr(u8)]
pub enum SpeedRowOrder {
    #[default]
    UploadTop = 0,
    DownloadTop = 1,
}

/// Persistent user configuration stored in `%APPDATA%\NetFlash\config.toml`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub show_taskbar_widget: bool,
    pub show_network: bool,
    pub show_cpu: bool,
    pub show_ram: bool,
    pub show_gpu: bool,
    pub layout: WidgetLayout,
    pub color_style: WidgetColorStyle,
    pub dashboard_theme: DashboardTheme,
    pub speed_order: SpeedRowOrder,
    pub show_hover_flyout: bool,
    pub track_app_usage: bool,
    pub exact_app_tracking: bool,
    pub daily_budget_gb: u32,
    pub rate_unit: RateUnit,
    pub font_family: TaskbarFont,
    pub font_weight: TaskbarFontWeight,
    pub font_size_px: u8,
    pub background_opacity: u8,
    pub auto_hide_fullscreen: bool,
    pub poll_interval_ms: u64,
    pub selected_adapter: Option<String>,
    pub launch_at_startup: bool,
    pub show_prerelease_updates: bool,
    pub suppressed_update_version: Option<String>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            show_taskbar_widget: true,
            show_network: true,
            show_cpu: false,
            show_ram: false,
            show_gpu: false,
            layout: WidgetLayout::CompactTwoLine,
            color_style: WidgetColorStyle::CleanMonochrome,
            dashboard_theme: DashboardTheme::ObsidianDark,
            speed_order: SpeedRowOrder::UploadTop,
            show_hover_flyout: true,
            track_app_usage: true,
            exact_app_tracking: false,
            daily_budget_gb: 0,
            rate_unit: RateUnit::BytesPerSec,
            font_family: TaskbarFont::SegoeUi,
            font_weight: TaskbarFontWeight::Regular,
            font_size_px: 12,
            background_opacity: 82,
            auto_hide_fullscreen: true,
            poll_interval_ms: 1000,
            selected_adapter: None,
            launch_at_startup: false,
            show_prerelease_updates: false,
            suppressed_update_version: None,
        }
    }
}

impl AppConfig {
    /// Clamps numeric fields and normalizes invalid combinations.
    pub fn sanitized(mut self) -> Self {
        self.font_size_px = self.font_size_px.clamp(10, 16);
        self.background_opacity = self.background_opacity.min(100);
        self.daily_budget_gb = self.daily_budget_gb.min(1000);
        self.poll_interval_ms = match self.poll_interval_ms {
            0..=750 => 500,
            751..=1500 => 1000,
            _ => 2000,
        };
        if let Some(ref adapter) = self.selected_adapter {
            if adapter.trim().is_empty() {
                self.selected_adapter = None;
            }
        }
        if let Some(ref suppressed) = self.suppressed_update_version {
            let trimmed = suppressed.trim().to_string();
            self.suppressed_update_version = (!trimmed.is_empty()).then_some(trimmed);
        }
        if !self.show_network && !self.show_cpu && !self.show_ram && !self.show_gpu {
            self.show_network = true;
        }
        self
    }

    /// Loads configuration from `%APPDATA%\NetFlash\config.toml`, returning defaults if missing or invalid.
    pub fn load() -> Self {
        Self::load_from_path(&config_path())
    }

    /// Loads configuration from an explicit file path, returning defaults on error.
    pub fn load_from_path(path: &Path) -> Self {
        let Ok(contents) = fs::read_to_string(path) else {
            return Self::default();
        };
        toml::from_str::<Self>(&contents)
            .map(Self::sanitized)
            .unwrap_or_default()
    }

    /// Saves configuration atomically to `%APPDATA%\NetFlash\config.toml`.
    pub fn save(&self) -> io::Result<()> {
        self.save_to_path(&config_path())
    }

    /// Atomically writes configuration to an explicit path using a sibling temp file.
    pub fn save_to_path(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let clean = self.clone().sanitized();
        let serialized = toml::to_string_pretty(&clean)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;

        let tmp_path = path.with_extension("toml.tmp");
        {
            let mut file = File::create(&tmp_path)?;
            file.write_all(serialized.as_bytes())?;
            file.sync_all()?;
        }
        fs::rename(&tmp_path, path)?;
        Ok(())
    }
}

/// Returns `%APPDATA%\NetFlash` (or executable directory fallback).
pub fn config_dir() -> PathBuf {
    if let Some(appdata) = std::env::var_os("APPDATA") {
        if !appdata.is_empty() {
            return PathBuf::from(appdata).join("NetFlash");
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            return parent.join("NetFlash");
        }
    }
    PathBuf::from("NetFlash")
}

/// Returns the full path to `config.toml`.
pub fn config_path() -> PathBuf {
    config_dir().join("config.toml")
}

/// Returns the full path to `history.jsonl`.
pub fn history_path() -> PathBuf {
    config_dir().join("history.jsonl")
}

/// Returns the full path to `app_history.jsonl`.
pub fn app_history_path() -> PathBuf {
    config_dir().join("app_history.jsonl")
}

/// Returns the legacy `%LOCALAPPDATA%\NetFlash\netflash.exe` path from pre-v0.1.3 versions,
/// if `%LOCALAPPDATA%` is set.
pub fn legacy_appdata_exe_path() -> Option<PathBuf> {
    let local_appdata = std::env::var_os("LOCALAPPDATA")?;
    if local_appdata.is_empty() {
        return None;
    }
    Some(
        PathBuf::from(local_appdata)
            .join("NetFlash")
            .join("netflash.exe"),
    )
}

/// Returns `true` when the currently running executable is located at the legacy
/// `%LOCALAPPDATA%\NetFlash\netflash.exe` path.
pub fn is_running_from_legacy_appdata() -> bool {
    let Ok(cur) = std::env::current_exe() else {
        return false;
    };
    let Some(legacy) = legacy_appdata_exe_path() else {
        return false;
    };
    is_same_exe_path(&cur, &legacy)
}

/// Removes leftover `.exe.old` and `.exe.new` swap files in the specified executable's folder.
pub fn cleanup_old_exe_at(exe_path: &Path) {
    for ext in ["exe.old", "exe.new"] {
        let candidate = exe_path.with_extension(ext);
        if candidate.exists() {
            let _ = fs::remove_file(candidate);
        }
    }
}

/// Removes leftover `.exe.old` and `.exe.new` swap files created during in-place updates
/// in the running executable's own directory.
pub fn cleanup_old_exe() {
    if let Ok(exe_path) = std::env::current_exe() {
        cleanup_old_exe_at(&exe_path);
    }
}

/// Strips Windows verbatim prefixes (`\\?\` / `\\?\UNC\`) for readable CLI and registry paths.
pub fn strip_verbatim_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    raw.strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{rest}"))
        .or_else(|| raw.strip_prefix(r"\\?\").map(ToString::to_string))
        .unwrap_or_else(|| raw.into_owned())
}

fn normalize_exe_path(path: &Path) -> String {
    let stripped = strip_verbatim_path(path);
    let unified = stripped.replace('/', "\\");
    let trimmed = unified.trim_end_matches('\\');
    if cfg!(windows) {
        trimmed.to_lowercase()
    } else {
        trimmed.to_string()
    }
}

/// Returns `true` when two paths refer to the same executable location.
pub fn is_same_exe_path(a: &Path, b: &Path) -> bool {
    normalize_exe_path(a) == normalize_exe_path(b)
}

/// Formats an executable path into a clean quoted command line for Windows Run entries.
pub fn format_startup_command(exe_path: &Path) -> String {
    let normalized = strip_verbatim_path(exe_path);
    format!("\"{normalized}\"")
}

/// Abstraction over `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\NetFlash` so startup
/// sync, self-healing, and migration can be tested without touching the host registry.
pub trait StartupRegistry {
    fn read_run_value(&self) -> io::Result<Option<String>>;
    fn write_run_value(&mut self, command: &str) -> io::Result<()>;
    fn delete_run_value(&mut self) -> io::Result<()>;
}

#[cfg(windows)]
struct WindowsStartupRegistry;

#[cfg(windows)]
impl StartupRegistry for WindowsStartupRegistry {
    fn read_run_value(&self) -> io::Result<Option<String>> {
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
        };

        const ERROR_FILE_NOT_FOUND_CODE: u32 = 2;
        let subkey_w: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
            .encode_utf16()
            .collect();
        let val_name_w: Vec<u16> = "NetFlash\0".encode_utf16().collect();
        let mut hkey: HKEY = core::ptr::null_mut();

        let open_status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey_w.as_ptr(),
                0,
                KEY_READ,
                &mut hkey,
            )
        };
        if open_status == ERROR_FILE_NOT_FOUND_CODE {
            return Ok(None);
        }
        if open_status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(open_status as i32));
        }

        let mut value_type: u32 = 0;
        let mut data_size: u32 = 0;
        let size_status = unsafe {
            RegQueryValueExW(
                hkey,
                val_name_w.as_ptr(),
                core::ptr::null(),
                &mut value_type,
                core::ptr::null_mut(),
                &mut data_size,
            )
        };
        if size_status == ERROR_FILE_NOT_FOUND_CODE {
            unsafe { RegCloseKey(hkey) };
            return Ok(None);
        }
        if size_status != ERROR_SUCCESS {
            unsafe { RegCloseKey(hkey) };
            return Err(io::Error::from_raw_os_error(size_status as i32));
        }
        if data_size == 0 || value_type != REG_SZ {
            unsafe { RegCloseKey(hkey) };
            return Ok(None);
        }

        let mut buf: Vec<u16> = vec![0_u16; (data_size as usize).div_ceil(2)];
        let mut actual_size = (buf.len() * core::mem::size_of::<u16>()) as u32;
        let read_status = unsafe {
            RegQueryValueExW(
                hkey,
                val_name_w.as_ptr(),
                core::ptr::null(),
                &mut value_type,
                buf.as_mut_ptr().cast(),
                &mut actual_size,
            )
        };
        unsafe { RegCloseKey(hkey) };

        if read_status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(read_status as i32));
        }
        let unit_len = (actual_size as usize / 2).min(buf.len());
        let decoded = String::from_utf16_lossy(&buf[..unit_len]);
        Ok(Some(decoded.trim_end_matches('\0').to_string()))
    }

    fn write_run_value(&mut self, command: &str) -> io::Result<()> {
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_SZ, RegCloseKey, RegCreateKeyExW,
            RegSetValueExW,
        };

        let subkey_w: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
            .encode_utf16()
            .collect();
        let val_name_w: Vec<u16> = "NetFlash\0".encode_utf16().collect();
        let mut hkey: HKEY = core::ptr::null_mut();

        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                subkey_w.as_ptr(),
                0,
                core::ptr::null_mut(),
                0,
                KEY_WRITE,
                core::ptr::null(),
                &mut hkey,
                core::ptr::null_mut(),
            )
        };
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }

        let mut wide: Vec<u16> = command.encode_utf16().collect();
        wide.push(0);
        let byte_len = (wide.len() * core::mem::size_of::<u16>()) as u32;
        let set_status = unsafe {
            RegSetValueExW(
                hkey,
                val_name_w.as_ptr(),
                0,
                REG_SZ,
                wide.as_ptr().cast(),
                byte_len,
            )
        };
        unsafe { RegCloseKey(hkey) };

        if set_status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(set_status as i32))
        }
    }

    fn delete_run_value(&mut self) -> io::Result<()> {
        use windows_sys::Win32::Foundation::ERROR_SUCCESS;
        use windows_sys::Win32::System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_WRITE, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
        };

        const ERROR_FILE_NOT_FOUND_CODE: u32 = 2;
        let subkey_w: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0"
            .encode_utf16()
            .collect();
        let val_name_w: Vec<u16> = "NetFlash\0".encode_utf16().collect();
        let mut hkey: HKEY = core::ptr::null_mut();

        let open_status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey_w.as_ptr(),
                0,
                KEY_WRITE,
                &mut hkey,
            )
        };
        if open_status == ERROR_FILE_NOT_FOUND_CODE {
            return Ok(());
        }
        if open_status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(open_status as i32));
        }

        let del_status = unsafe { RegDeleteValueW(hkey, val_name_w.as_ptr()) };
        unsafe { RegCloseKey(hkey) };

        if del_status == ERROR_SUCCESS || del_status == ERROR_FILE_NOT_FOUND_CODE {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(del_status as i32))
        }
    }
}

/// Registers or removes the current running executable in the user's Windows Run key
/// without touching `StartupApproved`.
pub fn sync_windows_startup_with(
    enabled: bool,
    current_exe: &Path,
    reg: &mut dyn StartupRegistry,
) -> io::Result<()> {
    if enabled {
        let command = format_startup_command(current_exe);
        reg.write_run_value(&command)
    } else {
        reg.delete_run_value()
    }
}

/// Registers or removes NetFlash from `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
#[cfg(windows)]
pub fn sync_windows_startup(enabled: bool) -> io::Result<()> {
    let mut reg = WindowsStartupRegistry;
    if enabled {
        let current_exe = std::env::current_exe()?;
        sync_windows_startup_with(true, &current_exe, &mut reg)
    } else {
        reg.delete_run_value()
    }
}

#[cfg(not(windows))]
pub fn sync_windows_startup(_enabled: bool) -> io::Result<()> {
    Ok(())
}

/// If `launch_at_startup` is `true`, verifies the Run value points to `current_exe` using one
/// registry read and at most one write, leaving it untouched when `false`.
pub fn self_heal_startup_entry_with(
    launch_at_startup: bool,
    current_exe: &Path,
    reg: &mut dyn StartupRegistry,
) -> io::Result<bool> {
    if !launch_at_startup {
        return Ok(false);
    }
    let expected = format_startup_command(current_exe);
    let existing = reg.read_run_value()?;
    let matches = existing.as_deref().is_some_and(|val| {
        if cfg!(windows) {
            val.eq_ignore_ascii_case(&expected)
        } else {
            val == expected
        }
    });
    if matches {
        return Ok(false);
    }
    reg.write_run_value(&expected)?;
    Ok(true)
}

#[cfg(windows)]
pub fn self_heal_startup_entry(launch_at_startup: bool) -> io::Result<bool> {
    if !launch_at_startup {
        return Ok(false);
    }
    let current_exe = std::env::current_exe()?;
    let mut reg = WindowsStartupRegistry;
    self_heal_startup_entry_with(true, &current_exe, &mut reg)
}

#[cfg(not(windows))]
pub fn self_heal_startup_entry(_launch_at_startup: bool) -> io::Result<bool> {
    Ok(false)
}

/// Outcome of the one-time cleanup/migration from pre-v0.1.3 `%LOCALAPPDATA%\NetFlash` copies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacyAppDataState {
    Clean,
    CleanedLeftover,
    RunningFromLegacyAppData,
}

const LEGACY_HELPER_FILES: [&str; 5] = [
    "netflash.exe.old",
    "netflash.exe.new",
    "portable_origin.txt",
    "installed_version.txt",
    "last_update_note.txt",
];

/// Deletes a leftover pre-v0.1.3 AppData copy when running from a user-chosen folder,
/// or reports `RunningFromLegacyAppData` without deleting the running binary.
pub fn migrate_legacy_appdata_with(
    current_exe: &Path,
    legacy_exe: &Path,
    launch_at_startup: bool,
    reg: &mut dyn StartupRegistry,
) -> LegacyAppDataState {
    if is_same_exe_path(current_exe, legacy_exe) {
        return LegacyAppDataState::RunningFromLegacyAppData;
    }
    let Some(legacy_dir) = legacy_exe.parent() else {
        return LegacyAppDataState::Clean;
    };
    let has_leftover = legacy_exe.exists()
        || LEGACY_HELPER_FILES
            .iter()
            .any(|name| legacy_dir.join(name).exists());
    if !has_leftover {
        return LegacyAppDataState::Clean;
    }

    let _ = fs::remove_file(legacy_exe);
    for name in LEGACY_HELPER_FILES {
        let _ = fs::remove_file(legacy_dir.join(name));
    }
    let _ = fs::remove_dir(legacy_dir);

    if launch_at_startup {
        let _ = self_heal_startup_entry_with(true, current_exe, reg);
    }
    LegacyAppDataState::CleanedLeftover
}

/// Runs one-time migration from `%LOCALAPPDATA%\NetFlash\netflash.exe` when applicable.
pub fn migrate_legacy_appdata(launch_at_startup: bool) -> LegacyAppDataState {
    let (Ok(current_exe), Some(legacy_exe)) = (std::env::current_exe(), legacy_appdata_exe_path())
    else {
        return LegacyAppDataState::Clean;
    };
    #[cfg(windows)]
    {
        let mut reg = WindowsStartupRegistry;
        migrate_legacy_appdata_with(&current_exe, &legacy_exe, launch_at_startup, &mut reg)
    }
    #[cfg(not(windows))]
    {
        struct NoopReg;
        impl StartupRegistry for NoopReg {
            fn read_run_value(&self) -> io::Result<Option<String>> {
                Ok(None)
            }
            fn write_run_value(&mut self, _: &str) -> io::Result<()> {
                Ok(())
            }
            fn delete_run_value(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut reg = NoopReg;
        migrate_legacy_appdata_with(&current_exe, &legacy_exe, launch_at_startup, &mut reg)
    }
}

#[allow(dead_code)]
#[cfg(windows)]
pub fn is_windows_startup_enabled() -> bool {
    WindowsStartupRegistry
        .read_run_value()
        .ok()
        .flatten()
        .is_some()
}

#[allow(dead_code)]
#[cfg(not(windows))]
pub fn is_windows_startup_enabled() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_matches_spec() {
        let cfg = AppConfig::default();
        assert!(cfg.show_taskbar_widget);
        assert!(cfg.show_network);
        assert!(!cfg.show_cpu);
        assert!(!cfg.show_ram);
        assert!(!cfg.show_gpu);
        assert_eq!(cfg.layout, WidgetLayout::CompactTwoLine);
        assert_eq!(cfg.color_style, WidgetColorStyle::CleanMonochrome);
        assert_eq!(cfg.dashboard_theme, DashboardTheme::ObsidianDark);
        assert_eq!(cfg.speed_order, SpeedRowOrder::UploadTop);
        assert!(cfg.show_hover_flyout);
        assert!(cfg.track_app_usage);
        assert!(!cfg.exact_app_tracking);
        assert_eq!(cfg.daily_budget_gb, 0);
        assert_eq!(cfg.rate_unit, RateUnit::BytesPerSec);
        assert_eq!(cfg.font_family, TaskbarFont::SegoeUi);
        assert_eq!(cfg.font_weight, TaskbarFontWeight::Regular);
        assert_eq!(cfg.poll_interval_ms, 1000);
        assert!(cfg.auto_hide_fullscreen);
        assert_eq!(cfg.selected_adapter, None);
        assert!(!cfg.launch_at_startup);
        assert!(!cfg.show_prerelease_updates);
        assert_eq!(cfg.suppressed_update_version, None);
    }

    #[test]
    fn sanitized_clamps_bounds_and_normalizes_interval() {
        let cfg = AppConfig {
            show_network: false,
            show_cpu: false,
            show_ram: false,
            show_gpu: false,
            font_size_px: 30,
            background_opacity: 200,
            daily_budget_gb: 5000,
            poll_interval_ms: 250,
            selected_adapter: Some("   ".to_string()),
            suppressed_update_version: Some("   ".to_string()),
            ..AppConfig::default()
        }
        .sanitized();

        assert!(cfg.show_network);
        assert_eq!(cfg.font_size_px, 16);
        assert_eq!(cfg.background_opacity, 100);
        assert_eq!(cfg.daily_budget_gb, 1000);
        assert_eq!(cfg.poll_interval_ms, 500);
        assert_eq!(cfg.selected_adapter, None);
        assert_eq!(cfg.suppressed_update_version, None);
    }

    #[test]
    fn config_round_trip_atomic_save_and_load() {
        let dir = std::env::temp_dir().join(format!("netflash_cfg_test_{}", std::process::id()));
        let path = dir.join("config.toml");

        let original = AppConfig {
            show_taskbar_widget: false,
            show_network: true,
            show_cpu: true,
            show_ram: true,
            show_gpu: true,
            layout: WidgetLayout::SingleLine,
            color_style: WidgetColorStyle::OceanBreeze,
            dashboard_theme: DashboardTheme::DaylightLight,
            speed_order: SpeedRowOrder::DownloadTop,
            show_hover_flyout: false,
            track_app_usage: false,
            exact_app_tracking: true,
            daily_budget_gb: 25,
            rate_unit: RateUnit::BitsPerSec,
            font_family: TaskbarFont::CascadiaMono,
            font_weight: TaskbarFontWeight::Semibold,
            font_size_px: 14,
            background_opacity: 60,
            auto_hide_fullscreen: false,
            poll_interval_ms: 500,
            selected_adapter: Some("Ethernet".to_string()),
            launch_at_startup: true,
            show_prerelease_updates: true,
            suppressed_update_version: Some("v0.2.0".to_string()),
        };

        original.save_to_path(&path).expect("save config");
        let loaded = AppConfig::load_from_path(&path);
        assert_eq!(loaded, original);

        // Verify legacy TOML without font/weight/speed_order/updater fields loads cleanly with defaults.
        let legacy_toml = "show_taskbar_widget = true\nfont_size_px = 13\n";
        fs::write(&path, legacy_toml).expect("write legacy config");
        let legacy_loaded = AppConfig::load_from_path(&path);
        assert_eq!(legacy_loaded.font_size_px, 13);
        assert_eq!(legacy_loaded.font_family, TaskbarFont::SegoeUi);
        assert_eq!(legacy_loaded.font_weight, TaskbarFontWeight::Regular);
        assert_eq!(legacy_loaded.speed_order, SpeedRowOrder::UploadTop);
        assert_eq!(legacy_loaded.color_style, WidgetColorStyle::CleanMonochrome);
        assert_eq!(legacy_loaded.dashboard_theme, DashboardTheme::ObsidianDark);
        assert!(!legacy_loaded.exact_app_tracking);
        assert!(!legacy_loaded.show_gpu);
        assert!(!legacy_loaded.show_prerelease_updates);
        assert_eq!(legacy_loaded.suppressed_update_version, None);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn startup_command_strips_verbatim_prefix_and_quotes_spaces() {
        let normal = format_startup_command(Path::new(r"C:\Program Files\NetFlash\netflash.exe"));
        assert_eq!(normal, r#""C:\Program Files\NetFlash\netflash.exe""#);

        let verbatim = format_startup_command(Path::new(r"\\?\C:\Users\Test User\netflash.exe"));
        assert_eq!(verbatim, r#""C:\Users\Test User\netflash.exe""#);

        let unc = format_startup_command(Path::new(r"\\?\UNC\server\share\netflash.exe"));
        assert_eq!(unc, r#""\\server\share\netflash.exe""#);
    }

    struct MockStartupRegistry {
        run_value: Option<String>,
        startup_approved_value: Option<Vec<u8>>,
        reads: usize,
        writes: usize,
        deletes: usize,
    }

    impl MockStartupRegistry {
        fn new(initial: Option<&str>, approved: Option<Vec<u8>>) -> Self {
            Self {
                run_value: initial.map(ToString::to_string),
                startup_approved_value: approved,
                reads: 0,
                writes: 0,
                deletes: 0,
            }
        }
    }

    impl StartupRegistry for MockStartupRegistry {
        fn read_run_value(&self) -> io::Result<Option<String>> {
            Ok(self.run_value.clone())
        }

        fn write_run_value(&mut self, command: &str) -> io::Result<()> {
            self.writes += 1;
            self.run_value = Some(command.to_string());
            Ok(())
        }

        fn delete_run_value(&mut self) -> io::Result<()> {
            self.deletes += 1;
            self.run_value = None;
            Ok(())
        }
    }

    struct CountingStartupRegistry {
        inner: std::cell::RefCell<MockStartupRegistry>,
    }

    impl CountingStartupRegistry {
        fn new(initial: Option<&str>, approved: Option<Vec<u8>>) -> Self {
            Self {
                inner: std::cell::RefCell::new(MockStartupRegistry::new(initial, approved)),
            }
        }
    }

    impl StartupRegistry for CountingStartupRegistry {
        fn read_run_value(&self) -> io::Result<Option<String>> {
            let mut inner = self.inner.borrow_mut();
            inner.reads += 1;
            Ok(inner.run_value.clone())
        }

        fn write_run_value(&mut self, command: &str) -> io::Result<()> {
            self.inner.get_mut().write_run_value(command)
        }

        fn delete_run_value(&mut self) -> io::Result<()> {
            self.inner.get_mut().delete_run_value()
        }
    }

    #[test]
    fn startup_self_heal_rewrites_moved_exe_and_skips_when_unchanged() {
        let moved_exe = Path::new(r"\\?\D:\Apps\NetFlash\netflash.exe");
        let old_cmd = r#""C:\Users\Alice\Downloads\netflash.exe""#;
        let mut reg = CountingStartupRegistry::new(Some(old_cmd), Some(vec![3, 0, 0, 0]));

        // Moved path triggers 1 read and 1 write.
        assert!(self_heal_startup_entry_with(true, moved_exe, &mut reg).unwrap());
        {
            let state = reg.inner.borrow();
            assert_eq!(state.reads, 1);
            assert_eq!(state.writes, 1);
            assert_eq!(
                state.run_value.as_deref(),
                Some(r#""D:\Apps\NetFlash\netflash.exe""#)
            );
            assert_eq!(state.startup_approved_value, Some(vec![3, 0, 0, 0]));
        }

        // Unchanged path does 1 read and 0 writes.
        assert!(!self_heal_startup_entry_with(true, moved_exe, &mut reg).unwrap());
        let state = reg.inner.borrow();
        assert_eq!(state.reads, 2);
        assert_eq!(state.writes, 1);
    }

    #[test]
    fn startup_self_heal_does_nothing_when_disabled() {
        let exe = Path::new(r"D:\Apps\NetFlash\netflash.exe");
        let mut reg = CountingStartupRegistry::new(None, Some(vec![3, 0, 0, 0]));

        assert!(!self_heal_startup_entry_with(false, exe, &mut reg).unwrap());
        let state = reg.inner.borrow();
        assert_eq!(state.reads, 0);
        assert_eq!(state.writes, 0);
        assert_eq!(state.run_value, None);
    }

    #[test]
    fn startup_sync_uses_running_exe_and_leaves_startup_approved_untouched() {
        let exe = Path::new(r"D:\Portable Tools\netflash.exe");
        let approved = vec![3, 0, 0, 0, 1, 2, 3, 4];
        let mut reg = CountingStartupRegistry::new(None, Some(approved.clone()));

        sync_windows_startup_with(true, exe, &mut reg).expect("enable startup");
        assert_eq!(
            reg.inner.borrow().run_value.as_deref(),
            Some(r#""D:\Portable Tools\netflash.exe""#)
        );
        assert_eq!(reg.inner.borrow().startup_approved_value, Some(approved.clone()));

        sync_windows_startup_with(false, exe, &mut reg).expect("disable startup");
        assert_eq!(reg.inner.borrow().run_value, None);
        assert_eq!(reg.inner.borrow().deletes, 1);
        assert_eq!(reg.inner.borrow().startup_approved_value, Some(approved));
    }

    #[test]
    fn legacy_appdata_migration_cleans_leftover_and_preserves_running_copy() {
        let dir = std::env::temp_dir().join(format!("netflash_migrate_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let legacy_dir = dir.join("LocalAppData").join("NetFlash");
        let tools_dir = dir.join("Tools");
        fs::create_dir_all(&legacy_dir).expect("create legacy dir");
        fs::create_dir_all(&tools_dir).expect("create tools dir");

        let legacy_exe = legacy_dir.join("netflash.exe");
        let legacy_old = legacy_dir.join("netflash.exe.old");
        let legacy_origin = legacy_dir.join("portable_origin.txt");
        let legacy_ver = legacy_dir.join("installed_version.txt");
        let legacy_note = legacy_dir.join("last_update_note.txt");
        let running_exe = tools_dir.join("netflash.exe");

        fs::write(&legacy_exe, b"old-appdata-exe").unwrap();
        fs::write(&legacy_old, b"old-swap").unwrap();
        fs::write(&legacy_origin, "D:\\Tools\\netflash.exe").unwrap();
        fs::write(&legacy_ver, "0.1.2").unwrap();
        fs::write(&legacy_note, "Updated").unwrap();
        fs::write(&running_exe, b"current-portable-exe").unwrap();

        let mut reg = CountingStartupRegistry::new(
            Some(&format_startup_command(&legacy_exe)),
            None,
        );

        // If running from legacy AppData itself, do not delete anything.
        let same_state = migrate_legacy_appdata_with(&legacy_exe, &legacy_exe, true, &mut reg);
        assert_eq!(same_state, LegacyAppDataState::RunningFromLegacyAppData);
        assert!(legacy_exe.exists());

        // When running from Tools, clean leftover AppData files and rewrite Run entry.
        let cleaned = migrate_legacy_appdata_with(&running_exe, &legacy_exe, true, &mut reg);
        assert_eq!(cleaned, LegacyAppDataState::CleanedLeftover);
        assert!(!legacy_exe.exists());
        assert!(!legacy_old.exists());
        assert!(!legacy_origin.exists());
        assert!(!legacy_ver.exists());
        assert!(!legacy_note.exists());
        assert!(running_exe.exists());
        assert_eq!(
            reg.inner.borrow().run_value.as_deref(),
            Some(format_startup_command(&running_exe).as_str())
        );

        // Second run sees clean state.
        assert_eq!(
            migrate_legacy_appdata_with(&running_exe, &legacy_exe, true, &mut reg),
            LegacyAppDataState::Clean
        );

        let _ = fs::remove_dir_all(&dir);
    }
}
