use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;

use crate::config::{self, AppConfig};
use crate::ipc::{self, IpcRequest};

pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

const RELEASES_API_URL: &str =
    "https://api.github.com/repos/Asitha998/NetFlash/releases?per_page=15";
const ALLOWED_DOWNLOAD_PREFIX: &str =
    "https://github.com/Asitha998/NetFlash/releases/download/";
const MAX_DISPLAY_RELEASES: usize = 10;

/// Parsed numeric SemVer triple (`major.minor.patch`) used for ordering releases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

/// Verified GitHub release metadata displayed in Settings -> Updates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub tag_name: String,
    pub version: SemVer,
    pub published_date: String,
    pub prerelease: bool,
    pub exe_url: Option<String>,
    pub sha256_url: Option<String>,
}

impl ReleaseInfo {
    /// Returns `true` only when both `netflash.exe` and `netflash.exe.sha256` pass URL validation.
    pub fn is_installable(&self) -> bool {
        self.exe_url.is_some() && self.sha256_url.is_some()
    }
}

/// Live UI status of the manual dashboard updater.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate,
    Available(String),
    Installing(String),
    Error(String),
}

#[derive(Deserialize)]
struct RawGithubAsset {
    name: String,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct RawGithubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<RawGithubAsset>,
}

/// Parses `vX.Y.Z` or `X.Y.Z` (ignoring optional `-prerelease` / `+build` suffixes).
pub fn parse_semver(tag: &str) -> Option<SemVer> {
    let trimmed = tag.trim();
    let no_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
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
    Some(SemVer {
        major,
        minor,
        patch,
    })
}

pub fn current_semver() -> SemVer {
    parse_semver(CURRENT_VERSION).unwrap_or(SemVer {
        major: 0,
        minor: 0,
        patch: 0,
    })
}

/// Enforces the hardcoded HTTPS `Asitha998/NetFlash` release-asset allowlist.
pub fn is_allowed_download_url(url: &str) -> bool {
    if !url.starts_with(ALLOWED_DOWNLOAD_PREFIX) {
        return false;
    }
    if url.len() <= ALLOWED_DOWNLOAD_PREFIX.len() {
        return false;
    }
    !url.chars()
        .any(|ch| ch.is_whitespace() || ch.is_control() || matches!(ch, '"' | '\'' | '\\'))
}

/// Parses GitHub Releases JSON into at most `10` recent eligible releases.
pub fn parse_github_releases(
    json: &str,
    include_prereleases: bool,
) -> Result<Vec<ReleaseInfo>, String> {
    let raw_list: Vec<RawGithubRelease> =
        serde_json::from_str(json).map_err(|e| format!("Invalid GitHub release JSON: {e}"))?;

    let mut out = Vec::with_capacity(MAX_DISPLAY_RELEASES);
    for raw in raw_list {
        if raw.draft {
            continue;
        }
        if raw.prerelease && !include_prereleases {
            continue;
        }
        let Some(version) = parse_semver(&raw.tag_name) else {
            continue;
        };

        let mut exe_url = None;
        let mut sha256_url = None;
        for asset in raw.assets {
            if asset.name.eq_ignore_ascii_case("netflash.exe")
                && is_allowed_download_url(&asset.browser_download_url)
            {
                exe_url = Some(asset.browser_download_url);
            } else if asset.name.eq_ignore_ascii_case("netflash.exe.sha256")
                && is_allowed_download_url(&asset.browser_download_url)
            {
                sha256_url = Some(asset.browser_download_url);
            }
        }

        let published_date = raw
            .published_at
            .as_deref()
            .and_then(|s| s.get(..10))
            .unwrap_or("—")
            .to_string();

        out.push(ReleaseInfo {
            tag_name: raw.tag_name,
            version,
            published_date,
            prerelease: raw.prerelease,
            exe_url,
            sha256_url,
        });
        if out.len() >= MAX_DISPLAY_RELEASES {
            break;
        }
    }
    Ok(out)
}

/// Returns the newest installable stable release newer than `current`, unless suppressed.
pub fn latest_available_update<'a>(
    releases: &'a [ReleaseInfo],
    current: SemVer,
    suppressed: Option<&str>,
) -> Option<&'a ReleaseInfo> {
    if suppressed.is_some_and(|s| !s.trim().is_empty()) {
        return None;
    }
    releases
        .iter()
        .filter(|rel| !rel.prerelease && rel.is_installable() && rel.version > current)
        .max_by_key(|rel| rel.version)
}

/// Parses a `<64-hex-chars>  netflash.exe` checksum string and returns lowercase hex.
pub fn parse_sha256_checksum(text: &str) -> Result<String, String> {
    let token = text
        .split_whitespace()
        .next()
        .ok_or_else(|| "Checksum file was empty".to_string())?;
    if token.len() != 64 || !token.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Checksum file did not contain a valid 64-character SHA-256 hex digest".to_string());
    }
    Ok(token.to_ascii_lowercase())
}

/// Pure-Rust FIPS 180-4 SHA-256 streaming hasher (zero external crate dependencies).
pub struct Sha256 {
    state: [u32; 8],
    total_bits: u64,
    buf: [u8; 64],
    buf_len: usize,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    const H_INIT: [u32; 8] = [
        0x6a09_e667, 0xbb67_ae85, 0x3c6e_f372, 0xa54f_f53a, 0x510e_527f, 0x9b05_688c, 0x1f83_d9ab,
        0x5be0_cd19,
    ];

    const K: [u32; 64] = [
        0x428a_2f98, 0x7137_4491, 0xb5c0_fbcf, 0xe9b5_dba5, 0x3956_c25b, 0x59f1_11f1, 0x923f_82a4,
        0xab1c_5ed5, 0xd807_aa98, 0x1283_5b01, 0x2431_85be, 0x550c_7dc3, 0x72be_5d74, 0x80de_b1fe,
        0x9bdc_06a7, 0xc19b_f174, 0xe49b_69c1, 0xefbe_4786, 0x0fc1_9dc6, 0x240c_a1cc, 0x2de9_2c6f,
        0x4a74_84aa, 0x5cb0_a9dc, 0x76f9_88da, 0x983e_5152, 0xa831_c66d, 0xb003_27c8, 0xbf59_7fc7,
        0xc6e0_0bf3, 0xd5a7_9147, 0x06ca_6351, 0x1429_2967, 0x27b7_0a85, 0x2e1b_2138, 0x4d2c_6dfc,
        0x5338_0d13, 0x650a_7354, 0x766a_0abb, 0x81c2_c92e, 0x9272_2c85, 0xa2bf_e8a1, 0xa81a_664b,
        0xc24b_8b70, 0xc76c_51a3, 0xd192_e819, 0xd699_0624, 0xf40e_3585, 0x106a_a070, 0x19a4_c116,
        0x1e37_6c08, 0x2748_774c, 0x34b0_bcb5, 0x391c_0cb3, 0x4ed8_aa4a, 0x5b9c_ca4f, 0x682e_6ff3,
        0x748f_82ee, 0x78a5_636f, 0x84c8_7814, 0x8cc7_0208, 0x90be_fffa, 0xa450_6ceb, 0xbef9_a3f7,
        0xc671_78f2,
    ];

    pub fn new() -> Self {
        Self {
            state: Self::H_INIT,
            total_bits: 0,
            buf: [0_u8; 64],
            buf_len: 0,
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total_bits = self.total_bits.wrapping_add((data.len() as u64) * 8);
        if self.buf_len > 0 {
            let need = 64 - self.buf_len;
            let take = need.min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let block: &[u8; 64] = data[..64].try_into().unwrap();
            self.compress(block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    pub fn finalize(mut self) -> [u8; 32] {
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..64].fill(0);
            let block = self.buf;
            self.compress(&block);
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&self.total_bits.to_be_bytes());
        let block = self.buf;
        self.compress(&block);

        let mut digest = [0_u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            digest[i * 4..(i + 1) * 4].copy_from_slice(&word.to_be_bytes());
        }
        digest
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0_u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[i * 4..(i + 1) * 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(Self::K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        let vars = [a, b, c, d, e, f, g, h];
        for (idx, val) in vars.into_iter().enumerate() {
            self.state[idx] = self.state[idx].wrapping_add(val);
        }
    }
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    bytes_to_lower_hex(&hasher.finalize())
}

pub fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("Failed to open downloaded file: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0_u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| format!("Failed to read downloaded file: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(bytes_to_lower_hex(&hasher.finalize()))
}

fn bytes_to_lower_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn configure_hidden_command(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

fn run_curl_stdout(args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("curl.exe");
    configure_hidden_command(&mut cmd);
    let output = cmd
        .args(args)
        .output()
        .map_err(|e| format!("Failed to launch curl.exe: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("curl.exe exited with status {}", output.status)
        } else {
            stderr
        });
    }
    String::from_utf8(output.stdout).map_err(|e| format!("Invalid UTF-8 response: {e}"))
}

/// Fetches up to 10 eligible GitHub releases for `Asitha998/NetFlash` via `curl.exe`.
pub fn fetch_releases(include_prereleases: bool) -> Result<Vec<ReleaseInfo>, String> {
    let ua = format!("NetFlash/{CURRENT_VERSION}");
    let json = run_curl_stdout(&[
        "--fail",
        "--silent",
        "--show-error",
        "--location",
        "--proto",
        "=https",
        "--tlsv1.2",
        "--max-time",
        "20",
        "-A",
        &ua,
        "-H",
        "Accept: application/vnd.github+json",
        RELEASES_API_URL,
    ])?;
    parse_github_releases(&json, include_prereleases)
}

fn download_verified_url(url: &str, dest: &Path) -> Result<(), String> {
    if !is_allowed_download_url(url) {
        return Err(format!("Blocked non-allowlisted download URL: {url}"));
    }
    let ua = format!("NetFlash/{CURRENT_VERSION}");
    let dest_str = dest
        .to_str()
        .ok_or_else(|| "Destination path is not valid UTF-8".to_string())?;
    let mut cmd = Command::new("curl.exe");
    configure_hidden_command(&mut cmd);
    let output = cmd
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--proto",
            "=https",
            "--tlsv1.2",
            "--max-time",
            "120",
            "-A",
            &ua,
            "-o",
            dest_str,
            url,
        ])
        .output()
        .map_err(|e| format!("Failed to run curl.exe download: {e}"))?;
    if !output.status.success() {
        let _ = fs::remove_file(dest);
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("Download failed with status {}", output.status)
        } else {
            stderr
        });
    }
    Ok(())
}

/// Verifies that the executable's directory can be written before starting a download.
pub fn check_dir_writable(dir: &Path) -> Result<(), String> {
    let probe = dir.join(format!(".netflash-write-test-{}", std::process::id()));
    let file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&probe);
    match file {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            Ok(())
        }
        Err(_) => Err(
            "This folder is write-protected (for example Program Files). Move netflash.exe to a user-writable folder to install updates in-app."
                .to_string(),
        ),
    }
}

/// Copies `config.toml` -> `config.toml.bak` before downgrading to an older release.
pub fn backup_config_for_downgrade() -> Result<(), String> {
    let src = config::config_path();
    if !src.exists() {
        return Ok(());
    }
    let dst = config::config_dir().join("config.toml.bak");
    fs::copy(&src, &dst)
        .map(|_| ())
        .map_err(|e| format!("Failed to back up config.toml before downgrade: {e}"))
}

/// Atomically swaps `new_exe` into `current_exe`, preserving rollback if the second rename fails.
pub fn swap_executable_files(current_exe: &Path, new_exe: &Path) -> Result<(), String> {
    let old_exe = current_exe.with_extension("exe.old");
    let _ = fs::remove_file(&old_exe);

    if current_exe.exists() {
        fs::rename(current_exe, &old_exe)
            .map_err(|e| format!("Could not move current executable aside: {e}"))?;
    }
    if let Err(err) = fs::rename(new_exe, current_exe) {
        if old_exe.exists() && !current_exe.exists() {
            let _ = fs::rename(&old_exe, current_exe);
        }
        return Err(format!("Could not install replacement executable: {err}"));
    }
    Ok(())
}

fn folder_display_name(path: &Path) -> String {
    path.parent()
        .and_then(|p| p.file_name())
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "portable folder".to_string())
}

/// Swaps `verified_new_exe` into `current_exe`, records `new_version` when updating AppData,
/// and also replaces any recorded portable exe (never failing the install if the portable
/// copy is missing, locked, or read-only). Returns the user-facing summary message.
pub fn install_verified_binary_with_portable(
    current_exe: &Path,
    verified_new_exe: &Path,
    installed_exe: &Path,
    new_version: &str,
    origin_file: &Path,
    version_file: &Path,
) -> Result<String, String> {
    swap_executable_files(current_exe, verified_new_exe)?;

    if !config::is_same_exe_path(current_exe, installed_exe) {
        let folder = folder_display_name(current_exe);
        return Ok(format!("Updated the portable copy in {folder}."));
    }

    let _ = config::write_installed_version_at(version_file, new_version);

    let Some(portable_exe) = config::load_portable_origin_at(origin_file) else {
        return Ok("Updated the installed copy.".to_string());
    };
    if config::is_same_exe_path(&portable_exe, current_exe) {
        config::clear_portable_origin_at(origin_file);
        return Ok("Updated the installed copy.".to_string());
    }
    if !portable_exe.exists() {
        config::clear_portable_origin_at(origin_file);
        return Ok("Updated the installed copy.".to_string());
    }

    let folder = folder_display_name(&portable_exe);
    let portable_new = portable_exe.with_extension("exe.new");
    let _ = fs::remove_file(&portable_new);

    if fs::copy(current_exe, &portable_new).is_ok()
        && swap_executable_files(&portable_exe, &portable_new).is_ok()
    {
        Ok(format!(
            "Updated the installed copy and the portable copy in {folder}."
        ))
    } else {
        let _ = fs::remove_file(&portable_new);
        Ok(format!(
            "Updated the installed copy. Could not update the copy in {folder}."
        ))
    }
}

/// Downloads a verified release, stops the running daemon, swaps binaries in place (both AppData
/// and any recorded portable copy), and returns `(exe_to_relaunch, update_summary)`.
pub fn download_and_install_release(
    release: &ReleaseInfo,
    is_downgrade: bool,
) -> Result<(PathBuf, String), String> {
    let exe_url = release
        .exe_url
        .as_deref()
        .filter(|u| is_allowed_download_url(u))
        .ok_or_else(|| "Selected release has no valid netflash.exe asset URL".to_string())?;
    let sha_url = release
        .sha256_url
        .as_deref()
        .filter(|u| is_allowed_download_url(u))
        .ok_or_else(|| "Selected release has no valid netflash.exe.sha256 asset URL".to_string())?;

    let current_exe =
        std::env::current_exe().map_err(|e| format!("Cannot resolve current executable: {e}"))?;
    let exe_dir = current_exe
        .parent()
        .ok_or_else(|| "Executable has no parent folder".to_string())?;

    check_dir_writable(exe_dir)?;
    if is_downgrade {
        backup_config_for_downgrade()?;
    }

    let sha_tmp = current_exe.with_extension("exe.sha256.tmp");
    let new_exe = current_exe.with_extension("exe.new");
    let _ = fs::remove_file(&sha_tmp);
    let _ = fs::remove_file(&new_exe);

    download_verified_url(sha_url, &sha_tmp)?;
    let sha_text = fs::read_to_string(&sha_tmp)
        .map_err(|e| format!("Failed to read checksum file: {e}"))?;
    let _ = fs::remove_file(&sha_tmp);
    let expected_hash = parse_sha256_checksum(&sha_text)?;

    if let Err(err) = download_verified_url(exe_url, &new_exe) {
        let _ = fs::remove_file(&new_exe);
        return Err(err);
    }

    let actual_hash = match sha256_file(&new_exe) {
        Ok(h) => h,
        Err(err) => {
            let _ = fs::remove_file(&new_exe);
            return Err(err);
        }
    };
    if actual_hash != expected_hash {
        let _ = fs::remove_file(&new_exe);
        return Err(format!(
            "SHA-256 verification failed for {} (expected {}, got {})",
            release.tag_name, expected_hash, actual_hash
        ));
    }

    let _ = ipc::send_request(&IpcRequest::QuitDaemon);
    let installed_exe = config::installed_exe_path();
    let origin_file = config::portable_origin_file_path();
    let version_file = config::installed_version_file_path();
    let version_str = format!(
        "{}.{}.{}",
        release.version.major, release.version.minor, release.version.patch
    );

    let mut last_err = None;
    for attempt in 0..20 {
        match install_verified_binary_with_portable(
            &current_exe,
            &new_exe,
            &installed_exe,
            &version_str,
            &origin_file,
            &version_file,
        ) {
            Ok(summary) => {
                let mut cfg = AppConfig::load();
                let next_suppressed = if is_downgrade {
                    Some(release.tag_name.clone())
                } else {
                    None
                };
                if cfg.suppressed_update_version != next_suppressed {
                    cfg.suppressed_update_version = next_suppressed;
                    let _ = cfg.save();
                }
                config::write_last_update_note(&summary);
                return Ok((current_exe, summary));
            }
            Err(err) => {
                last_err = Some(err);
                if attempt + 1 < 20 {
                    std::thread::sleep(Duration::from_millis(100));
                }
            }
        }
    }

    let _ = fs::remove_file(&new_exe);
    Err(last_err.unwrap_or_else(|| "Failed to swap executable files".to_string()))
}

fn validate_safe_cmd_path(path: &Path) -> Result<String, String> {
    let cleaned = config::strip_verbatim_path(path);
    if cleaned.is_empty()
        || cleaned
            .chars()
            .any(|c| matches!(c, '"' | '&' | '|' | '<' | '>' | '^' | '%' | '\r' | '\n'))
    {
        return Err("Executable path contains characters unsafe for cleanup command".to_string());
    }
    Ok(cleaned)
}

/// Removes startup registration, stops the daemon, cleans AppData/LocalAppData and any
/// recorded portable copy according to `delete_user_data`, and schedules delayed self-deletion
/// of the running executable. Returns an optional 1-line warning if the external portable copy
/// could not be removed.
pub fn perform_uninstall(delete_user_data: bool) -> Result<Option<String>, String> {
    let _ = config::sync_windows_startup(false);
    let _ = ipc::send_request(&IpcRequest::QuitDaemon);

    let current_exe =
        std::env::current_exe().map_err(|e| format!("Cannot resolve current executable: {e}"))?;
    let installed_exe = config::installed_exe_path();
    let portable_exe = config::load_portable_origin();
    let running_from_installed = config::is_same_exe_path(&current_exe, &installed_exe);

    let _ = fs::remove_file(config::portable_origin_file_path());
    let _ = fs::remove_file(config::installed_version_file_path());
    let _ = fs::remove_file(config::last_update_note_file_path());

    let mut portable_warning: Option<String> = None;
    if let Some(ref portable) = portable_exe {
        if !config::is_same_exe_path(portable, &current_exe)
            && !config::is_same_exe_path(portable, &installed_exe)
        {
            let _ = fs::remove_file(portable.with_extension("exe.old"));
            let _ = fs::remove_file(portable.with_extension("exe.new"));
            if portable.exists() && fs::remove_file(portable).is_err() {
                let folder = folder_display_name(portable);
                portable_warning = Some(format!(
                    "Removed NetFlash, but could not delete the portable copy in {folder}."
                ));
            }
        }
    }

    if !running_from_installed {
        for _ in 0..15 {
            if !installed_exe.exists() || fs::remove_file(&installed_exe).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = fs::remove_file(installed_exe.with_extension("exe.old"));
        let _ = fs::remove_file(installed_exe.with_extension("exe.new"));
        if let Some(local_dir) = installed_exe.parent() {
            let _ = fs::remove_dir(local_dir);
        }
    } else {
        std::thread::sleep(Duration::from_millis(400));
    }

    if delete_user_data {
        let data_dir = config::config_dir();
        if data_dir.exists() {
            let _ = fs::remove_dir_all(&data_dir);
        }
    }

    let exe_str = validate_safe_cmd_path(&current_exe)?;
    let old_str = validate_safe_cmd_path(&current_exe.with_extension("exe.old"))?;
    let new_str = validate_safe_cmd_path(&current_exe.with_extension("exe.new"))?;
    let ping_count = if portable_warning.is_some() { 5 } else { 3 };

    let mut script = format!(
        "ping 127.0.0.1 -n {ping_count} > nul & del /f /q \"{exe_str}\" & del /f /q \"{old_str}\" 2>nul & del /f /q \"{new_str}\" 2>nul"
    );
    if running_from_installed {
        if let Some(local_dir) = installed_exe.parent() {
            if let Ok(local_dir_str) = validate_safe_cmd_path(local_dir) {
                script.push_str(&format!(" & rmdir \"{local_dir_str}\" 2>nul"));
            }
        }
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut cmd = Command::new("cmd.exe");
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.raw_arg(format!("/C {script}"));
        cmd.spawn()
            .map_err(|e| format!("Failed to schedule self-delete: {e}"))?;
    }

    #[cfg(not(windows))]
    {
        let _ = script;
    }

    Ok(portable_warning)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_standard_fips_vectors_and_checksum_parser() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // 112-byte multi-block NIST vector ("abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu")
        assert_eq!(
            sha256_hex(b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu"),
            "cf5b16a778af8380036ce59e7b0492370b249b11e8f07a51afac45037afee9d1"
        );

        let parsed = parse_sha256_checksum(
            "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD  netflash.exe\n",
        )
        .expect("parse uppercase sha256");
        assert_eq!(parsed, sha256_hex(b"abc"));
        assert_ne!(parsed, sha256_hex(b"abd"));

        assert!(parse_sha256_checksum("not-a-hash  netflash.exe").is_err());
        assert!(parse_sha256_checksum("abcd").is_err());
    }

    #[test]
    fn semver_parsing_and_comparison_handles_tags_and_prereleases() {
        let v010 = parse_semver("v0.1.0").unwrap();
        let v020 = parse_semver("v0.2.0").unwrap();
        let v099 = parse_semver("0.9.9").unwrap();
        let v100 = parse_semver("v1.0.0-rc.1").unwrap();
        assert!(v020 > v010);
        assert!(v100 > v099);
        assert!(parse_semver("invalid").is_none());
    }

    #[test]
    fn github_release_parser_filters_drafts_prereleases_and_bad_urls() {
        let sample_json = r#"[
            {
                "tag_name": "v0.4.0-draft",
                "draft": true,
                "prerelease": false,
                "published_at": "2026-12-08T10:00:00Z",
                "assets": [
                    {"name": "netflash.exe", "browser_download_url": "https://github.com/Asitha998/NetFlash/releases/download/v0.4.0-draft/netflash.exe"},
                    {"name": "netflash.exe.sha256", "browser_download_url": "https://github.com/Asitha998/NetFlash/releases/download/v0.4.0-draft/netflash.exe.sha256"}
                ]
            },
            {
                "tag_name": "v0.3.0",
                "draft": false,
                "prerelease": true,
                "published_at": "2026-12-07T10:00:00Z",
                "assets": [
                    {"name": "netflash.exe", "browser_download_url": "https://github.com/Asitha998/NetFlash/releases/download/v0.3.0/netflash.exe"},
                    {"name": "netflash.exe.sha256", "browser_download_url": "https://github.com/Asitha998/NetFlash/releases/download/v0.3.0/netflash.exe.sha256"}
                ]
            },
            {
                "tag_name": "v0.2.0",
                "draft": false,
                "prerelease": false,
                "published_at": "2026-12-06T10:00:00Z",
                "assets": [
                    {"name": "netflash.exe", "browser_download_url": "https://github.com/Asitha998/NetFlash/releases/download/v0.2.0/netflash.exe"},
                    {"name": "netflash.exe.sha256", "browser_download_url": "https://github.com/Asitha998/NetFlash/releases/download/v0.2.0/netflash.exe.sha256"}
                ]
            },
            {
                "tag_name": "v0.1.5",
                "draft": false,
                "prerelease": false,
                "published_at": "2026-12-05T10:00:00Z",
                "assets": [
                    {"name": "netflash.exe", "browser_download_url": "http://github.com/Asitha998/NetFlash/releases/download/v0.1.5/netflash.exe"},
                    {"name": "netflash.exe.sha256", "browser_download_url": "https://evil.example.com/netflash.exe.sha256"}
                ]
            }
        ]"#;

        let stable_only = parse_github_releases(sample_json, false).expect("parse stable");
        assert_eq!(stable_only.len(), 2);
        assert_eq!(stable_only[0].tag_name, "v0.2.0");
        assert!(stable_only[0].is_installable());
        assert_eq!(stable_only[1].tag_name, "v0.1.5");
        assert!(!stable_only[1].is_installable());

        let with_pre = parse_github_releases(sample_json, true).expect("parse with pre");
        assert_eq!(with_pre.len(), 3);
        assert_eq!(with_pre[0].tag_name, "v0.3.0");
        assert!(with_pre[0].prerelease);

        let cur = SemVer {
            major: 0,
            minor: 1,
            patch: 0,
        };
        assert_eq!(
            latest_available_update(&stable_only, cur, None).map(|r| r.tag_name.as_str()),
            Some("v0.2.0")
        );
        assert!(latest_available_update(&stable_only, cur, Some("v0.1.0")).is_none());

        assert!(!is_allowed_download_url(
            "http://github.com/Asitha998/NetFlash/releases/download/v0.2.0/netflash.exe"
        ));
        assert!(!is_allowed_download_url(
            "https://github.com/OtherUser/NetFlash/releases/download/v0.2.0/netflash.exe"
        ));
    }

    #[test]
    fn rename_swap_helper_replaces_binary_and_overwrites_stale_old() {
        let dir = std::env::temp_dir().join(format!("netflash_swap_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");

        let cur = dir.join("netflash.exe");
        let new = dir.join("netflash.exe.new");
        let old = dir.join("netflash.exe.old");

        fs::write(&cur, b"old-running-binary").expect("write cur");
        fs::write(&old, b"leftover-old").expect("write stale old");
        fs::write(&new, b"new-verified-binary").expect("write new");

        swap_executable_files(&cur, &new).expect("swap");

        assert_eq!(fs::read(&cur).expect("read cur"), b"new-verified-binary");
        assert_eq!(fs::read(&old).expect("read old"), b"old-running-binary");
        assert!(!new.exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dual_copy_install_updates_both_appdata_and_portable_with_matching_sha256() {
        let dir = std::env::temp_dir().join(format!("netflash_dual_update_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let appdata_dir = dir.join("AppDataLocal");
        let docs_dir = dir.join("Documents");
        fs::create_dir_all(&appdata_dir).expect("create appdata");
        fs::create_dir_all(&docs_dir).expect("create docs");

        let appdata_exe = appdata_dir.join("netflash.exe");
        let portable_exe = docs_dir.join("netflash.exe");
        let verified_new = appdata_dir.join("netflash.exe.new");
        let origin_file = appdata_dir.join("portable_origin.txt");
        let ver_file = appdata_dir.join("installed_version.txt");

        fs::write(&appdata_exe, b"v0.1.1-appdata").expect("write old appdata");
        fs::write(&portable_exe, b"v0.1.1-portable").expect("write old portable");
        config::record_portable_origin_at(&origin_file, &portable_exe, &appdata_exe)
            .expect("record origin");

        let release_payload = b"v0.2.0-release-binary-payload";
        fs::write(&verified_new, release_payload).expect("write verified new");

        let summary = install_verified_binary_with_portable(
            &appdata_exe,
            &verified_new,
            &appdata_exe,
            "0.2.0",
            &origin_file,
            &ver_file,
        )
        .expect("dual copy update");

        assert!(summary.contains("Documents"));
        assert_eq!(sha256_file(&appdata_exe).unwrap(), sha256_hex(release_payload));
        assert_eq!(sha256_file(&portable_exe).unwrap(), sha256_hex(release_payload));
        assert_eq!(config::load_installed_version_at(&ver_file).as_deref(), Some("0.2.0"));

        // Deliberate downgrade updates both files and rewrites installed_version.txt to 0.1.0.
        let downgrade_payload = b"v0.1.0-downgrade-payload";
        fs::write(&verified_new, downgrade_payload).expect("write downgrade new");
        let downgrade_summary = install_verified_binary_with_portable(
            &appdata_exe,
            &verified_new,
            &appdata_exe,
            "0.1.0",
            &origin_file,
            &ver_file,
        )
        .expect("deliberate downgrade");
        assert!(downgrade_summary.contains("Documents"));
        assert_eq!(
            sha256_file(&appdata_exe).unwrap(),
            sha256_hex(downgrade_payload)
        );
        assert_eq!(
            sha256_file(&portable_exe).unwrap(),
            sha256_hex(downgrade_payload)
        );
        assert_eq!(config::load_installed_version_at(&ver_file).as_deref(), Some("0.1.0"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn dual_copy_install_skips_missing_portable_and_clears_origin_record() {
        let dir = std::env::temp_dir().join(format!("netflash_missing_port_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let appdata_dir = dir.join("AppDataLocal");
        fs::create_dir_all(&appdata_dir).expect("create appdata");

        let appdata_exe = appdata_dir.join("netflash.exe");
        let missing_portable = dir.join("MissingFolder").join("netflash.exe");
        let verified_new = appdata_dir.join("netflash.exe.new");
        let origin_file = appdata_dir.join("portable_origin.txt");
        let ver_file = appdata_dir.join("installed_version.txt");

        fs::write(&appdata_exe, b"old-appdata").expect("write appdata");
        config::record_portable_origin_at(&origin_file, &missing_portable, &appdata_exe)
            .expect("record origin");
        fs::write(&verified_new, b"new-appdata").expect("write new");

        let summary = install_verified_binary_with_portable(
            &appdata_exe,
            &verified_new,
            &appdata_exe,
            "0.2.0",
            &origin_file,
            &ver_file,
        )
        .expect("install without missing portable failure");

        assert_eq!(summary, "Updated the installed copy.");
        assert_eq!(fs::read(&appdata_exe).unwrap(), b"new-appdata");
        assert!(!origin_file.exists());

        let _ = fs::remove_dir_all(&dir);
    }
}
