use std::sync::{Arc, OnceLock};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::app_tracker::{AppTrackingMode, AppUsageEntry};
use crate::config::AppConfig;
use crate::telemetry::{AdapterSnapshot, HistoryBucket, SessionStats, TelemetrySample};

const LEGACY_PIPE_NAME: &str = r"\\.\pipe\NetFlashTelemetry";
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;

/// Formats the per-user named pipe path for an arbitrary SID string.
pub fn format_pipe_name_for_sid(sid: &str) -> String {
    let sanitized: String = sid
        .trim()
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_')
        .collect();
    if sanitized.is_empty() {
        format!(r"{LEGACY_PIPE_NAME}-unknown")
    } else {
        format!(r"{LEGACY_PIPE_NAME}-{sanitized}")
    }
}

/// Returns the cached per-user named pipe path for the current Windows user SID.
pub fn pipe_name() -> &'static str {
    static CACHED_PIPE_NAME: OnceLock<String> = OnceLock::new();
    CACHED_PIPE_NAME
        .get_or_init(|| format_pipe_name_for_sid(&win_pipe::current_user_sid_string()))
        .as_str()
}

/// History aggregation selector shared between daemon IPC and GPUI dashboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryRange {
    LastHour,
    TodayHourly,
    Last7Days,
    Last30Days,
}

impl Default for HistoryRange {
    fn default() -> Self {
        Self::LastHour
    }
}

/// Real-time telemetry bundle served to the dashboard every tick.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LiveSnapshot {
    pub sample: TelemetrySample,
    pub stats: SessionStats,
    pub adapters: Vec<AdapterSnapshot>,
    pub config: AppConfig,
    pub uptime_secs: u64,
    pub recent_samples: Vec<TelemetrySample>,
    pub today_rx_bytes: u64,
    pub today_tx_bytes: u64,
    pub top_apps: Vec<AppUsageEntry>,
    pub exact_app_counters: bool,
    pub app_tracking_mode: AppTrackingMode,
}

/// Aggregated traffic and session history returned on History view queries.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryPayload {
    pub range: HistoryRange,
    pub buckets: Vec<HistoryBucket>,
    pub session_samples: Vec<TelemetrySample>,
    pub app_usage: Vec<AppUsageEntry>,
    pub total_rx_bytes: u64,
    pub total_tx_bytes: u64,
    pub peak_rx_bps: u64,
    pub peak_tx_bps: u64,
}

/// Requests sent from `--dashboard` or secondary launches to the running daemon.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum IpcRequest {
    FocusDashboard,
    GetLiveSnapshot,
    GetHistory { range: HistoryRange },
    UpdateConfig(AppConfig),
    ResetAppHistory,
    QuitDaemon,
}

/// Responses returned by the daemon Named Pipe server.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", content = "payload")]
pub enum IpcResponse {
    Ok,
    Live(LiveSnapshot),
    History(HistoryPayload),
    Error(String),
}

/// Serializes any IPC message with a 4-byte little-endian length prefix.
pub fn encode_frame<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    let payload = serde_json::to_vec(value).map_err(|e| format!("serialize error: {e}"))?;
    if payload.len() > MAX_FRAME_BYTES {
        return Err(format!("IPC payload exceeds limit ({} bytes)", payload.len()));
    }
    let mut frame = Vec::with_capacity(4 + payload.len());
    frame.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    frame.extend_from_slice(&payload);
    Ok(frame)
}

/// Parses and validates a 4-byte little-endian frame length header.
pub fn decode_frame_len(header: [u8; 4]) -> Result<usize, String> {
    let len = u32::from_le_bytes(header) as usize;
    if len == 0 || len > MAX_FRAME_BYTES {
        return Err(format!("invalid IPC frame length: {len}"));
    }
    Ok(len)
}

#[cfg(windows)]
mod win_pipe {
    use super::*;
    use core::ffi::c_void;
    use core::fmt::Write as _;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError, HANDLE,
        INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Security::{
        ACL, ACCESS_ALLOWED_ACE, AddAccessAllowedAce, CreateWellKnownSid, GetLengthSid,
        GetSidIdentifierAuthority, GetSidSubAuthority, GetSidSubAuthorityCount,
        GetTokenInformation, InitializeAcl, InitializeSecurityDescriptor, IsValidSid,
        SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SetSecurityDescriptorDacl, TOKEN_QUERY,
        TOKEN_USER, TokenUser, WinLocalSystemSid,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ALL_ACCESS, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FlushFileBuffers,
        OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
        PeekNamedPipe, WaitNamedPipeW,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    const SERVER_READ_TIMEOUT: Duration = Duration::from_secs(2);
    // Win32 ABI revision constants from <winnt.h> (avoid requiring Win32_System_SystemServices).
    const WIN32_ACL_REVISION: u32 = 2;
    const WIN32_SECURITY_DESCRIPTOR_REVISION: u32 = 1;

    struct HandleGuard(HANDLE);

    impl Drop for HandleGuard {
        fn drop(&mut self) {
            if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
    }

    fn to_wide_null(value: &str) -> Vec<u16> {
        let mut wide: Vec<u16> = value.encode_utf16().collect();
        wide.push(0);
        wide
    }

    fn current_user_token_user_buf() -> Option<Vec<u8>> {
        let mut token: HANDLE = core::ptr::null_mut();
        let opened = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
        if opened == 0 || token.is_null() || token == INVALID_HANDLE_VALUE {
            return None;
        }
        let _token_guard = HandleGuard(token);

        let mut needed: u32 = 0;
        unsafe {
            GetTokenInformation(token, TokenUser, core::ptr::null_mut(), 0, &mut needed);
        }
        if needed == 0 {
            return None;
        }

        let mut buf = vec![0_u8; needed as usize];
        let ok = unsafe {
            GetTokenInformation(
                token,
                TokenUser,
                buf.as_mut_ptr().cast(),
                needed,
                &mut needed,
            )
        };
        if ok == 0 {
            return None;
        }
        Some(buf)
    }

    pub(super) fn current_user_sid_string() -> String {
        let Some(buf) = current_user_token_user_buf() else {
            return "unknown".to_string();
        };
        if buf.len() < core::mem::size_of::<TOKEN_USER>() {
            return "unknown".to_string();
        }
        let sid = unsafe { (&*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        if sid.is_null() || unsafe { IsValidSid(sid) } == 0 {
            return "unknown".to_string();
        }

        let auth_ptr = unsafe { GetSidIdentifierAuthority(sid) };
        let sub_count_ptr = unsafe { GetSidSubAuthorityCount(sid) };
        if auth_ptr.is_null() || sub_count_ptr.is_null() {
            return "unknown".to_string();
        }
        let revision = unsafe { *sid.cast::<u8>() };
        let auth_bytes = unsafe { &*auth_ptr }.Value;
        let mut authority: u64 = 0;
        for byte in auth_bytes {
            authority = (authority << 8) | u64::from(byte);
        }
        let sub_count = unsafe { *sub_count_ptr };
        let mut out = format!("S-{revision}-{authority}");
        for idx in 0..u32::from(sub_count) {
            let sub_ptr = unsafe { GetSidSubAuthority(sid, idx) };
            if sub_ptr.is_null() {
                return "unknown".to_string();
            }
            let _ = write!(&mut out, "-{}", unsafe { *sub_ptr });
        }
        out
    }

    /// Owns the heap-allocated security descriptor and DACL passed to `CreateNamedPipeW`.
    struct PipeSecurity {
        _sd: Box<SECURITY_DESCRIPTOR>,
        _acl_buf: Vec<u64>,
        sa: SECURITY_ATTRIBUTES,
    }

    impl PipeSecurity {
        fn new() -> Option<Self> {
            let token_buf = current_user_token_user_buf()?;
            if token_buf.len() < core::mem::size_of::<TOKEN_USER>() {
                return None;
            }
            let user_sid = unsafe { (&*token_buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
            if user_sid.is_null() || unsafe { IsValidSid(user_sid) } == 0 {
                return None;
            }

            let mut sys_sid_len: u32 = 128;
            let mut sys_sid_buf = vec![0_u8; sys_sid_len as usize];
            let sys_ok = unsafe {
                CreateWellKnownSid(
                    WinLocalSystemSid,
                    core::ptr::null_mut(),
                    sys_sid_buf.as_mut_ptr().cast(),
                    &mut sys_sid_len,
                )
            };
            let sys_sid: *mut c_void = sys_sid_buf.as_mut_ptr().cast();
            if sys_ok == 0 || unsafe { IsValidSid(sys_sid) } == 0 {
                return None;
            }

            let user_len = unsafe { GetLengthSid(user_sid) } as usize;
            let sys_len = unsafe { GetLengthSid(sys_sid) } as usize;
            let min_acl_bytes = core::mem::size_of::<ACL>()
                + 2 * (core::mem::size_of::<ACCESS_ALLOWED_ACE>() - core::mem::size_of::<u32>())
                + user_len
                + sys_len;
            let acl_u64s = min_acl_bytes.div_ceil(core::mem::size_of::<u64>()).max(16);
            let acl_byte_cap = (acl_u64s * core::mem::size_of::<u64>()) as u32;
            let mut acl_buf = vec![0_u64; acl_u64s];
            let acl_ptr: *mut ACL = acl_buf.as_mut_ptr().cast();

            if unsafe { InitializeAcl(acl_ptr, acl_byte_cap, WIN32_ACL_REVISION) } == 0 {
                return None;
            }
            if unsafe {
                AddAccessAllowedAce(acl_ptr, WIN32_ACL_REVISION, FILE_ALL_ACCESS, user_sid)
            } == 0
            {
                return None;
            }
            if unsafe {
                AddAccessAllowedAce(acl_ptr, WIN32_ACL_REVISION, FILE_ALL_ACCESS, sys_sid)
            } == 0
            {
                return None;
            }

            let mut sd: Box<SECURITY_DESCRIPTOR> = unsafe { Box::new(core::mem::zeroed()) };
            let sd_ptr: *mut c_void = (&mut *sd as *mut SECURITY_DESCRIPTOR).cast();
            if unsafe {
                InitializeSecurityDescriptor(sd_ptr, WIN32_SECURITY_DESCRIPTOR_REVISION)
            } == 0
            {
                return None;
            }
            if unsafe { SetSecurityDescriptorDacl(sd_ptr, 1, acl_ptr, 0) } == 0 {
                return None;
            }

            let sa = SECURITY_ATTRIBUTES {
                nLength: core::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd_ptr,
                bInheritHandle: 0,
            };

            Some(Self {
                _sd: sd,
                _acl_buf: acl_buf,
                sa,
            })
        }

        fn security_attributes(&self) -> *const SECURITY_ATTRIBUTES {
            &self.sa
        }
    }

    fn write_all_handle(handle: HANDLE, bytes: &[u8]) -> Result<(), String> {
        let mut offset = 0;
        while offset < bytes.len() {
            let chunk = &bytes[offset..];
            let chunk_len = chunk.len().min(u32::MAX as usize) as u32;
            let mut written: u32 = 0;
            let ok = unsafe {
                WriteFile(
                    handle,
                    chunk.as_ptr().cast(),
                    chunk_len,
                    &mut written,
                    core::ptr::null_mut(),
                )
            };
            if ok == 0 || written == 0 {
                let err = unsafe { GetLastError() };
                return Err(format!("WriteFile failed (win32 error {err})"));
            }
            offset += written as usize;
        }
        Ok(())
    }

    fn read_exact_handle(
        handle: HANDLE,
        dst: &mut [u8],
        deadline_and_stop: Option<(Instant, &AtomicBool)>,
    ) -> Result<(), String> {
        let mut offset = 0;
        while offset < dst.len() {
            let max_want = (dst.len() - offset).min(u32::MAX as usize) as u32;
            let want = if let Some((deadline, stop_flag)) = deadline_and_stop {
                let mut avail: u32 = 0;
                let peek_ok = unsafe {
                    PeekNamedPipe(
                        handle,
                        core::ptr::null_mut(),
                        0,
                        core::ptr::null_mut(),
                        &mut avail,
                        core::ptr::null_mut(),
                    )
                };
                if peek_ok == 0 {
                    let err = unsafe { GetLastError() };
                    return Err(format!("PeekNamedPipe failed (win32 error {err})"));
                }
                if avail == 0 {
                    if stop_flag.load(Ordering::Acquire) {
                        return Err("IPC pipe server shutting down".to_string());
                    }
                    if Instant::now() >= deadline {
                        return Err("IPC client read timed out".to_string());
                    }
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                }
                max_want.min(avail)
            } else {
                max_want
            };

            let mut got: u32 = 0;
            let ok = unsafe {
                ReadFile(
                    handle,
                    dst[offset..].as_mut_ptr().cast(),
                    want,
                    &mut got,
                    core::ptr::null_mut(),
                )
            };
            if ok == 0 || got == 0 {
                let err = unsafe { GetLastError() };
                return Err(format!("ReadFile failed (win32 error {err})"));
            }
            offset += got as usize;
        }
        Ok(())
    }

    fn read_frame_handle(
        handle: HANDLE,
        timeout_and_stop: Option<(Duration, &AtomicBool)>,
    ) -> Result<Vec<u8>, String> {
        let deadline_and_stop =
            timeout_and_stop.map(|(timeout, stop)| (Instant::now() + timeout, stop));
        let mut header = [0_u8; 4];
        read_exact_handle(handle, &mut header, deadline_and_stop)?;
        let len = decode_frame_len(header)?;
        let mut payload = vec![0_u8; len];
        read_exact_handle(handle, &mut payload, deadline_and_stop)?;
        Ok(payload)
    }

    fn send_request_to_pipe(pipe_w: &[u16], req: &IpcRequest) -> Result<IpcResponse, String> {
        let req_frame = encode_frame(req)?;

        let mut handle = unsafe {
            CreateFileW(
                pipe_w.as_ptr(),
                FILE_GENERIC_READ | FILE_GENERIC_WRITE,
                0,
                core::ptr::null_mut(),
                OPEN_EXISTING,
                0,
                core::ptr::null_mut(),
            )
        };

        if handle == INVALID_HANDLE_VALUE {
            let err = unsafe { GetLastError() };
            if err == ERROR_PIPE_BUSY {
                let waited = unsafe { WaitNamedPipeW(pipe_w.as_ptr(), 500) };
                if waited != 0 {
                    handle = unsafe {
                        CreateFileW(
                            pipe_w.as_ptr(),
                            FILE_GENERIC_READ | FILE_GENERIC_WRITE,
                            0,
                            core::ptr::null_mut(),
                            OPEN_EXISTING,
                            0,
                            core::ptr::null_mut(),
                        )
                    };
                }
            }
        }

        if handle == INVALID_HANDLE_VALUE {
            let err = unsafe { GetLastError() };
            return Err(format!("daemon pipe unavailable (win32 error {err})"));
        }
        let _guard = HandleGuard(handle);

        write_all_handle(handle, &req_frame)?;
        let resp_bytes = read_frame_handle(handle, None)?;
        serde_json::from_slice::<IpcResponse>(&resp_bytes)
            .map_err(|e| format!("invalid IPC response: {e}"))
    }

    pub fn send_request(req: &IpcRequest) -> Result<IpcResponse, String> {
        let pipe_w = to_wide_null(pipe_name());
        send_request_to_pipe(&pipe_w, req)
    }

    /// Sends one request to the pre-SID legacy fixed pipe during an older-binary handoff.
    pub fn send_request_to_legacy_pipe(req: &IpcRequest) -> Result<IpcResponse, String> {
        let pipe_w = to_wide_null(LEGACY_PIPE_NAME);
        send_request_to_pipe(&pipe_w, req)
    }

    pub fn wake_pipe_server() {
        let pipe_w = to_wide_null(pipe_name());
        let handle = unsafe {
            CreateFileW(
                pipe_w.as_ptr(),
                FILE_GENERIC_READ | FILE_GENERIC_WRITE,
                0,
                core::ptr::null_mut(),
                OPEN_EXISTING,
                0,
                core::ptr::null_mut(),
            )
        };
        if handle != INVALID_HANDLE_VALUE && !handle.is_null() {
            unsafe {
                CloseHandle(handle);
            }
        }
    }

    pub fn run_pipe_server<F>(stop_flag: Arc<AtomicBool>, handler: F)
    where
        F: Fn(IpcRequest) -> IpcResponse + Send + 'static,
    {
        let pipe_w = to_wide_null(pipe_name());
        let Some(pipe_security) = PipeSecurity::new() else {
            return;
        };

        while !stop_flag.load(Ordering::Acquire) {
            let pipe = unsafe {
                CreateNamedPipeW(
                    pipe_w.as_ptr(),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                    PIPE_UNLIMITED_INSTANCES,
                    65_536,
                    65_536,
                    0,
                    pipe_security.security_attributes(),
                )
            };

            if pipe == INVALID_HANDLE_VALUE {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }

            let connected_raw = unsafe { ConnectNamedPipe(pipe, core::ptr::null_mut()) };
            let connected = if connected_raw != 0 {
                true
            } else {
                unsafe { GetLastError() == ERROR_PIPE_CONNECTED }
            };

            if stop_flag.load(Ordering::Acquire) {
                unsafe {
                    DisconnectNamedPipe(pipe);
                    CloseHandle(pipe);
                }
                break;
            }

            if connected {
                if let Ok(req_bytes) =
                    read_frame_handle(pipe, Some((SERVER_READ_TIMEOUT, &stop_flag)))
                {
                    let response = match serde_json::from_slice::<IpcRequest>(&req_bytes) {
                        Ok(req) => handler(req),
                        Err(err) => IpcResponse::Error(format!("bad IPC request: {err}")),
                    };
                    if let Ok(resp_frame) = encode_frame(&response) {
                        let _ = write_all_handle(pipe, &resp_frame);
                        unsafe {
                            FlushFileBuffers(pipe);
                        }
                    }
                }
            }

            unsafe {
                DisconnectNamedPipe(pipe);
                CloseHandle(pipe);
            }
        }
    }

    #[cfg(test)]
    pub(super) fn test_pipe_security_initializes() -> bool {
        PipeSecurity::new().is_some()
    }
}

#[cfg(not(windows))]
mod win_pipe {
    use super::*;

    pub(super) fn current_user_sid_string() -> String {
        "non-windows".to_string()
    }

    pub fn send_request(_req: &IpcRequest) -> Result<IpcResponse, String> {
        Err("Windows Named Pipes are only supported on Windows".to_string())
    }

    pub fn send_request_to_legacy_pipe(_req: &IpcRequest) -> Result<IpcResponse, String> {
        Err("Windows Named Pipes are only supported on Windows".to_string())
    }

    pub fn wake_pipe_server() {}

    pub fn run_pipe_server<F>(_stop_flag: Arc<AtomicBool>, _handler: F)
    where
        F: Fn(IpcRequest) -> IpcResponse + Send + 'static,
    {
    }
}

pub use win_pipe::{
    run_pipe_server, send_request, send_request_to_legacy_pipe, wake_pipe_server,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_round_trip_and_request_serialization() {
        let req = IpcRequest::GetHistory {
            range: HistoryRange::Last7Days,
        };
        let frame = encode_frame(&req).expect("encode frame");
        assert!(frame.len() > 4);

        let mut header = [0_u8; 4];
        header.copy_from_slice(&frame[..4]);
        let payload_len = decode_frame_len(header).expect("decode len");
        assert_eq!(payload_len, frame.len() - 4);

        let decoded: IpcRequest = serde_json::from_slice(&frame[4..]).expect("decode request");
        match decoded {
            IpcRequest::GetHistory { range } => assert_eq!(range, HistoryRange::Last7Days),
            other => panic!("unexpected variant: {other:?}"),
        }

        let reset_frame = encode_frame(&IpcRequest::ResetAppHistory).expect("encode reset");
        let reset_len = decode_frame_len(reset_frame[..4].try_into().unwrap()).expect("len");
        assert_eq!(reset_len, reset_frame.len() - 4);
        assert!(matches!(
            serde_json::from_slice::<IpcRequest>(&reset_frame[4..]).expect("decode reset"),
            IpcRequest::ResetAppHistory
        ));

        let quit_frame = encode_frame(&IpcRequest::QuitDaemon).expect("encode quit");
        assert!(matches!(
            serde_json::from_slice::<IpcRequest>(&quit_frame[4..]).expect("decode quit"),
            IpcRequest::QuitDaemon
        ));
    }

    #[test]
    fn rejects_empty_or_oversized_frames() {
        assert!(decode_frame_len([0, 0, 0, 0]).is_err());
        let too_big = ((MAX_FRAME_BYTES + 1) as u32).to_le_bytes();
        assert!(decode_frame_len(too_big).is_err());
        let max_ok = (MAX_FRAME_BYTES as u32).to_le_bytes();
        assert_eq!(decode_frame_len(max_ok).unwrap(), MAX_FRAME_BYTES);
    }

    #[test]
    fn pipe_name_is_per_user_and_cached() {
        let user_a = format_pipe_name_for_sid("S-1-5-21-1000-2000-3000-1001");
        let user_b = format_pipe_name_for_sid("S-1-5-21-1000-2000-3000-1002");
        assert_ne!(user_a, user_b);
        assert_ne!(user_a, LEGACY_PIPE_NAME);
        assert!(user_a.starts_with(r"\\.\pipe\NetFlashTelemetry-S-1-5-21-"));

        let cached_first = pipe_name();
        let cached_second = pipe_name();
        assert!(core::ptr::eq(cached_first, cached_second));
        assert!(cached_first.starts_with(r"\\.\pipe\NetFlashTelemetry-"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_pipe_security_builds_acl_and_reads_sid() {
        let resolved = pipe_name();
        assert!(resolved.starts_with(r"\\.\pipe\NetFlashTelemetry-S-1-"));
        assert!(win_pipe::test_pipe_security_initializes());
    }
}
