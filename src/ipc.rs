use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::app_tracker::AppUsageEntry;
use crate::config::AppConfig;
use crate::telemetry::{AdapterSnapshot, HistoryBucket, SessionStats, TelemetrySample};

#[allow(dead_code)]
pub const PIPE_NAME: &str = r"\\.\pipe\NetFlashTelemetry";
pub const MAX_FRAME_BYTES: usize = 4 * 1024 * 1024;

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
    use windows_sys::Win32::Foundation::{
        CloseHandle, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GetLastError, HANDLE,
        INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FlushFileBuffers, OPEN_EXISTING,
        PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
        PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, WaitNamedPipeW,
    };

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

    fn pipe_wide_name() -> Vec<u16> {
        let mut wide: Vec<u16> = PIPE_NAME.encode_utf16().collect();
        wide.push(0);
        wide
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

    fn read_exact_handle(handle: HANDLE, dst: &mut [u8]) -> Result<(), String> {
        let mut offset = 0;
        while offset < dst.len() {
            let rem = &mut dst[offset..];
            let want = rem.len().min(u32::MAX as usize) as u32;
            let mut got: u32 = 0;
            let ok = unsafe {
                ReadFile(
                    handle,
                    rem.as_mut_ptr().cast(),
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

    fn read_frame_handle(handle: HANDLE) -> Result<Vec<u8>, String> {
        let mut header = [0_u8; 4];
        read_exact_handle(handle, &mut header)?;
        let len = decode_frame_len(header)?;
        let mut payload = vec![0_u8; len];
        read_exact_handle(handle, &mut payload)?;
        Ok(payload)
    }

    pub fn send_request(req: &IpcRequest) -> Result<IpcResponse, String> {
        let pipe_w = pipe_wide_name();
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
        let resp_bytes = read_frame_handle(handle)?;
        serde_json::from_slice::<IpcResponse>(&resp_bytes)
            .map_err(|e| format!("invalid IPC response: {e}"))
    }

    pub fn wake_pipe_server() {
        let pipe_w = pipe_wide_name();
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
        let pipe_w = pipe_wide_name();

        while !stop_flag.load(Ordering::Acquire) {
            let pipe = unsafe {
                CreateNamedPipeW(
                    pipe_w.as_ptr(),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
                    PIPE_UNLIMITED_INSTANCES,
                    65_536,
                    65_536,
                    0,
                    core::ptr::null_mut(),
                )
            };

            if pipe == INVALID_HANDLE_VALUE {
                std::thread::sleep(std::time::Duration::from_millis(100));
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
                if let Ok(req_bytes) = read_frame_handle(pipe) {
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
}

#[cfg(not(windows))]
mod win_pipe {
    use super::*;

    pub fn send_request(_req: &IpcRequest) -> Result<IpcResponse, String> {
        Err("Windows Named Pipes are only supported on Windows".to_string())
    }

    pub fn wake_pipe_server() {}

    pub fn run_pipe_server<F>(_stop_flag: Arc<AtomicBool>, _handler: F)
    where
        F: Fn(IpcRequest) -> IpcResponse + Send + 'static,
    {
    }
}

pub use win_pipe::{run_pipe_server, send_request, wake_pipe_server};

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
    }
}
