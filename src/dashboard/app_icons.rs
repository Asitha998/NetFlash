use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{Image, ImageFormat};

use crate::app_tracker::AppUsageEntry;

pub const ICON_SIZE_PX: i32 = 20;
pub const MAX_CACHED_ICONS: usize = 100;

struct CacheEntry {
    image: Option<Arc<Image>>,
    last_used: u64,
}

/// Bounded LRU in-memory cache of 20x20 extracted application icons, keyed by `exe_path`.
pub struct AppIconCache {
    entries: HashMap<String, CacheEntry>,
    in_flight: HashSet<String>,
    tick: u64,
    max_entries: usize,
}

impl Default for AppIconCache {
    fn default() -> Self {
        Self::new()
    }
}

impl AppIconCache {
    pub fn new() -> Self {
        Self::with_capacity(MAX_CACHED_ICONS)
    }

    pub fn with_capacity(max_entries: usize) -> Self {
        Self {
            entries: HashMap::new(),
            in_flight: HashSet::new(),
            tick: 0,
            max_entries: max_entries.max(1),
        }
    }

    /// Returns a cached GPUI `Image` if available, refreshing its LRU timestamp.
    pub fn get(&mut self, exe_path: Option<&str>) -> Option<Arc<Image>> {
        let path = exe_path.filter(|p| !p.is_empty())?;
        let entry = self.entries.get_mut(path)?;
        self.tick = self.tick.wrapping_add(1);
        entry.last_used = self.tick;
        entry.image.clone()
    }

    /// Collects uncached, non-in-flight executable paths from currently visible rows.
    pub fn collect_pending(&mut self, apps: &[AppUsageEntry]) -> Vec<String> {
        let mut out = Vec::new();
        for app in apps {
            let Some(path) = app.exe_path.as_deref().filter(|p| !p.is_empty()) else {
                continue;
            };
            if self.entries.contains_key(path) || self.in_flight.contains(path) {
                continue;
            }
            self.in_flight.insert(path.to_string());
            out.push(path.to_string());
        }
        out
    }

    /// Commits a background extraction batch into the LRU cache (including negative results).
    pub fn finish_batch(&mut self, results: Vec<(String, Option<Arc<Image>>)>) {
        for (path, image) in results {
            self.in_flight.remove(&path);
            self.tick = self.tick.wrapping_add(1);
            self.entries.insert(
                path,
                CacheEntry {
                    image,
                    last_used: self.tick,
                },
            );
            while self.entries.len() > self.max_entries {
                let lru_key = self
                    .entries
                    .iter()
                    .min_by_key(|(_, entry)| entry.last_used)
                    .map(|(k, _)| k.clone());
                match lru_key {
                    Some(k) => {
                        self.entries.remove(&k);
                    }
                    None => break,
                }
            }
        }
    }
}

/// Extracts and encodes a 20x20 PNG GPUI image from a Windows executable path.
pub fn extract_exe_icon_image(exe_path: &str) -> Option<Arc<Image>> {
    let png_bytes = extract_exe_icon_png(exe_path)?;
    Some(Arc::new(Image::from_bytes(ImageFormat::Png, png_bytes)))
}

#[cfg(windows)]
fn extract_exe_icon_png(exe_path: &str) -> Option<Vec<u8>> {
    use windows_sys::Win32::Graphics::Gdi::{
        BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
        DIB_RGB_COLORS, DeleteDC, DeleteObject, GdiFlush, HDC, HGDIOBJ, SelectObject,
    };
    use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_ICON, SHGFI_SMALLICON, SHGetFileInfoW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON};

    struct IconGuard(HICON);
    impl Drop for IconGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    DestroyIcon(self.0);
                }
            }
        }
    }

    struct DcGuard(HDC);
    impl Drop for DcGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    DeleteDC(self.0);
                }
            }
        }
    }

    struct GdiObjGuard(HGDIOBJ);
    impl Drop for GdiObjGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    DeleteObject(self.0);
                }
            }
        }
    }

    struct SelectedObjGuard {
        dc: HDC,
        prev: HGDIOBJ,
    }
    impl Drop for SelectedObjGuard {
        fn drop(&mut self) {
            if !self.dc.is_null() && !self.prev.is_null() {
                unsafe {
                    SelectObject(self.dc, self.prev);
                }
            }
        }
    }

    let mut wide_path: Vec<u16> = exe_path.encode_utf16().collect();
    wide_path.push(0);

    let mut sfi: SHFILEINFOW = unsafe { core::mem::zeroed() };
    let sh_res = unsafe {
        SHGetFileInfoW(
            wide_path.as_ptr(),
            0,
            &mut sfi,
            core::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_SMALLICON,
        )
    };
    if sh_res == 0 || sfi.hIcon.is_null() {
        return None;
    }
    let _icon_guard = IconGuard(sfi.hIcon);

    let dc = unsafe { CreateCompatibleDC(core::ptr::null_mut()) };
    if dc.is_null() {
        return None;
    }
    let _dc_guard = DcGuard(dc);

    let mut bmi: BITMAPINFO = unsafe { core::mem::zeroed() };
    bmi.bmiHeader.biSize = core::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = ICON_SIZE_PX;
    bmi.bmiHeader.biHeight = -ICON_SIZE_PX; // top-down DIB
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB as u32;

    let mut bits_ptr: *mut core::ffi::c_void = core::ptr::null_mut();
    let hbmp = unsafe {
        CreateDIBSection(
            dc,
            &bmi,
            DIB_RGB_COLORS,
            &mut bits_ptr,
            core::ptr::null_mut(),
            0,
        )
    };
    if hbmp.is_null() || bits_ptr.is_null() {
        return None;
    }
    let _bmp_guard = GdiObjGuard(hbmp as HGDIOBJ);

    let prev_obj = unsafe { SelectObject(dc, hbmp as HGDIOBJ) };
    let _sel_guard = SelectedObjGuard { dc, prev: prev_obj };

    let px_count = (ICON_SIZE_PX as usize) * (ICON_SIZE_PX as usize);
    let byte_len = px_count * 4;
    unsafe {
        core::ptr::write_bytes(bits_ptr.cast::<u8>(), 0, byte_len);
    }

    let drawn = unsafe {
        DrawIconEx(
            dc,
            0,
            0,
            sfi.hIcon,
            ICON_SIZE_PX,
            ICON_SIZE_PX,
            0,
            core::ptr::null_mut(),
            DI_NORMAL,
        )
    };
    if drawn == 0 {
        return None;
    }
    unsafe {
        GdiFlush();
    }

    let bgra = unsafe { core::slice::from_raw_parts(bits_ptr.cast::<u8>(), byte_len) };
    let has_alpha = bgra.chunks_exact(4).any(|px| px[3] != 0);
    let mut rgba = vec![0_u8; byte_len];
    let mut any_visible = false;

    for (src, dst) in bgra.chunks_exact(4).zip(rgba.chunks_exact_mut(4)) {
        if has_alpha {
            let a = src[3];
            if a == 0 {
                dst.copy_from_slice(&[0, 0, 0, 0]);
            } else if a == 255 {
                dst[0] = src[2];
                dst[1] = src[1];
                dst[2] = src[0];
                dst[3] = 255;
                any_visible = true;
            } else {
                let af = u16::from(a);
                dst[0] = ((u16::from(src[2]) * 255 + af / 2) / af).min(255) as u8;
                dst[1] = ((u16::from(src[1]) * 255 + af / 2) / af).min(255) as u8;
                dst[2] = ((u16::from(src[0]) * 255 + af / 2) / af).min(255) as u8;
                dst[3] = a;
                any_visible = true;
            }
        } else if src[0] != 0 || src[1] != 0 || src[2] != 0 {
            dst[0] = src[2];
            dst[1] = src[1];
            dst[2] = src[0];
            dst[3] = 255;
            any_visible = true;
        }
    }

    if !any_visible {
        return None;
    }
    Some(encode_rgba_png(ICON_SIZE_PX as u32, ICON_SIZE_PX as u32, &rgba))
}

#[cfg(not(windows))]
fn extract_exe_icon_png(_exe_path: &str) -> Option<Vec<u8>> {
    None
}

/// Encodes straight RGBA pixels as an uncompressed valid PNG (no extra crate dependencies).
fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let stride = (width as usize) * 4;
    let mut raw = Vec::with_capacity((height as usize) * (1 + stride));
    for row in rgba.chunks_exact(stride).take(height as usize) {
        raw.push(0); // PNG filter type 0 (None)
        raw.extend_from_slice(row);
    }

    let mut zlib = Vec::with_capacity(2 + raw.len() + 16);
    zlib.push(0x78);
    zlib.push(0x01);

    let mut offset = 0;
    while offset < raw.len() {
        let remaining = raw.len() - offset;
        let block_len = remaining.min(65_535);
        let is_final = offset + block_len == raw.len();
        zlib.push(if is_final { 0x01 } else { 0x00 });
        let len_u16 = block_len as u16;
        zlib.extend_from_slice(&len_u16.to_le_bytes());
        zlib.extend_from_slice(&(!len_u16).to_le_bytes());
        zlib.extend_from_slice(&raw[offset..offset + block_len]);
        offset += block_len;
    }

    let (mut s1, mut s2) = (1_u32, 0_u32);
    for &byte in &raw {
        s1 = (s1 + u32::from(byte)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    let adler32 = (s2 << 16) | s1;
    zlib.extend_from_slice(&adler32.to_be_bytes());

    let mut png = Vec::with_capacity(64 + zlib.len());
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = [0_u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8; // bit depth
    ihdr[9] = 6; // RGBA
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &zlib);
    write_png_chunk(&mut png, b"IEND", &[]);
    png
}

fn write_png_chunk(dst: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    dst.extend_from_slice(&(data.len() as u32).to_be_bytes());
    dst.extend_from_slice(kind);
    dst.extend_from_slice(data);
    let crc = crc32_png(kind, data);
    dst.extend_from_slice(&crc.to_be_bytes());
}

fn crc32_png(kind: &[u8; 4], data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in kind.iter().chain(data.iter()) {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_img() -> Arc<Image> {
        let png = encode_rgba_png(2, 2, &[255; 16]);
        Arc::new(Image::from_bytes(ImageFormat::Png, png))
    }

    #[test]
    fn encode_rgba_png_produces_valid_20x20_png() {
        let rgba = vec![120_u8; (ICON_SIZE_PX as usize) * (ICON_SIZE_PX as usize) * 4];
        let png = encode_rgba_png(ICON_SIZE_PX as u32, ICON_SIZE_PX as u32, &rgba);
        assert_eq!(&png[..8], &[137, 80, 78, 71, 13, 10, 26, 10]);
        assert_eq!(&png[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes(png[16..20].try_into().unwrap()), 20);
        assert_eq!(u32::from_be_bytes(png[20..24].try_into().unwrap()), 20);
        assert_eq!(&png[png.len() - 8..png.len() - 4], b"IEND");
    }

    #[test]
    fn lru_cache_evicts_least_recently_used_at_100_cap() {
        let mut cache = AppIconCache::new();
        assert_eq!(cache.max_entries, 100);

        let batch: Vec<_> = (0..100)
            .map(|i| (format!(r"C:\Apps\app_{i}.exe"), Some(dummy_img())))
            .collect();
        cache.finish_batch(batch);
        assert_eq!(cache.entries.len(), 100);

        // Touch app_0.exe so app_1.exe becomes least recently used.
        assert!(cache.get(Some(r"C:\Apps\app_0.exe")).is_some());

        cache.finish_batch(vec![(r"C:\Apps\app_100.exe".to_string(), Some(dummy_img()))]);
        assert_eq!(cache.entries.len(), 100);
        assert!(cache.get(Some(r"C:\Apps\app_0.exe")).is_some());
        assert!(cache.get(Some(r"C:\Apps\app_1.exe")).is_none());
        assert!(cache.get(Some(r"C:\Apps\app_100.exe")).is_some());
    }

    #[test]
    fn unknown_and_failed_paths_do_not_retry() {
        let mut cache = AppIconCache::new();
        let apps = vec![
            AppUsageEntry {
                name: "svchost.exe".to_string(),
                exe_path: None,
                ..AppUsageEntry::default()
            },
            AppUsageEntry {
                name: "missing.exe".to_string(),
                exe_path: Some(r"C:\NonExistent\missing.exe".to_string()),
                ..AppUsageEntry::default()
            },
        ];

        assert!(cache.get(None).is_none());
        let pending_first = cache.collect_pending(&apps);
        assert_eq!(pending_first, vec![r"C:\NonExistent\missing.exe"]);

        // Already in-flight: do not schedule again while extracting.
        assert!(cache.collect_pending(&apps).is_empty());

        // Commit failed extraction (None): cached negatively so it never retries.
        cache.finish_batch(vec![(r"C:\NonExistent\missing.exe".to_string(), None)]);
        assert!(cache.get(Some(r"C:\NonExistent\missing.exe")).is_none());
        assert!(cache.collect_pending(&apps).is_empty());
    }
}
