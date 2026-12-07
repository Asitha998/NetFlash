use std::fmt::Write as _;

use arrayvec::ArrayString;

use crate::config::{AppConfig, WidgetLayout};
use crate::telemetry::{TelemetrySample, format_rate_stack};

#[cfg(windows)]
mod win_widget {
    use super::*;
    use core::ffi::c_void;
    use windows_sys::Win32::Foundation::{ERROR_SUCCESS, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER,
        BLENDFUNCTION, CLIP_DEFAULT_PRECIS, CreateCompatibleDC, CreateDIBSection, CreateFontW,
        DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DeleteDC, DeleteObject, FF_SWISS,
        FW_MEDIUM, FW_SEMIBOLD, GdiFlush, GetDC, GetMonitorInfoW, GetTextExtentPoint32W,
        HBITMAP, HDC, HFONT, HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
        OUT_TT_PRECIS, ReleaseDC, SelectObject, SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
    };
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
    };
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext,
    };
    use windows_sys::Win32::UI::Shell::{
        QUERY_USER_NOTIFICATION_STATE, QUNS_BUSY, QUNS_PRESENTATION_MODE,
        QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CS_HREDRAW, CS_VREDRAW, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
        FindWindowExW, FindWindowW, GWLP_USERDATA, GetClassNameW, GetForegroundWindow, GetMessageW,
        GetWindowLongPtrW, GetWindowRect, HWND_TOPMOST, IDC_ARROW, IDC_HAND, IsWindowVisible,
        KillTimer, LoadCursorW, MSG, PostMessageW, PostQuitMessage, RegisterClassExW,
        RegisterWindowMessageW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SWP_SHOWWINDOW, SetCursor, SetTimer, SetWindowLongPtrW, SetWindowPos,
        ShowWindow, TranslateMessage, ULW_ALPHA, UpdateLayeredWindow, WM_APP, WM_CREATE,
        WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_LBUTTONUP, WM_NCDESTROY, WM_SETCURSOR,
        WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
    };

    pub const WM_APP_UPDATE_METRICS: u32 = WM_APP + 1;
    pub const WM_APP_CONFIG_CHANGED: u32 = WM_APP + 2;
    pub const WM_APP_OPEN_DASHBOARD: u32 = WM_APP + 3;
    pub const WM_APP_QUIT: u32 = WM_APP + 4;

    const TIMER_TRAY_POLL: usize = 1;
    const TIMER_DOCK_GUARD: usize = 2;

    /// Thread-safe `HWND` newtype wrapper for `windows-sys` 0.59 pointer handles.
    #[derive(Clone, Copy)]
    pub struct SendHwnd(pub HWND);

    unsafe impl Send for SendHwnd {}
    unsafe impl Sync for SendHwnd {}

    impl SendHwnd {
        pub fn post_message(self, msg: u32) {
            if !self.0.is_null() {
                unsafe {
                    PostMessageW(self.0, msg, 0, 0);
                }
            }
        }
    }

    pub fn enable_per_monitor_dpi_v2() {
        unsafe {
            SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
    }

    pub struct WidgetHooks {
        pub read_state: Box<dyn FnMut() -> (AppConfig, TelemetrySample)>,
        pub open_dashboard: Box<dyn FnMut()>,
        pub poll_tray_events: Box<dyn FnMut()>,
        pub sync_config_to_menu: Box<dyn FnMut(&AppConfig)>,
    }

    struct LayeredSurface {
        bg_dc: HDC,
        bg_bmp: HBITMAP,
        bg_bits: *mut u32,
        mask_dc: HDC,
        mask_bmp: HBITMAP,
        mask_bits: *mut u32,
        font_bold: HFONT,
        font_regular: HFONT,
        width: i32,
        height: i32,
        dpi: u32,
        font_size_px: u8,
    }

    impl LayeredSurface {
        fn new() -> Self {
            Self {
                bg_dc: core::ptr::null_mut(),
                bg_bmp: core::ptr::null_mut(),
                bg_bits: core::ptr::null_mut(),
                mask_dc: core::ptr::null_mut(),
                mask_bmp: core::ptr::null_mut(),
                mask_bits: core::ptr::null_mut(),
                font_bold: core::ptr::null_mut(),
                font_regular: core::ptr::null_mut(),
                width: 0,
                height: 0,
                dpi: 0,
                font_size_px: 0,
            }
        }

        fn release_surfaces(&mut self) {
            unsafe {
                // Delete memory DCs before deleting the bitmaps selected into them.
                if !self.bg_dc.is_null() {
                    DeleteDC(self.bg_dc);
                    self.bg_dc = core::ptr::null_mut();
                }
                if !self.bg_bmp.is_null() {
                    DeleteObject(self.bg_bmp as HGDIOBJ);
                    self.bg_bmp = core::ptr::null_mut();
                    self.bg_bits = core::ptr::null_mut();
                }
                if !self.mask_dc.is_null() {
                    DeleteDC(self.mask_dc);
                    self.mask_dc = core::ptr::null_mut();
                }
                if !self.mask_bmp.is_null() {
                    DeleteObject(self.mask_bmp as HGDIOBJ);
                    self.mask_bmp = core::ptr::null_mut();
                    self.mask_bits = core::ptr::null_mut();
                }
            }
            self.width = 0;
            self.height = 0;
        }

        fn release_fonts(&mut self) {
            unsafe {
                if !self.font_bold.is_null() {
                    DeleteObject(self.font_bold as HGDIOBJ);
                    self.font_bold = core::ptr::null_mut();
                }
                if !self.font_regular.is_null() {
                    DeleteObject(self.font_regular as HGDIOBJ);
                    self.font_regular = core::ptr::null_mut();
                }
            }
            self.dpi = 0;
            self.font_size_px = 0;
        }

        fn ensure_fonts(&mut self, dpi: u32, font_size_px: u8) {
            if self.dpi == dpi
                && self.font_size_px == font_size_px
                && !self.font_bold.is_null()
                && !self.font_regular.is_null()
            {
                return;
            }
            self.release_fonts();
            let px_height = -mul_div(font_size_px as i32, dpi as i32, 96);
            let face: [u16; 9] = [
                b'S' as u16, b'e' as u16, b'g' as u16, b'o' as u16, b'e' as u16, b' ' as u16,
                b'U' as u16, b'I' as u16, 0,
            ];
            unsafe {
                self.font_bold = CreateFontW(
                    px_height,
                    0,
                    0,
                    0,
                    FW_SEMIBOLD as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    OUT_TT_PRECIS as u32,
                    CLIP_DEFAULT_PRECIS as u32,
                    ANTIALIASED_QUALITY as u32,
                    (DEFAULT_PITCH as u32) | (FF_SWISS as u32),
                    face.as_ptr(),
                );
                self.font_regular = CreateFontW(
                    px_height,
                    0,
                    0,
                    0,
                    FW_MEDIUM as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    OUT_TT_PRECIS as u32,
                    CLIP_DEFAULT_PRECIS as u32,
                    ANTIALIASED_QUALITY as u32,
                    (DEFAULT_PITCH as u32) | (FF_SWISS as u32),
                    face.as_ptr(),
                );
            }
            self.dpi = dpi;
            self.font_size_px = font_size_px;
        }

        fn ensure_size(&mut self, width: i32, height: i32) -> bool {
            let width = width.max(1);
            let height = height.max(1);
            if self.width == width
                && self.height == height
                && !self.bg_bits.is_null()
                && !self.mask_bits.is_null()
            {
                return true;
            }
            self.release_surfaces();

            unsafe {
                let screen_dc = GetDC(core::ptr::null_mut());
                let bg_dc = CreateCompatibleDC(screen_dc);
                let mask_dc = CreateCompatibleDC(screen_dc);

                let mut bmi: BITMAPINFO = core::mem::zeroed();
                bmi.bmiHeader.biSize = core::mem::size_of::<BITMAPINFOHEADER>() as u32;
                bmi.bmiHeader.biWidth = width;
                bmi.bmiHeader.biHeight = -height;
                bmi.bmiHeader.biPlanes = 1;
                bmi.bmiHeader.biBitCount = 32;
                bmi.bmiHeader.biCompression = BI_RGB as u32;

                let mut bg_bits_void: *mut c_void = core::ptr::null_mut();
                let bg_bmp = CreateDIBSection(
                    screen_dc,
                    &bmi,
                    DIB_RGB_COLORS,
                    &mut bg_bits_void,
                    core::ptr::null_mut(),
                    0,
                );

                let mut mask_bits_void: *mut c_void = core::ptr::null_mut();
                let mask_bmp = CreateDIBSection(
                    screen_dc,
                    &bmi,
                    DIB_RGB_COLORS,
                    &mut mask_bits_void,
                    core::ptr::null_mut(),
                    0,
                );

                ReleaseDC(core::ptr::null_mut(), screen_dc);

                if bg_dc.is_null()
                    || mask_dc.is_null()
                    || bg_bmp.is_null()
                    || mask_bmp.is_null()
                    || bg_bits_void.is_null()
                    || mask_bits_void.is_null()
                {
                    if !bg_bmp.is_null() {
                        DeleteObject(bg_bmp as HGDIOBJ);
                    }
                    if !mask_bmp.is_null() {
                        DeleteObject(mask_bmp as HGDIOBJ);
                    }
                    if !bg_dc.is_null() {
                        DeleteDC(bg_dc);
                    }
                    if !mask_dc.is_null() {
                        DeleteDC(mask_dc);
                    }
                    return false;
                }

                SelectObject(bg_dc, bg_bmp as HGDIOBJ);
                SelectObject(mask_dc, mask_bmp as HGDIOBJ);
                SetBkMode(mask_dc, TRANSPARENT as i32);
                SetTextColor(mask_dc, 0x00FF_FFFF);

                self.bg_dc = bg_dc;
                self.bg_bmp = bg_bmp;
                self.bg_bits = bg_bits_void.cast();
                self.mask_dc = mask_dc;
                self.mask_bmp = mask_bmp;
                self.mask_bits = mask_bits_void.cast();
                self.width = width;
                self.height = height;
                true
            }
        }

        fn measure_utf16(&self, utf16: &[u16], bold: bool) -> (i32, i32) {
            if utf16.is_empty() || self.mask_dc.is_null() {
                return (0, 0);
            }
            let font = if bold {
                self.font_bold
            } else {
                self.font_regular
            };
            unsafe {
                let old = SelectObject(self.mask_dc, font as HGDIOBJ);
                let mut sz = SIZE { cx: 0, cy: 0 };
                GetTextExtentPoint32W(self.mask_dc, utf16.as_ptr(), utf16.len() as i32, &mut sz);
                SelectObject(self.mask_dc, old);
                (sz.cx, sz.cy)
            }
        }

        fn draw_text_run(
            &mut self,
            x: i32,
            y: i32,
            utf16: &[u16],
            bold: bool,
            rgb: (u8, u8, u8),
        ) -> i32 {
            if utf16.is_empty() || self.mask_bits.is_null() || self.bg_bits.is_null() {
                return 0;
            }
            let (tw, th) = self.measure_utf16(utf16, bold);
            if tw <= 0 || th <= 0 {
                return 0;
            }
            let x0 = x.max(0);
            let y0 = y.max(0);
            let x1 = (x + tw + 3).min(self.width);
            let y1 = (y + th + 2).min(self.height);
            if x0 >= x1 || y0 >= y1 {
                return tw;
            }

            let w = self.width as usize;
            let mask_slice = unsafe {
                core::slice::from_raw_parts_mut(self.mask_bits, w * self.height as usize)
            };
            let bg_slice = unsafe {
                core::slice::from_raw_parts_mut(self.bg_bits, w * self.height as usize)
            };

            for py in y0..y1 {
                let row_off = py as usize * w;
                mask_slice[row_off + x0 as usize..row_off + x1 as usize].fill(0);
            }

            let font = if bold {
                self.font_bold
            } else {
                self.font_regular
            };
            unsafe {
                let old = SelectObject(self.mask_dc, font as HGDIOBJ);
                SetTextColor(self.mask_dc, 0x00FF_FFFF);
                TextOutW(self.mask_dc, x, y, utf16.as_ptr(), utf16.len() as i32);
                SelectObject(self.mask_dc, old);
                GdiFlush();
            }

            let sr = rgb.0 as u32;
            let sg = rgb.1 as u32;
            let sb = rgb.2 as u32;

            for py in y0..y1 {
                let row_off = py as usize * w;
                for px_x in x0..x1 {
                    let idx = row_off + px_x as usize;
                    let cov = mask_slice[idx] & 0xFF;
                    if cov == 0 {
                        continue;
                    }
                    let dst = bg_slice[idx];
                    let da = (dst >> 24) & 0xFF;
                    let dr = (dst >> 16) & 0xFF;
                    let dg = (dst >> 8) & 0xFF;
                    let db = dst & 0xFF;
                    let inv = 255 - cov;

                    let out_a = (cov + (da * inv + 127) / 255).min(255);
                    let out_r = ((sr * cov + dr * inv + 127) / 255).min(255);
                    let out_g = ((sg * cov + dg * inv + 127) / 255).min(255);
                    let out_b = ((sb * cov + db * inv + 127) / 255).min(255);

                    bg_slice[idx] = (out_a << 24) | (out_r << 16) | (out_g << 8) | out_b;
                }
            }
            tw
        }

        fn paint_pill_background(
            &mut self,
            dark_theme: bool,
            opacity_pct: u8,
            dpi: u32,
            separator_xs: &[i32],
        ) {
            if self.bg_bits.is_null() || self.width <= 0 || self.height <= 0 {
                return;
            }
            let w = self.width;
            let h = self.height;
            let bg_slice = unsafe {
                core::slice::from_raw_parts_mut(self.bg_bits, (w * h) as usize)
            };

            let (fill_r, fill_g, fill_b, border_r, border_g, border_b, base_border_a) = if dark_theme {
                (15_u32, 22_u32, 36_u32, 46_u32, 64_u32, 92_u32, 180_u32)
            } else {
                (244_u32, 247_u32, 252_u32, 184_u32, 198_u32, 218_u32, 200_u32)
            };

            // Keep interior alpha >= 2 so the whole pill area stays reliably clickable.
            let fill_a = ((opacity_pct as u32 * 242) / 100).max(2);
            let border_a = if opacity_pct == 0 {
                2
            } else {
                base_border_a
            };

            let radius = (6.0 * (dpi as f32 / 96.0)).max(4.0);
            let half_w = w as f32 * 0.5 - 0.5;
            let half_h = h as f32 * 0.5 - 0.5;
            let inner_w = (half_w - radius).max(0.0);
            let inner_h = (half_h - radius).max(0.0);

            for y in 0..h {
                let dy = ((y as f32) - half_h).abs() - inner_h;
                let row_off = (y * w) as usize;
                for x in 0..w {
                    let dx = ((x as f32) - half_w).abs() - inner_w;
                    let qx = dx.max(0.0);
                    let qy = dy.max(0.0);
                    let sdf = (qx * qx + qy * qy).sqrt() + dx.max(dy).min(0.0) - radius;

                    let coverage = (0.5 - sdf).clamp(0.0, 1.0);
                    if coverage <= 0.001 {
                        bg_slice[row_off + x as usize] = 0;
                        continue;
                    }

                    let border_mix = if sdf > -1.2 {
                        ((sdf + 1.2) / 1.2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };

                    let a = ((fill_a as f32 * (1.0 - border_mix) + border_a as f32 * border_mix)
                        * coverage)
                        .round()
                        .clamp(0.0, 255.0) as u32;
                    let r = ((fill_r as f32 * (1.0 - border_mix) + border_r as f32 * border_mix)
                        * a as f32
                        / 255.0)
                        .round() as u32;
                    let g = ((fill_g as f32 * (1.0 - border_mix) + border_g as f32 * border_mix)
                        * a as f32
                        / 255.0)
                        .round() as u32;
                    let b = ((fill_b as f32 * (1.0 - border_mix) + border_b as f32 * border_mix)
                        * a as f32
                        / 255.0)
                        .round() as u32;

                    bg_slice[row_off + x as usize] = (a << 24) | (r << 16) | (g << 8) | b;
                }
            }

            let sep_a = (border_a * 2 / 3).max(2);
            let sr = (border_r * sep_a) / 255;
            let sg = (border_g * sep_a) / 255;
            let sb = (border_b * sep_a) / 255;
            let sep_px = (sep_a << 24) | (sr << 16) | (sg << 8) | sb;

            let y_pad = mul_div(7, dpi as i32, 96).max(4);
            for &sx in separator_xs {
                if sx > 1 && sx < w - 1 {
                    for y in y_pad..(h - y_pad).max(y_pad) {
                        bg_slice[(y * w + sx) as usize] = sep_px;
                    }
                }
            }
        }
    }

    impl Drop for LayeredSurface {
        fn drop(&mut self) {
            self.release_surfaces();
            self.release_fonts();
        }
    }

    struct WidgetWindowData {
        hooks: WidgetHooks,
        surface: LayeredSurface,
        taskbar_created_msg: u32,
        dark_theme: bool,
        last_rect: (i32, i32, i32, i32),
        is_visible: bool,
        cursor_hand: windows_sys::Win32::UI::WindowsAndMessaging::HCURSOR,
    }

    impl WidgetWindowData {
        fn refresh_and_paint(&mut self, hwnd: HWND, sync_menu: bool) {
            let (cfg, sample) = (self.hooks.read_state)();
            if sync_menu {
                (self.hooks.sync_config_to_menu)(&cfg);
            }

            let taskbar_hwnd = find_taskbar_hwnd();
            let fullscreen_hidden = cfg.auto_hide_fullscreen && is_fullscreen_app_active(hwnd);
            let taskbar_hidden = taskbar_hwnd.is_null() || !is_taskbar_on_screen(taskbar_hwnd);

            if !cfg.show_taskbar_widget || fullscreen_hidden || taskbar_hidden {
                if self.is_visible {
                    unsafe {
                        ShowWindow(hwnd, SW_HIDE);
                    }
                    self.is_visible = false;
                }
                return;
            }

            let dpi = window_dpi(hwnd);
            self.surface.ensure_fonts(dpi, cfg.font_size_px);

            let rx_rate = format_rate_stack(sample.rx_bps, cfg.rate_unit);
            let tx_rate = format_rate_stack(sample.tx_bps, cfg.rate_unit);

            let mut cpu_label = ArrayString::<16>::new();
            let _ = write!(cpu_label, "{:.0}%", sample.cpu_pct.clamp(0.0, 100.0));
            let mut ram_label = ArrayString::<16>::new();
            let _ = write!(ram_label, "{:.0}%", sample.mem_pct.clamp(0.0, 100.0));

            let mut rx_wbuf = [0_u16; 40];
            let rx_len = encode_stack_line(&mut rx_wbuf, "\u{2193} ", rx_rate.as_str());
            let mut tx_wbuf = [0_u16; 40];
            let tx_len = encode_stack_line(&mut tx_wbuf, "\u{2191} ", tx_rate.as_str());

            let mut net_ref_wbuf = [0_u16; 24];
            let net_ref_len = encode_stack_str(
                &mut net_ref_wbuf,
                match cfg.rate_unit {
                    crate::config::RateUnit::BytesPerSec => "\u{2193} 88.8 MB/s",
                    crate::config::RateUnit::BitsPerSec => "\u{2193} 888 Mbps",
                },
            );

            let mut cpu_title_wbuf = [0_u16; 8];
            let cpu_title_len = encode_stack_str(&mut cpu_title_wbuf, "CPU");
            let mut cpu_val_wbuf = [0_u16; 16];
            let cpu_val_len = encode_stack_str(&mut cpu_val_wbuf, cpu_label.as_str());
            let mut cpu_single_wbuf = [0_u16; 20];
            let cpu_single_len = encode_stack_line(&mut cpu_single_wbuf, "CPU ", cpu_label.as_str());

            let mut ram_title_wbuf = [0_u16; 8];
            let ram_title_len = encode_stack_str(&mut ram_title_wbuf, "RAM");
            let mut ram_val_wbuf = [0_u16; 16];
            let ram_val_len = encode_stack_str(&mut ram_val_wbuf, ram_label.as_str());
            let mut ram_single_wbuf = [0_u16; 20];
            let ram_single_len = encode_stack_line(&mut ram_single_wbuf, "RAM ", ram_label.as_str());

            let mut pct_ref_wbuf = [0_u16; 8];
            let pct_ref_len = encode_stack_str(&mut pct_ref_wbuf, "100%");
            let mut single_cpu_ref_wbuf = [0_u16; 12];
            let single_cpu_ref_len = encode_stack_str(&mut single_cpu_ref_wbuf, "CPU 100%");

            // Ensure a tiny surface exists so GDI font metrics can be measured cleanly.
            if self.surface.mask_dc.is_null() && !self.surface.ensure_size(120, 36) {
                return;
            }

            let pad_x = mul_div(9, dpi as i32, 96);
            let seg_gap = mul_div(9, dpi as i32, 96);
            let item_gap = mul_div(8, dpi as i32, 96);

            let (_, line_h) = self.surface.measure_utf16(&rx_wbuf[..rx_len], true);
            let line_h = line_h.max(mul_div(14, dpi as i32, 96));

            let net_w = if cfg.show_network {
                let (rw, _) = self.surface.measure_utf16(&rx_wbuf[..rx_len], true);
                let (tw, _) = self.surface.measure_utf16(&tx_wbuf[..tx_len], true);
                let (ref_w, _) = self.surface.measure_utf16(&net_ref_wbuf[..net_ref_len], true);
                match cfg.layout {
                    WidgetLayout::CompactTwoLine => rw.max(tw).max(ref_w),
                    WidgetLayout::SingleLine => {
                        let ref_pair = ref_w * 2 + item_gap;
                        (rw + item_gap + tw).max(ref_pair)
                    }
                }
            } else {
                0
            };

            let cpu_w = if cfg.show_cpu {
                match cfg.layout {
                    WidgetLayout::CompactTwoLine => {
                        let (t_w, _) = self.surface.measure_utf16(&cpu_title_wbuf[..cpu_title_len], false);
                        let (v_w, _) = self.surface.measure_utf16(&cpu_val_wbuf[..cpu_val_len], true);
                        let (r_w, _) = self.surface.measure_utf16(&pct_ref_wbuf[..pct_ref_len], true);
                        t_w.max(v_w).max(r_w)
                    }
                    WidgetLayout::SingleLine => {
                        let (s_w, _) = self.surface.measure_utf16(&cpu_single_wbuf[..cpu_single_len], true);
                        let (r_w, _) = self.surface.measure_utf16(&single_cpu_ref_wbuf[..single_cpu_ref_len], true);
                        s_w.max(r_w)
                    }
                }
            } else {
                0
            };

            let ram_w = if cfg.show_ram {
                match cfg.layout {
                    WidgetLayout::CompactTwoLine => {
                        let (t_w, _) = self.surface.measure_utf16(&ram_title_wbuf[..ram_title_len], false);
                        let (v_w, _) = self.surface.measure_utf16(&ram_val_wbuf[..ram_val_len], true);
                        let (r_w, _) = self.surface.measure_utf16(&pct_ref_wbuf[..pct_ref_len], true);
                        t_w.max(v_w).max(r_w)
                    }
                    WidgetLayout::SingleLine => {
                        let (s_w, _) = self.surface.measure_utf16(&ram_single_wbuf[..ram_single_len], true);
                        let (r_w, _) = self.surface.measure_utf16(&single_cpu_ref_wbuf[..single_cpu_ref_len], true);
                        s_w.max(r_w)
                    }
                }
            } else {
                0
            };

            let mut total_w = pad_x * 2;
            let mut active_segments = 0;
            if cfg.show_network {
                total_w += net_w;
                active_segments += 1;
            }
            if cfg.show_cpu {
                if active_segments > 0 {
                    total_w += seg_gap * 2 + 1;
                }
                total_w += cpu_w;
                active_segments += 1;
            }
            if cfg.show_ram {
                if active_segments > 0 {
                    total_w += seg_gap * 2 + 1;
                }
                total_w += ram_w;
            }

            let tb_height = taskbar_height(taskbar_hwnd);
            let desired_h = match cfg.layout {
                WidgetLayout::CompactTwoLine => {
                    let min_h = line_h * 2 + mul_div(8, dpi as i32, 96);
                    min_h.clamp(mul_div(30, dpi as i32, 96), (tb_height - 4).max(32))
                }
                WidgetLayout::SingleLine => {
                    let min_h = line_h + mul_div(12, dpi as i32, 96);
                    min_h.clamp(mul_div(26, dpi as i32, 96), (tb_height - 6).max(28))
                }
            };

            let Some((dock_x, dock_y)) = compute_dock_position(taskbar_hwnd, total_w, desired_h, dpi)
            else {
                return;
            };

            if !self.surface.ensure_size(total_w, desired_h) {
                return;
            }

            let mut seps = [0_i32; 2];
            let mut sep_count = 0_usize;
            let mut cur_x = pad_x;
            if cfg.show_network {
                cur_x += net_w;
                if cfg.show_cpu || cfg.show_ram {
                    seps[sep_count] = cur_x + seg_gap;
                    sep_count += 1;
                    cur_x += seg_gap * 2 + 1;
                }
            }
            if cfg.show_cpu {
                cur_x += cpu_w;
                if cfg.show_ram {
                    seps[sep_count] = cur_x + seg_gap;
                    sep_count += 1;
                }
            }

            self.surface.paint_pill_background(
                self.dark_theme,
                cfg.background_opacity,
                dpi,
                &seps[..sep_count],
            );

            let (rx_rgb, tx_rgb, label_rgb, cpu_rgb, ram_rgb) = palette_colors(
                self.dark_theme,
                sample.cpu_pct,
                sample.mem_pct,
            );

            let mut draw_x = pad_x;
            match cfg.layout {
                WidgetLayout::CompactTwoLine => {
                    let row_gap = ((desired_h - line_h * 2) / 3).max(1);
                    let y_top = ((desired_h - (line_h * 2 + row_gap)) / 2).max(1);
                    let y_bot = y_top + line_h + row_gap;

                    if cfg.show_network {
                        self.surface.draw_text_run(
                            draw_x,
                            y_top,
                            &rx_wbuf[..rx_len],
                            true,
                            rx_rgb,
                        );
                        self.surface.draw_text_run(
                            draw_x,
                            y_bot,
                            &tx_wbuf[..tx_len],
                            true,
                            tx_rgb,
                        );
                        draw_x += net_w + seg_gap * 2 + 1;
                    }
                    if cfg.show_cpu {
                        self.surface.draw_text_run(
                            draw_x,
                            y_top,
                            &cpu_title_wbuf[..cpu_title_len],
                            false,
                            label_rgb,
                        );
                        self.surface.draw_text_run(
                            draw_x,
                            y_bot,
                            &cpu_val_wbuf[..cpu_val_len],
                            true,
                            cpu_rgb,
                        );
                        draw_x += cpu_w + seg_gap * 2 + 1;
                    }
                    if cfg.show_ram {
                        self.surface.draw_text_run(
                            draw_x,
                            y_top,
                            &ram_title_wbuf[..ram_title_len],
                            false,
                            label_rgb,
                        );
                        self.surface.draw_text_run(
                            draw_x,
                            y_bot,
                            &ram_val_wbuf[..ram_val_len],
                            true,
                            ram_rgb,
                        );
                    }
                }
                WidgetLayout::SingleLine => {
                    let y_mid = ((desired_h - line_h) / 2).max(1);
                    if cfg.show_network {
                        let drawn_rx = self.surface.draw_text_run(
                            draw_x,
                            y_mid,
                            &rx_wbuf[..rx_len],
                            true,
                            rx_rgb,
                        );
                        self.surface.draw_text_run(
                            draw_x + drawn_rx + item_gap,
                            y_mid,
                            &tx_wbuf[..tx_len],
                            true,
                            tx_rgb,
                        );
                        draw_x += net_w + seg_gap * 2 + 1;
                    }
                    if cfg.show_cpu {
                        self.surface.draw_text_run(
                            draw_x,
                            y_mid,
                            &cpu_single_wbuf[..cpu_single_len],
                            true,
                            cpu_rgb,
                        );
                        draw_x += cpu_w + seg_gap * 2 + 1;
                    }
                    if cfg.show_ram {
                        self.surface.draw_text_run(
                            draw_x,
                            y_mid,
                            &ram_single_wbuf[..ram_single_len],
                            true,
                            ram_rgb,
                        );
                    }
                }
            }

            let rect = (dock_x, dock_y, total_w, desired_h);
            let rect_changed = rect != self.last_rect;
            self.last_rect = rect;

            let pt_dest = POINT {
                x: dock_x,
                y: dock_y,
            };
            let pt_src = POINT { x: 0, y: 0 };
            let sz = SIZE {
                cx: total_w,
                cy: desired_h,
            };
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };

            unsafe {
                let screen_dc = GetDC(core::ptr::null_mut());
                UpdateLayeredWindow(
                    hwnd,
                    screen_dc,
                    &pt_dest,
                    &sz,
                    self.surface.bg_dc,
                    &pt_src,
                    0,
                    &blend,
                    ULW_ALPHA,
                );
                ReleaseDC(core::ptr::null_mut(), screen_dc);

                if !self.is_visible {
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    self.is_visible = true;
                }
                if rect_changed {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        dock_x,
                        dock_y,
                        total_w,
                        desired_h,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                } else {
                    SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
        }
    }

    fn palette_colors(
        dark_theme: bool,
        cpu_pct: f32,
        mem_pct: f32,
    ) -> ((u8, u8, u8), (u8, u8, u8), (u8, u8, u8), (u8, u8, u8), (u8, u8, u8)) {
        let cpu_rgb = if cpu_pct >= 85.0 {
            (239, 68, 68)
        } else if cpu_pct >= 70.0 {
            (245, 158, 11)
        } else if dark_theme {
            (56, 189, 248)
        } else {
            (2, 132, 199)
        };
        let ram_rgb = if mem_pct >= 85.0 {
            (239, 68, 68)
        } else if mem_pct >= 70.0 {
            (245, 158, 11)
        } else if dark_theme {
            (167, 139, 250)
        } else {
            (109, 40, 217)
        };
        if dark_theme {
            ((52, 211, 153), (245, 158, 11), (148, 163, 184), cpu_rgb, ram_rgb)
        } else {
            ((5, 150, 105), (217, 119, 6), (71, 85, 105), cpu_rgb, ram_rgb)
        }
    }

    fn encode_stack_str<const N: usize>(buf: &mut [u16; N], s: &str) -> usize {
        let mut idx = 0;
        for u in s.encode_utf16() {
            if idx >= N {
                break;
            }
            buf[idx] = u;
            idx += 1;
        }
        idx
    }

    fn encode_stack_line<const N: usize>(buf: &mut [u16; N], prefix: &str, value: &str) -> usize {
        let mut idx = 0;
        for u in prefix.encode_utf16().chain(value.encode_utf16()) {
            if idx >= N {
                break;
            }
            buf[idx] = u;
            idx += 1;
        }
        idx
    }

    #[inline]
    fn mul_div(value: i32, num: i32, den: i32) -> i32 {
        if den == 0 {
            return value;
        }
        ((value as i64 * num as i64) / den as i64) as i32
    }

    fn window_dpi(hwnd: HWND) -> u32 {
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        if dpi == 0 { 96 } else { dpi }
    }

    fn find_taskbar_hwnd() -> HWND {
        const CLASS: [u16; 14] = [
            b'S' as u16, b'h' as u16, b'e' as u16, b'l' as u16, b'l' as u16, b'_' as u16,
            b'T' as u16, b'r' as u16, b'a' as u16, b'y' as u16, b'W' as u16, b'n' as u16,
            b'd' as u16, 0,
        ];
        unsafe { FindWindowW(CLASS.as_ptr(), core::ptr::null()) }
    }

    fn taskbar_height(taskbar_hwnd: HWND) -> i32 {
        if taskbar_hwnd.is_null() {
            return 48;
        }
        let mut rect: RECT = unsafe { core::mem::zeroed() };
        if unsafe { GetWindowRect(taskbar_hwnd, &mut rect) } == 0 {
            return 48;
        }
        (rect.bottom - rect.top).max(32)
    }

    fn is_taskbar_on_screen(taskbar_hwnd: HWND) -> bool {
        if taskbar_hwnd.is_null() || unsafe { IsWindowVisible(taskbar_hwnd) } == 0 {
            return false;
        }
        let mut tb_rect: RECT = unsafe { core::mem::zeroed() };
        if unsafe { GetWindowRect(taskbar_hwnd, &mut tb_rect) } == 0 {
            return false;
        }
        let mon = unsafe { MonitorFromWindow(taskbar_hwnd, MONITOR_DEFAULTTONEAREST) };
        if mon.is_null() {
            return true;
        }
        let mut mi: MONITORINFO = unsafe { core::mem::zeroed() };
        mi.cbSize = core::mem::size_of::<MONITORINFO>() as u32;
        if unsafe { GetMonitorInfoW(mon, &mut mi) } == 0 {
            return true;
        }
        let vis_w = tb_rect.right.min(mi.rcMonitor.right) - tb_rect.left.max(mi.rcMonitor.left);
        let vis_h = tb_rect.bottom.min(mi.rcMonitor.bottom) - tb_rect.top.max(mi.rcMonitor.top);
        vis_w >= 8 && vis_h >= 8
    }

    fn compute_dock_position(
        taskbar_hwnd: HWND,
        widget_w: i32,
        widget_h: i32,
        dpi: u32,
    ) -> Option<(i32, i32)> {
        if taskbar_hwnd.is_null() {
            return None;
        }
        let mut tb_rect: RECT = unsafe { core::mem::zeroed() };
        if unsafe { GetWindowRect(taskbar_hwnd, &mut tb_rect) } == 0 {
            return None;
        }

        const TRAY_CLASS: [u16; 14] = [
            b'T' as u16, b'r' as u16, b'a' as u16, b'y' as u16, b'N' as u16, b'o' as u16,
            b't' as u16, b'i' as u16, b'f' as u16, b'y' as u16, b'W' as u16, b'n' as u16,
            b'd' as u16, 0,
        ];
        let tray_hwnd = unsafe {
            FindWindowExW(
                taskbar_hwnd,
                core::ptr::null_mut(),
                TRAY_CLASS.as_ptr(),
                core::ptr::null(),
            )
        };
        let mut tray_rect: RECT = unsafe { core::mem::zeroed() };
        let has_tray = !tray_hwnd.is_null() && unsafe { GetWindowRect(tray_hwnd, &mut tray_rect) } != 0;

        let tb_w = tb_rect.right - tb_rect.left;
        let tb_h = tb_rect.bottom - tb_rect.top;
        let gap = mul_div(6, dpi as i32, 96);

        if tb_w >= tb_h {
            let anchor_right = if has_tray {
                tray_rect.left - gap
            } else {
                tb_rect.right - mul_div(160, dpi as i32, 96)
            };
            let x = (anchor_right - widget_w).max(tb_rect.left + gap);
            let y = tb_rect.top + ((tb_h - widget_h) / 2);
            Some((x, y))
        } else {
            let anchor_bottom = if has_tray {
                tray_rect.top - gap
            } else {
                tb_rect.bottom - mul_div(120, dpi as i32, 96)
            };
            let x = tb_rect.left + ((tb_w - widget_w) / 2);
            let y = (anchor_bottom - widget_h).max(tb_rect.top + gap);
            Some((x, y))
        }
    }

    pub fn is_taskbar_dark_theme() -> bool {
        let subkey: Vec<u16> =
            "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
                .encode_utf16()
                .collect();
        let mut hkey: HKEY = core::ptr::null_mut();
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                subkey.as_ptr(),
                0,
                KEY_READ,
                &mut hkey,
            )
        };
        if status != ERROR_SUCCESS {
            return true;
        }

        let val = read_reg_dword(hkey, "SystemUsesLightTheme\0")
            .or_else(|| read_reg_dword(hkey, "AppsUseLightTheme\0"));
        unsafe {
            RegCloseKey(hkey);
        }
        val.map(|v| v == 0).unwrap_or(true)
    }

    fn read_reg_dword(hkey: HKEY, name: &str) -> Option<u32> {
        let name_w: Vec<u16> = name.encode_utf16().collect();
        let mut ty: u32 = 0;
        let mut value: u32 = 0;
        let mut size: u32 = core::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                name_w.as_ptr(),
                core::ptr::null(),
                &mut ty,
                (&mut value as *mut u32).cast(),
                &mut size,
            )
        };
        if status == ERROR_SUCCESS {
            Some(value)
        } else {
            None
        }
    }

    fn is_fullscreen_app_active(widget_hwnd: HWND) -> bool {
        let mut state: QUERY_USER_NOTIFICATION_STATE = 0;
        if unsafe { SHQueryUserNotificationState(&mut state) } == 0
            && (state == QUNS_BUSY
                || state == QUNS_RUNNING_D3D_FULL_SCREEN
                || state == QUNS_PRESENTATION_MODE)
        {
            return true;
        }

        let fg = unsafe { GetForegroundWindow() };
        if fg.is_null() || fg == widget_hwnd || unsafe { IsWindowVisible(fg) } == 0 {
            return false;
        }

        let mut cls_buf = [0_u16; 64];
        let cls_len = unsafe { GetClassNameW(fg, cls_buf.as_mut_ptr(), cls_buf.len() as i32) };
        if cls_len > 0 {
            let len = cls_len as usize;
            if is_shell_class(&cls_buf[..len]) {
                return false;
            }
        }

        let mut fg_rect: RECT = unsafe { core::mem::zeroed() };
        if unsafe { GetWindowRect(fg, &mut fg_rect) } == 0 {
            return false;
        }
        let mon = unsafe { MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST) };
        if mon.is_null() {
            return false;
        }
        let mut mi: MONITORINFO = unsafe { core::mem::zeroed() };
        mi.cbSize = core::mem::size_of::<MONITORINFO>() as u32;
        if unsafe { GetMonitorInfoW(mon, &mut mi) } == 0 {
            return false;
        }

        fg_rect.left <= mi.rcMonitor.left
            && fg_rect.top <= mi.rcMonitor.top
            && fg_rect.right >= mi.rcMonitor.right
            && fg_rect.bottom >= mi.rcMonitor.bottom
    }

    fn is_shell_class(class_utf16: &[u16]) -> bool {
        let shell_classes = [
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
            "Progman",
            "WorkerW",
        ];
        shell_classes.iter().any(|name| {
            name.encode_utf16().eq(class_utf16.iter().copied())
        })
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let data_ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WidgetWindowData;
        if data_ptr.is_null() {
            if msg == WM_CREATE {
                unsafe {
                    SetTimer(hwnd, TIMER_TRAY_POLL, 120, None);
                    SetTimer(hwnd, TIMER_DOCK_GUARD, 1000, None);
                }
                return 0;
            }
            return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
        }
        let data = unsafe { &mut *data_ptr };

        if msg == data.taskbar_created_msg && data.taskbar_created_msg != 0 {
            data.last_rect = (0, 0, 0, 0);
            data.refresh_and_paint(hwnd, false);
            return 0;
        }

        match msg {
            WM_CREATE => {
                unsafe {
                    SetTimer(hwnd, TIMER_TRAY_POLL, 120, None);
                    SetTimer(hwnd, TIMER_DOCK_GUARD, 1000, None);
                }
                0
            }
            WM_SETCURSOR => {
                if !data.cursor_hand.is_null() {
                    unsafe {
                        SetCursor(data.cursor_hand);
                    }
                    return 1;
                }
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
            WM_LBUTTONUP => {
                (data.hooks.open_dashboard)();
                0
            }
            WM_APP_OPEN_DASHBOARD => {
                (data.hooks.open_dashboard)();
                0
            }
            WM_APP_UPDATE_METRICS => {
                data.refresh_and_paint(hwnd, false);
                0
            }
            WM_APP_CONFIG_CHANGED => {
                data.refresh_and_paint(hwnd, true);
                0
            }
            WM_SETTINGCHANGE => {
                data.dark_theme = is_taskbar_dark_theme();
                data.last_rect = (0, 0, 0, 0);
                data.refresh_and_paint(hwnd, false);
                0
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                data.last_rect = (0, 0, 0, 0);
                data.refresh_and_paint(hwnd, false);
                0
            }
            WM_TIMER => {
                if wparam == TIMER_TRAY_POLL {
                    (data.hooks.poll_tray_events)();
                } else if wparam == TIMER_DOCK_GUARD {
                    data.refresh_and_paint(hwnd, false);
                }
                0
            }
            WM_APP_QUIT => {
                unsafe {
                    DestroyWindow(hwnd);
                }
                0
            }
            WM_DESTROY => {
                unsafe {
                    KillTimer(hwnd, TIMER_TRAY_POLL);
                    KillTimer(hwnd, TIMER_DOCK_GUARD);
                    PostQuitMessage(0);
                }
                0
            }
            WM_NCDESTROY => {
                unsafe {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    drop(Box::from_raw(data_ptr));
                }
                0
            }
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        }
    }

    pub fn create_widget_window(hooks: WidgetHooks) -> Result<SendHwnd, String> {
        let class_name: Vec<u16> = "NetFlashTaskbarWidgetClass\0".encode_utf16().collect();
        let window_name: Vec<u16> = "NetFlash Taskbar Widget\0".encode_utf16().collect();
        let taskbar_created_w: Vec<u16> = "TaskbarCreated\0".encode_utf16().collect();

        let hinstance = unsafe { GetModuleHandleW(core::ptr::null()) };
        let arrow = unsafe { LoadCursorW(core::ptr::null_mut(), IDC_ARROW) };
        let hand = unsafe { LoadCursorW(core::ptr::null_mut(), IDC_HAND) };

        let wc = WNDCLASSEXW {
            cbSize: core::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinstance,
            hIcon: core::ptr::null_mut(),
            hCursor: arrow,
            hbrBackground: core::ptr::null_mut(),
            lpszMenuName: core::ptr::null(),
            lpszClassName: class_name.as_ptr(),
            hIconSm: core::ptr::null_mut(),
        };

        let atom = unsafe { RegisterClassExW(&wc) };
        if atom == 0 {
            return Err("RegisterClassExW failed for taskbar widget".to_string());
        }

        let taskbar_created_msg = unsafe { RegisterWindowMessageW(taskbar_created_w.as_ptr()) };
        let data = Box::new(WidgetWindowData {
            hooks,
            surface: LayeredSurface::new(),
            taskbar_created_msg,
            dark_theme: is_taskbar_dark_theme(),
            last_rect: (0, 0, 0, 0),
            is_visible: false,
            cursor_hand: hand,
        });
        let data_raw = Box::into_raw(data);

        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                class_name.as_ptr(),
                window_name.as_ptr(),
                WS_POPUP,
                0,
                0,
                160,
                36,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                hinstance,
                core::ptr::null(),
            )
        };

        if hwnd.is_null() {
            unsafe {
                drop(Box::from_raw(data_raw));
            }
            return Err("CreateWindowExW failed for taskbar widget".to_string());
        }

        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, data_raw as isize);
        }
        let data_ref = unsafe { &mut *data_raw };
        data_ref.refresh_and_paint(hwnd, false);

        Ok(SendHwnd(hwnd))
    }

    pub fn run_message_loop() {
        let mut msg: MSG = unsafe { core::mem::zeroed() };
        loop {
            let ret = unsafe { GetMessageW(&mut msg, core::ptr::null_mut(), 0, 0) };
            if ret <= 0 {
                break;
            }
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

#[cfg(not(windows))]
mod win_widget {
    use super::*;

    pub const WM_APP_UPDATE_METRICS: u32 = 1;
    pub const WM_APP_CONFIG_CHANGED: u32 = 2;
    pub const WM_APP_OPEN_DASHBOARD: u32 = 3;
    pub const WM_APP_QUIT: u32 = 4;

    #[derive(Clone, Copy)]
    pub struct SendHwnd(pub usize);

    impl SendHwnd {
        pub fn post_message(self, _msg: u32) {}
    }

    pub struct WidgetHooks {
        pub read_state: Box<dyn FnMut() -> (AppConfig, TelemetrySample)>,
        pub open_dashboard: Box<dyn FnMut()>,
        pub poll_tray_events: Box<dyn FnMut()>,
        pub sync_config_to_menu: Box<dyn FnMut(&AppConfig)>,
    }

    pub fn enable_per_monitor_dpi_v2() {}

    pub fn create_widget_window(_hooks: WidgetHooks) -> Result<SendHwnd, String> {
        Ok(SendHwnd(0))
    }

    pub fn run_message_loop() {}
}

pub use win_widget::{
    SendHwnd, WM_APP_CONFIG_CHANGED, WM_APP_OPEN_DASHBOARD, WM_APP_QUIT, WM_APP_UPDATE_METRICS,
    WidgetHooks, create_widget_window, enable_per_monitor_dpi_v2, run_message_loop,
};
