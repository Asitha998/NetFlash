use std::fs::{self, File};
use std::io::{self, Read, Write};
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
            Self::PaperWarm => "Warm Paper",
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
        if !self.show_network && !self.show_cpu && !self.show_ram {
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

/// Returns the persistent AppData executable path (`%LOCALAPPDATA%\NetFlash\netflash.exe`).
pub fn installed_exe_path() -> PathBuf {
    if let Some(local_appdata) = std::env::var_os("LOCALAPPDATA") {
        if !local_appdata.is_empty() {
            return PathBuf::from(local_appdata)
                .join("NetFlash")
                .join("netflash.exe");
        }
    }
    config_dir().join("netflash.exe")
}

/// Returns `%LOCALAPPDATA%\NetFlash\portable_origin.txt`.
pub fn portable_origin_file_path() -> PathBuf {
    installed_exe_path().with_file_name("portable_origin.txt")
}

/// Returns `%LOCALAPPDATA%\NetFlash\installed_version.txt`.
pub fn installed_version_file_path() -> PathBuf {
    installed_exe_path().with_file_name("installed_version.txt")
}

/// Returns `%LOCALAPPDATA%\NetFlash\last_update_note.txt`.
pub fn last_update_note_file_path() -> PathBuf {
    installed_exe_path().with_file_name("last_update_note.txt")
}

fn write_text_atomic(path: &Path, content: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = path.with_extension("txt.tmp");
    {
        let mut file = File::create(&tmp_path)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&tmp_path, path)?;
    Ok(())
}

/// Records the portable source executable path when it differs from the AppData executable.
pub fn record_portable_origin_at(
    origin_file: &Path,
    source_exe: &Path,
    installed_exe: &Path,
) -> io::Result<bool> {
    if is_same_exe_path(source_exe, installed_exe) {
        return Ok(false);
    }
    let clean = strip_verbatim_path(source_exe);
    write_text_atomic(origin_file, clean.trim())?;
    Ok(true)
}

/// Reads a previously recorded portable executable path if non-empty.
pub fn load_portable_origin_at(origin_file: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(origin_file).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

pub fn load_portable_origin() -> Option<PathBuf> {
    load_portable_origin_at(&portable_origin_file_path())
}

pub fn clear_portable_origin_at(origin_file: &Path) {
    let _ = fs::remove_file(origin_file);
}

pub fn write_installed_version_at(version_file: &Path, version: &str) -> io::Result<()> {
    let clean = version.trim().trim_start_matches(['v', 'V']);
    write_text_atomic(version_file, clean)
}

pub fn load_installed_version_at(version_file: &Path) -> Option<String> {
    let text = fs::read_to_string(version_file).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

pub fn parse_semver_triple(raw: &str) -> Option<(u64, u64, u64)> {
    let no_v = raw.trim().trim_start_matches(['v', 'V']);
    let base = no_v
        .split_once(['-', '+'])
        .map(|(head, _)| head)
        .unwrap_or(no_v);
    let mut parts = base.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next()?.parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

/// Returns `false` when `installed_exe` exists and `version_file` records a strictly newer
/// version than `launching_version`, preventing stale stray copies from downgrading AppData.
pub fn should_handoff_overwrite_installed(
    launching_version: &str,
    version_file: &Path,
    installed_exe: &Path,
) -> bool {
    if !installed_exe.exists() {
        return true;
    }
    let Some(installed_ver) = load_installed_version_at(version_file) else {
        return true;
    };
    match (
        parse_semver_triple(launching_version),
        parse_semver_triple(&installed_ver),
    ) {
        (Some(cand), Some(inst)) => cand >= inst,
        _ => true,
    }
}

/// Copies `src` to `dst` in AppData and updates version + portable origin tracking files.
pub fn install_to_appdata_with_metadata(
    src: &Path,
    dst: &Path,
    version: &str,
    origin_file: &Path,
    version_file: &Path,
) -> io::Result<()> {
    install_to_appdata_from(src, dst)?;
    let _ = write_installed_version_at(version_file, version);
    let _ = record_portable_origin_at(origin_file, src, dst);
    Ok(())
}

pub fn write_last_update_note(note: &str) {
    let _ = write_text_atomic(&last_update_note_file_path(), note.trim());
}

pub fn take_last_update_note() -> Option<String> {
    let path = last_update_note_file_path();
    let text = fs::read_to_string(&path).ok()?;
    let _ = fs::remove_file(&path);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Removes leftover `.exe.old` and `.exe.new` swap files created during in-place updates
/// across `%LOCALAPPDATA%\NetFlash\`, the running executable's directory, and any recorded portable copy.
pub fn cleanup_old_exe() {
    for base in [
        Some(installed_exe_path()),
        std::env::current_exe().ok(),
        load_portable_origin(),
    ]
    .into_iter()
    .flatten()
    {
        for ext in ["exe.old", "exe.new"] {
            let candidate = base.with_extension(ext);
            if candidate.exists() {
                let _ = fs::remove_file(candidate);
            }
        }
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

fn read_chunk_full(file: &mut File, buf: &mut [u8]) -> io::Result<usize> {
    let mut total = 0;
    while total < buf.len() {
        match file.read(&mut buf[total..]) {
            Ok(0) => break,
            Ok(n) => total += n,
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
    Ok(total)
}

/// Returns `true` if `a` and `b` both exist and have identical byte contents.
pub fn files_identical(a: &Path, b: &Path) -> bool {
    let (Ok(mut fa), Ok(mut fb)) = (File::open(a), File::open(b)) else {
        return false;
    };
    let (Ok(ma), Ok(mb)) = (fa.metadata(), fb.metadata()) else {
        return false;
    };
    if ma.len() != mb.len() {
        return false;
    }

    let mut buf_a = vec![0_u8; 64 * 1024];
    let mut buf_b = vec![0_u8; 64 * 1024];
    loop {
        let Ok(na) = read_chunk_full(&mut fa, &mut buf_a) else {
            return false;
        };
        let Ok(nb) = read_chunk_full(&mut fb, &mut buf_b) else {
            return false;
        };
        if na != nb || buf_a[..na] != buf_b[..nb] {
            return false;
        }
        if na == 0 {
            return true;
        }
    }
}

/// Copies `src` to `dst` safely, rotating any existing binary to `.exe.old`.
pub fn install_to_appdata_from(src: &Path, dst: &Path) -> io::Result<()> {
    if is_same_exe_path(src, dst) || files_identical(src, dst) {
        return Ok(());
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }

    let new_tmp = dst.with_extension("exe.new");
    let old_tmp = dst.with_extension("exe.old");
    let _ = fs::remove_file(&new_tmp);
    let _ = fs::remove_file(&old_tmp);

    fs::copy(src, &new_tmp)?;
    if dst.exists() {
        if let Err(err) = fs::rename(dst, &old_tmp) {
            let _ = fs::remove_file(&new_tmp);
            return Err(err);
        }
    }
    if let Err(err) = fs::rename(&new_tmp, dst) {
        if old_tmp.exists() && !dst.exists() {
            let _ = fs::rename(&old_tmp, dst);
        }
        let _ = fs::remove_file(&new_tmp);
        return Err(err);
    }
    let _ = fs::remove_file(&old_tmp);
    Ok(())
}

/// Formats an executable path into a clean quoted command line for Windows Run entries.
pub fn format_startup_command(exe_path: &Path) -> String {
    let normalized = strip_verbatim_path(exe_path);
    format!("\"{normalized}\"")
}

/// Registers or removes NetFlash from the current user's Windows sign-in Run key.
#[cfg(windows)]
pub fn sync_windows_startup(enabled: bool) -> io::Result<()> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_SZ, RegCloseKey, RegCreateKeyExW,
        RegDeleteValueW, RegSetValueExW,
    };

    const SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0";
    const VALUE_NAME: &str = "NetFlash\0";
    const ERROR_FILE_NOT_FOUND_CODE: u32 = 2;

    let subkey_w: Vec<u16> = SUBKEY.encode_utf16().collect();
    let val_name_w: Vec<u16> = VALUE_NAME.encode_utf16().collect();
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

    let result = if enabled {
        let current_exe = std::env::current_exe()?;
        let target_exe = installed_exe_path();
        install_to_appdata_with_metadata(
            &current_exe,
            &target_exe,
            env!("CARGO_PKG_VERSION"),
            &portable_origin_file_path(),
            &installed_version_file_path(),
        )?;
        let command = format_startup_command(&target_exe);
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
        if set_status == ERROR_SUCCESS {
            clear_startup_approved_flag(&val_name_w);
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(set_status as i32))
        }
    } else {
        let del_status = unsafe { RegDeleteValueW(hkey, val_name_w.as_ptr()) };
        if del_status == ERROR_SUCCESS || del_status == ERROR_FILE_NOT_FOUND_CODE {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(del_status as i32))
        }
    };

    unsafe {
        RegCloseKey(hkey);
    }
    result
}

#[cfg(windows)]
fn clear_startup_approved_flag(val_name_w: &[u16]) {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_WRITE, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
    };

    let subkey_w: Vec<u16> =
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run\0"
            .encode_utf16()
            .collect();
    let mut approved_hkey: HKEY = core::ptr::null_mut();
    let open_status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            subkey_w.as_ptr(),
            0,
            KEY_WRITE,
            &mut approved_hkey,
        )
    };
    if open_status == ERROR_SUCCESS {
        unsafe {
            RegDeleteValueW(approved_hkey, val_name_w.as_ptr());
            RegCloseKey(approved_hkey);
        }
    }
}

#[cfg(not(windows))]
pub fn sync_windows_startup(_enabled: bool) -> io::Result<()> {
    Ok(())
}

/// Checks whether the `NetFlash` Run registry entry is currently present for this user.
#[allow(dead_code)]
#[cfg(windows)]
pub fn is_windows_startup_enabled() -> bool {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
    };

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
    if open_status != ERROR_SUCCESS {
        return false;
    }

    let mut value_type: u32 = 0;
    let mut data_size: u32 = 0;
    let query_status = unsafe {
        RegQueryValueExW(
            hkey,
            val_name_w.as_ptr(),
            core::ptr::null(),
            &mut value_type,
            core::ptr::null_mut(),
            &mut data_size,
        )
    };
    unsafe {
        RegCloseKey(hkey);
    }
    query_status == ERROR_SUCCESS && data_size > 0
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

    #[test]
    fn appdata_install_copies_skips_identical_and_updates_when_changed() {
        let dir = std::env::temp_dir().join(format!("netflash_install_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");

        let src_v1 = dir.join("downloads_v1.exe");
        let src_v2 = dir.join("downloads_v2.exe");
        let dst = dir.join("installed").join("netflash.exe");

        fs::write(&src_v1, b"binary-v1-payload").expect("write v1");
        fs::write(&src_v2, b"binary-v2-updated-payload").expect("write v2");

        // Initial install
        install_to_appdata_from(&src_v1, &dst).expect("install v1");
        assert!(files_identical(&src_v1, &dst));

        // Identical source is a no-op
        install_to_appdata_from(&src_v1, &dst).expect("skip unchanged");
        assert_eq!(fs::read(&dst).expect("read dst"), b"binary-v1-payload");

        // Newer binary updates dst atomically and cleans up temp files
        install_to_appdata_from(&src_v2, &dst).expect("update v2");
        assert!(files_identical(&src_v2, &dst));
        assert!(!dst.with_extension("exe.new").exists());
        assert!(!dst.with_extension("exe.old").exists());

        // Path equivalence normalizes verbatim prefix and slashes
        assert!(is_same_exe_path(
            Path::new(r"\\?\C:/Users/Alice/AppData/Local/NetFlash/netflash.exe"),
            Path::new(r"C:\Users\Alice\AppData\Local\NetFlash\netflash.exe"),
        ));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn portable_origin_records_only_when_different_from_appdata() {
        let dir = std::env::temp_dir().join(format!("netflash_origin_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");

        let origin_file = dir.join("portable_origin.txt");
        let appdata_exe = dir.join("Local").join("netflash.exe");
        let docs_exe = dir.join("Documents").join("netflash.exe");

        // Same path as AppData must not create or overwrite portable_origin.txt.
        assert!(!record_portable_origin_at(&origin_file, &appdata_exe, &appdata_exe).unwrap());
        assert_eq!(load_portable_origin_at(&origin_file), None);

        // External portable path must be recorded cleanly without verbatim prefix.
        assert!(record_portable_origin_at(&origin_file, &docs_exe, &appdata_exe).unwrap());
        assert_eq!(load_portable_origin_at(&origin_file), Some(docs_exe.clone()));

        // Re-running from AppData itself preserves the previously recorded portable origin.
        assert!(!record_portable_origin_at(&origin_file, &appdata_exe, &appdata_exe).unwrap());
        assert_eq!(load_portable_origin_at(&origin_file), Some(docs_exe));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn handoff_refuses_older_version_overwrite_but_allows_newer_or_missing() {
        let dir = std::env::temp_dir().join(format!("netflash_handoff_ver_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");

        let ver_file = dir.join("installed_version.txt");
        let installed_exe = dir.join("netflash.exe");
        fs::write(&installed_exe, b"existing-binary").expect("write installed exe");

        // Missing version file allows handoff.
        assert!(should_handoff_overwrite_installed("0.1.1", &ver_file, &installed_exe));

        // Recorded 0.2.0 blocks older 0.1.1 stray copy, allows equal 0.2.0 or newer 0.2.1.
        write_installed_version_at(&ver_file, "0.2.0").expect("write version");
        assert!(!should_handoff_overwrite_installed("0.1.1", &ver_file, &installed_exe));
        assert!(should_handoff_overwrite_installed("0.2.0", &ver_file, &installed_exe));
        assert!(should_handoff_overwrite_installed("0.2.1", &ver_file, &installed_exe));

        let _ = fs::remove_dir_all(&dir);
    }
}
