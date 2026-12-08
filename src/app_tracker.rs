use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;
use std::sync::OnceLock;

use arrayvec::ArrayString;
use serde::{Deserialize, Serialize};

use crate::ipc::HistoryRange;
use crate::telemetry::{canonical_day_epoch_hour, current_unix_secs, local_utc_offset_secs};

const MAX_PID_SLOTS: usize = 128;
const MAX_ESTATS_SLOTS: usize = 256;
const MAX_SANE_ESTATS_COUNTER: u64 = 1_u64 << 46; // 64 TiB ceiling for a single socket
const MAX_SANE_SINGLE_TICK_DELTA: u64 = 10_u64 * 1024 * 1024 * 1024; // 10 GiB max single tick
const MAX_SANE_HOURLY_APP_BYTES: u64 = 200_u64 * 1024 * 1024 * 1024; // 200 GiB/hr ceiling for recent hourly records
const MAX_SANE_DAILY_APP_BYTES: u64 = 4_u64 * 1024 * 1024 * 1024 * 1024; // 4 TiB/day ceiling for rolled-up daily records
const MAX_APPS_PER_BUCKET: usize = 64;
const OTHER_APP_NAME: &str = "Other";
const MAX_EXE_PATH_LEN: usize = 260;

/// Live accuracy mode of per-application network tracking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppTrackingMode {
    #[default]
    Estimate,
    ExactActive,
    ExactRequestedButNotElevated,
}

/// Checks (and caches) whether the current process is running with administrator elevation.
pub fn is_process_elevated() -> bool {
    static ELEVATED: OnceLock<bool> = OnceLock::new();
    *ELEVATED.get_or_init(query_process_elevation_once)
}

#[cfg(windows)]
fn query_process_elevation_once() -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::Security::{
        GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    let mut token: HANDLE = core::ptr::null_mut();
    let opened = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
    if opened == 0 || token.is_null() {
        return false;
    }

    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut ret_len: u32 = 0;
    let ok = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            core::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
    };
    unsafe {
        CloseHandle(token);
    }
    ok != 0 && elevation.TokenIsElevated != 0
}

#[cfg(not(windows))]
fn query_process_elevation_once() -> bool {
    false
}

/// Per-application live and cumulative network usage entry.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppUsageEntry {
    pub name: String,
    pub active_connections: u32,
    pub rx_bps: u64,
    pub tx_bps: u64,
    pub total_rx_bytes: u64,
    pub total_tx_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exe_path: Option<String>,
}

/// Compact stack-allocated row passed to the Win32 taskbar hover flyout.
#[derive(Clone, Copy, Default)]
pub struct FlyoutAppSlot {
    pub name: ArrayString<48>,
    pub rx_bps: u64,
    pub tx_bps: u64,
    pub total_bytes: u64,
}

#[derive(Clone, Copy)]
struct PidSlot {
    active: bool,
    seen_tick: u32,
    pid: u32,
    name: ArrayString<48>,
    exe_path: ArrayString<MAX_EXE_PATH_LEN>,
    prev_read_io: u64,
    prev_write_io: u64,
    estats_rx_delta: u64,
    estats_tx_delta: u64,
    io_rx_delta: u64,
    io_tx_delta: u64,
    tcp_conns: u32,
    udp_endpoints: u32,
}

impl Default for PidSlot {
    fn default() -> Self {
        Self {
            active: false,
            seen_tick: 0,
            pid: 0,
            name: ArrayString::new(),
            exe_path: ArrayString::new(),
            prev_read_io: 0,
            prev_write_io: 0,
            estats_rx_delta: 0,
            estats_tx_delta: 0,
            io_rx_delta: 0,
            io_tx_delta: 0,
            tcp_conns: 0,
            udp_endpoints: 0,
        }
    }
}

impl PidSlot {
    #[inline]
    fn total_conns(&self) -> u32 {
        self.tcp_conns.saturating_add(self.udp_endpoints)
    }
}

#[derive(Clone, Copy, Default)]
struct EstatsSlot {
    active: bool,
    seen_tick: u32,
    conn_hash: u64,
    prev_in: u64,
    prev_out: u64,
}

#[derive(Clone, Debug, Default)]
struct AppAccum {
    name: String,
    exe_path: Option<String>,
    active_connections: u32,
    rx_bps: u64,
    tx_bps: u64,
    session_rx_bytes: u64,
    session_tx_bytes: u64,
    pending_rx_bytes: u64,
    pending_tx_bytes: u64,
}

/// Adaptive, low-overhead per-application network tracker.
pub struct AppNetworkTracker {
    pid_slots: Box<[PidSlot; MAX_PID_SLOTS]>,
    estats_slots: Box<[EstatsSlot; MAX_ESTATS_SLOTS]>,
    scratch_buf: Vec<u8>,
    toolhelp_cache: Vec<(u32, ArrayString<48>)>,
    toolhelp_tick: u32,
    apps: BTreeMap<String, AppAccum>,
    tick_id: u32,
    is_elevated: bool,
    pub exact_counters: bool,
    estats_forbidden: bool,
}

impl AppNetworkTracker {
    pub fn new() -> Self {
        let mut pids = Vec::with_capacity(MAX_PID_SLOTS);
        pids.resize(MAX_PID_SLOTS, PidSlot::default());
        let pid_slots: Box<[PidSlot; MAX_PID_SLOTS]> = pids
            .into_boxed_slice()
            .try_into()
            .unwrap_or_else(|_| unreachable!());

        let mut estats = Vec::with_capacity(MAX_ESTATS_SLOTS);
        estats.resize(MAX_ESTATS_SLOTS, EstatsSlot::default());
        let estats_slots: Box<[EstatsSlot; MAX_ESTATS_SLOTS]> = estats
            .into_boxed_slice()
            .try_into()
            .unwrap_or_else(|_| unreachable!());

        Self {
            pid_slots,
            estats_slots,
            scratch_buf: Vec::new(),
            toolhelp_cache: Vec::new(),
            toolhelp_tick: 0,
            apps: BTreeMap::new(),
            tick_id: 0,
            is_elevated: is_process_elevated(),
            exact_counters: false,
            estats_forbidden: false,
        }
    }

    /// Reports the honest live tracking mode based on settings and cached admin elevation.
    pub fn tracking_mode(&self, exact_requested: bool) -> AppTrackingMode {
        if !exact_requested {
            AppTrackingMode::Estimate
        } else if !self.is_elevated || self.estats_forbidden {
            AppTrackingMode::ExactRequestedButNotElevated
        } else {
            AppTrackingMode::ExactActive
        }
    }

    /// Resets all accumulated per-application session totals.
    pub fn reset_totals(&mut self) {
        self.apps.clear();
        for slot in self.pid_slots.iter_mut() {
            slot.estats_rx_delta = 0;
            slot.estats_tx_delta = 0;
            slot.io_rx_delta = 0;
            slot.io_tx_delta = 0;
        }
    }

    /// Releases transient socket table buffers when per-app tracking is toggled off.
    pub fn clear_when_disabled(&mut self) {
        self.exact_counters = false;
        if !self.scratch_buf.is_empty() || self.scratch_buf.capacity() > 0 {
            self.scratch_buf = Vec::new();
        }
        if !self.toolhelp_cache.is_empty() || self.toolhelp_cache.capacity() > 0 {
            self.toolhelp_cache = Vec::new();
        }
        for slot in self.pid_slots.iter_mut() {
            slot.active = false;
            slot.tcp_conns = 0;
            slot.udp_endpoints = 0;
        }
        for slot in self.estats_slots.iter_mut() {
            slot.active = false;
        }
        for app in self.apps.values_mut() {
            app.active_connections = 0;
            app.rx_bps = 0;
            app.tx_bps = 0;
        }
    }

    /// Polls active sockets and attributes NIC traffic across active processes.
    pub fn poll(
        &mut self,
        nic_rx_delta: u64,
        nic_tx_delta: u64,
        elapsed_secs: f64,
        exact_requested: bool,
    ) {
        self.tick_id = self.tick_id.wrapping_add(1).max(1);
        let tick = self.tick_id;
        let use_estats = exact_requested && self.is_elevated && !self.estats_forbidden;
        self.exact_counters = false;

        for slot in self.pid_slots.iter_mut() {
            slot.tcp_conns = 0;
            slot.udp_endpoints = 0;
            slot.estats_rx_delta = 0;
            slot.estats_tx_delta = 0;
            slot.io_rx_delta = 0;
            slot.io_tx_delta = 0;
        }

        self.collect_active_sockets(tick, use_estats);

        let mut active_indices = [0_usize; MAX_PID_SLOTS];
        let mut active_count = 0_usize;
        let mut sum_estats_rx = 0_u64;
        let mut sum_estats_tx = 0_u64;

        for (i, slot) in self.pid_slots.iter_mut().enumerate() {
            if slot.seen_tick != tick {
                if tick.saturating_sub(slot.seen_tick) > 30 {
                    slot.active = false;
                }
                continue;
            }
            if slot.total_conns() > 0 {
                let (io_r, io_w) = query_pid_io_counters(slot.pid);
                if io_r > slot.prev_read_io && slot.prev_read_io > 0 {
                    slot.io_rx_delta = io_r - slot.prev_read_io;
                }
                if io_w > slot.prev_write_io && slot.prev_write_io > 0 {
                    slot.io_tx_delta = io_w - slot.prev_write_io;
                }
                if io_r > 0 {
                    slot.prev_read_io = io_r;
                }
                if io_w > 0 {
                    slot.prev_write_io = io_w;
                }

                sum_estats_rx = sum_estats_rx.saturating_add(slot.estats_rx_delta);
                sum_estats_tx = sum_estats_tx.saturating_add(slot.estats_tx_delta);
                active_indices[active_count] = i;
                active_count += 1;
            }
        }

        for slot in self.estats_slots.iter_mut() {
            if slot.active && slot.seen_tick != tick {
                slot.active = false;
            }
        }

        for app in self.apps.values_mut() {
            app.active_connections = 0;
            app.rx_bps = 0;
            app.tx_bps = 0;
        }

        if active_count == 0 {
            return;
        }

        // Conserve physical NIC bytes: never attribute more EStats bytes than the NIC moved.
        if sum_estats_rx > nic_rx_delta {
            if nic_rx_delta == 0 {
                for &idx in &active_indices[..active_count] {
                    self.pid_slots[idx].estats_rx_delta = 0;
                }
            } else {
                for &idx in &active_indices[..active_count] {
                    let v = self.pid_slots[idx].estats_rx_delta;
                    self.pid_slots[idx].estats_rx_delta =
                        ((v as u128 * nic_rx_delta as u128) / sum_estats_rx as u128) as u64;
                }
            }
            sum_estats_rx = nic_rx_delta;
        }
        if sum_estats_tx > nic_tx_delta {
            if nic_tx_delta == 0 {
                for &idx in &active_indices[..active_count] {
                    self.pid_slots[idx].estats_tx_delta = 0;
                }
            } else {
                for &idx in &active_indices[..active_count] {
                    let v = self.pid_slots[idx].estats_tx_delta;
                    self.pid_slots[idx].estats_tx_delta =
                        ((v as u128 * nic_tx_delta as u128) / sum_estats_tx as u128) as u64;
                }
            }
            sum_estats_tx = nic_tx_delta;
        }

        let rem_rx = nic_rx_delta.saturating_sub(sum_estats_rx);
        let rem_tx = nic_tx_delta.saturating_sub(sum_estats_tx);

        // Zero-I/O fallback only considers active TCP connections so idle UDP listeners
        // (e.g. SearchHost.exe / explorer.exe) are never credited when their I/O is flat.
        let mut weights = [(0_u64, 0_u64, 0_u32); MAX_PID_SLOTS];
        for k in 0..active_count {
            let s = &self.pid_slots[active_indices[k]];
            weights[k] = (s.io_rx_delta, s.io_tx_delta, s.tcp_conns);
        }

        let mut allocated = [(0_u64, 0_u64); MAX_PID_SLOTS];
        distribute_nic_bytes(
            rem_rx,
            rem_tx,
            &weights[..active_count],
            &mut allocated[..active_count],
        );

        let valid_elapsed = elapsed_secs.is_finite() && elapsed_secs > 0.05 && elapsed_secs <= 15.0;

        for k in 0..active_count {
            let slot = &self.pid_slots[active_indices[k]];
            let rx_bytes = slot.estats_rx_delta.saturating_add(allocated[k].0);
            let tx_bytes = slot.estats_tx_delta.saturating_add(allocated[k].1);
            let total_conns = slot.total_conns();

            let key = slot.name.as_str();
            if !self.apps.contains_key(key) {
                self.apps.insert(
                    key.to_string(),
                    AppAccum {
                        name: key.to_string(),
                        exe_path: (!slot.exe_path.is_empty())
                            .then(|| slot.exe_path.as_str().to_string()),
                        ..AppAccum::default()
                    },
                );
            }
            if let Some(app) = self.apps.get_mut(key) {
                if app.exe_path.is_none() && !slot.exe_path.is_empty() {
                    app.exe_path = Some(slot.exe_path.as_str().to_string());
                }
                app.active_connections = app.active_connections.saturating_add(total_conns);
                app.session_rx_bytes = app.session_rx_bytes.saturating_add(rx_bytes);
                app.session_tx_bytes = app.session_tx_bytes.saturating_add(tx_bytes);
                app.pending_rx_bytes = app.pending_rx_bytes.saturating_add(rx_bytes);
                app.pending_tx_bytes = app.pending_tx_bytes.saturating_add(tx_bytes);

                if valid_elapsed {
                    app.rx_bps = app
                        .rx_bps
                        .saturating_add(((rx_bytes as f64) / elapsed_secs).round() as u64);
                    app.tx_bps = app
                        .tx_bps
                        .saturating_add(((tx_bytes as f64) / elapsed_secs).round() as u64);
                }
            }
        }
    }

    /// Consumes pending byte deltas per app for periodic JSONL persistence.
    pub fn take_pending_deltas(&mut self) -> Vec<(String, u64, u64)> {
        let mut out = Vec::new();
        for app in self.apps.values_mut() {
            if app.pending_rx_bytes > 0 || app.pending_tx_bytes > 0 {
                out.push((
                    app.name.clone(),
                    app.pending_rx_bytes,
                    app.pending_tx_bytes,
                ));
                app.pending_rx_bytes = 0;
                app.pending_tx_bytes = 0;
            }
        }
        out.sort_by(|a, b| (b.1 + b.2).cmp(&(a.1 + a.2)));
        out
    }

    /// Returns top apps sorted by live throughput then session total.
    pub fn top_entries(&self, limit: usize) -> Vec<AppUsageEntry> {
        let mut list: Vec<AppUsageEntry> = self
            .apps
            .values()
            .filter(|a| {
                a.active_connections > 0 || a.session_rx_bytes > 0 || a.session_tx_bytes > 0
            })
            .map(|a| AppUsageEntry {
                name: a.name.clone(),
                active_connections: a.active_connections,
                rx_bps: a.rx_bps,
                tx_bps: a.tx_bps,
                total_rx_bytes: a.session_rx_bytes,
                total_tx_bytes: a.session_tx_bytes,
                exe_path: a.exe_path.clone(),
            })
            .collect();

        list.sort_by(|a, b| {
            (b.rx_bps + b.tx_bps)
                .cmp(&(a.rx_bps + a.tx_bps))
                .then((b.total_rx_bytes + b.total_tx_bytes).cmp(&(a.total_rx_bytes + a.total_tx_bytes)))
                .then(b.active_connections.cmp(&a.active_connections))
                .then(a.name.cmp(&b.name))
        });
        list.truncate(limit);
        list
    }

    /// Populates stack-allocated rows for the Win32 taskbar hover flyout with zero allocations.
    pub fn fill_flyout_slots(&self, out: &mut [FlyoutAppSlot; 4]) -> usize {
        for slot in out.iter_mut() {
            *slot = FlyoutAppSlot::default();
        }
        let mut cand_scores = [(0_u64, 0_u64); 4];
        let mut n = 0_usize;

        for app in self.apps.values() {
            if app.active_connections == 0 && app.session_rx_bytes == 0 && app.session_tx_bytes == 0 {
                continue;
            }
            let live_score = app.rx_bps.saturating_add(app.tx_bps);
            let total_score = app.session_rx_bytes.saturating_add(app.session_tx_bytes);
            if n < 4 {
                let mut name = ArrayString::<48>::new();
                for ch in app.name.chars() {
                    if name.try_push(ch).is_err() {
                        break;
                    }
                }
                out[n] = FlyoutAppSlot {
                    name,
                    rx_bps: app.rx_bps,
                    tx_bps: app.tx_bps,
                    total_bytes: total_score,
                };
                cand_scores[n] = (live_score, total_score);
                n += 1;
                // Keep sorted descending via insertion step
                let mut j = n - 1;
                while j > 0 && cand_scores[j] > cand_scores[j - 1] {
                    cand_scores.swap(j, j - 1);
                    out.swap(j, j - 1);
                    j -= 1;
                }
            } else if (live_score, total_score) > cand_scores[3] {
                let mut name = ArrayString::<48>::new();
                for ch in app.name.chars() {
                    if name.try_push(ch).is_err() {
                        break;
                    }
                }
                out[3] = FlyoutAppSlot {
                    name,
                    rx_bps: app.rx_bps,
                    tx_bps: app.tx_bps,
                    total_bytes: total_score,
                };
                cand_scores[3] = (live_score, total_score);
                let mut j = 3;
                while j > 0 && cand_scores[j] > cand_scores[j - 1] {
                    cand_scores.swap(j, j - 1);
                    out.swap(j, j - 1);
                    j -= 1;
                }
            }
        }
        n
    }

    fn find_or_insert_pid(&mut self, pid: u32, tick: u32) -> Option<usize> {
        let mut free_idx = None;
        let mut oldest_idx = 0_usize;
        let mut oldest_tick = u32::MAX;

        for (i, slot) in self.pid_slots.iter().enumerate() {
            if slot.active && slot.pid == pid {
                return Some(i);
            }
            if !slot.active && free_idx.is_none() {
                free_idx = Some(i);
            }
            if slot.seen_tick < oldest_tick {
                oldest_tick = slot.seen_tick;
                oldest_idx = i;
            }
        }

        let idx = free_idx.unwrap_or(oldest_idx);
        let (name, exe_path) = self.resolve_pid_name_cached(pid, tick);
        self.pid_slots[idx] = PidSlot {
            active: true,
            seen_tick: tick,
            pid,
            name,
            exe_path,
            ..PidSlot::default()
        };
        Some(idx)
    }

    fn resolve_pid_name_cached(
        &mut self,
        pid: u32,
        tick: u32,
    ) -> (ArrayString<48>, ArrayString<MAX_EXE_PATH_LEN>) {
        if let Some(resolved) = resolve_pid_name_direct(pid) {
            return resolved;
        }
        #[cfg(windows)]
        {
            if self.toolhelp_tick != tick {
                refresh_toolhelp_names(&mut self.toolhelp_cache);
                self.toolhelp_tick = tick;
            }
            if let Ok(pos) = self.toolhelp_cache.binary_search_by_key(&pid, |&(p, _)| p) {
                return (self.toolhelp_cache[pos].1, ArrayString::new());
            }
        }
        let mut fallback = ArrayString::<48>::new();
        let _ = write!(fallback, "pid-{pid}");
        (fallback, ArrayString::new())
    }

    fn record_estats_sample(&mut self, conn_hash: u64, in_bytes: u64, out_bytes: u64, tick: u32) -> (u64, u64) {
        if in_bytes >= MAX_SANE_ESTATS_COUNTER || out_bytes >= MAX_SANE_ESTATS_COUNTER {
            return (0, 0);
        }

        let mut free_idx = None;
        let mut oldest_idx = 0_usize;
        let mut oldest_tick = u32::MAX;

        for (i, slot) in self.estats_slots.iter_mut().enumerate() {
            if slot.active && slot.conn_hash == conn_hash {
                slot.seen_tick = tick;
                // Guard against counter wrap/reset when an ephemeral port is reused.
                if in_bytes < slot.prev_in || out_bytes < slot.prev_out {
                    slot.prev_in = in_bytes;
                    slot.prev_out = out_bytes;
                    return (0, 0);
                }
                let rx_d = in_bytes - slot.prev_in;
                let tx_d = out_bytes - slot.prev_out;
                slot.prev_in = in_bytes;
                slot.prev_out = out_bytes;
                if rx_d > MAX_SANE_SINGLE_TICK_DELTA || tx_d > MAX_SANE_SINGLE_TICK_DELTA {
                    return (0, 0);
                }
                return (rx_d, tx_d);
            }
            if !slot.active && free_idx.is_none() {
                free_idx = Some(i);
            }
            if slot.seen_tick < oldest_tick {
                oldest_tick = slot.seen_tick;
                oldest_idx = i;
            }
        }

        let idx = free_idx.unwrap_or(oldest_idx);
        self.estats_slots[idx] = EstatsSlot {
            active: true,
            seen_tick: tick,
            conn_hash,
            prev_in: in_bytes,
            prev_out: out_bytes,
        };
        (0, 0)
    }

    #[cfg(windows)]
    fn collect_active_sockets(&mut self, tick: u32, use_estats: bool) {
        use windows_sys::Win32::Foundation::NO_ERROR;
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            GetPerTcpConnectionEStats, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_LH,
            MIB_TCPROW_OWNER_PID, MIB_UDP6ROW_OWNER_PID, MIB_UDPROW_OWNER_PID,
            SetPerTcpConnectionEStats, TCP_ESTATS_DATA_ROD_v0, TCP_ESTATS_DATA_RW_v0,
            TcpConnectionEstatsData,
        };

        const AF_INET_U32: u32 = 2;
        const AF_INET6_U32: u32 = 23;
        const LOOPBACK_V6: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];

        // 1. IPv4 TCP connections
        if self.fill_tcp_table(AF_INET_U32) {
            let count = table_entry_count(&self.scratch_buf);
            let row_sz = core::mem::size_of::<MIB_TCPROW_OWNER_PID>();
            if 4 + count * row_sz <= self.scratch_buf.len() {
                for i in 0..count {
                    let row = unsafe {
                        core::ptr::read_unaligned(
                            self.scratch_buf
                                .as_ptr()
                                .add(4 + i * row_sz)
                                .cast::<MIB_TCPROW_OWNER_PID>(),
                        )
                    };
                    if !is_active_tcp_state(row.dwState) {
                        continue;
                    }
                    let remote_b0 = row.dwRemoteAddr.to_ne_bytes()[0];
                    let local_b0 = row.dwLocalAddr.to_ne_bytes()[0];
                    if row.dwRemoteAddr == 0 || remote_b0 == 127 || local_b0 == 127 {
                        continue;
                    }
                    if let Some(pid_idx) = self.find_or_insert_pid(row.dwOwningPid, tick) {
                        self.pid_slots[pid_idx].seen_tick = tick;
                        self.pid_slots[pid_idx].tcp_conns =
                            self.pid_slots[pid_idx].tcp_conns.saturating_add(1);

                        if use_estats && row.dwState == 5 && !self.estats_forbidden {
                            let mut row_lh: MIB_TCPROW_LH = unsafe { core::mem::zeroed() };
                            unsafe {
                                core::ptr::copy_nonoverlapping(
                                    (&row as *const MIB_TCPROW_OWNER_PID).cast::<u8>(),
                                    (&mut row_lh as *mut MIB_TCPROW_LH).cast::<u8>(),
                                    core::mem::size_of::<MIB_TCPROW_LH>().min(20),
                                );
                            }
                            let mut rw: TCP_ESTATS_DATA_RW_v0 = unsafe { core::mem::zeroed() };
                            let mut rod: TCP_ESTATS_DATA_ROD_v0 = unsafe { core::mem::zeroed() };
                            let mut res = unsafe {
                                GetPerTcpConnectionEStats(
                                    &mut row_lh,
                                    TcpConnectionEstatsData,
                                    (&mut rw as *mut TCP_ESTATS_DATA_RW_v0).cast(),
                                    0,
                                    core::mem::size_of::<TCP_ESTATS_DATA_RW_v0>() as u32,
                                    core::ptr::null_mut(),
                                    0,
                                    0,
                                    (&mut rod as *mut TCP_ESTATS_DATA_ROD_v0).cast(),
                                    0,
                                    core::mem::size_of::<TCP_ESTATS_DATA_ROD_v0>() as u32,
                                )
                            };
                            // GetPerTcpConnectionEStats returns NO_ERROR even when EnableCollection == FALSE;
                            // verify rw byte 0 before trusting `rod`.
                            let mut enabled = res == NO_ERROR && estats_rw_is_enabled(&rw);
                            if !enabled {
                                let mut set_rw: TCP_ESTATS_DATA_RW_v0 =
                                    unsafe { core::mem::zeroed() };
                                unsafe {
                                    *(&mut set_rw as *mut TCP_ESTATS_DATA_RW_v0).cast::<u8>() = 1;
                                }
                                let enable_res = unsafe {
                                    SetPerTcpConnectionEStats(
                                        &mut row_lh,
                                        TcpConnectionEstatsData,
                                        (&mut set_rw as *mut TCP_ESTATS_DATA_RW_v0).cast(),
                                        0,
                                        core::mem::size_of::<TCP_ESTATS_DATA_RW_v0>() as u32,
                                        0,
                                    )
                                };
                                if enable_res == 5 {
                                    // ERROR_ACCESS_DENIED (non-elevated)
                                    self.estats_forbidden = true;
                                } else if enable_res == NO_ERROR {
                                    rw = unsafe { core::mem::zeroed() };
                                    rod = unsafe { core::mem::zeroed() };
                                    res = unsafe {
                                        GetPerTcpConnectionEStats(
                                            &mut row_lh,
                                            TcpConnectionEstatsData,
                                            (&mut rw as *mut TCP_ESTATS_DATA_RW_v0).cast(),
                                            0,
                                            core::mem::size_of::<TCP_ESTATS_DATA_RW_v0>() as u32,
                                            core::ptr::null_mut(),
                                            0,
                                            0,
                                            (&mut rod as *mut TCP_ESTATS_DATA_ROD_v0).cast(),
                                            0,
                                            core::mem::size_of::<TCP_ESTATS_DATA_ROD_v0>() as u32,
                                        )
                                    };
                                    enabled = res == NO_ERROR && estats_rw_is_enabled(&rw);
                                }
                            }
                            if enabled
                                && rod.DataBytesIn < MAX_SANE_ESTATS_COUNTER
                                && rod.DataBytesOut < MAX_SANE_ESTATS_COUNTER
                            {
                                self.exact_counters = true;
                                let h = hash_tcp4_row(&row);
                                let (rx_d, tx_d) = self.record_estats_sample(
                                    h,
                                    rod.DataBytesIn,
                                    rod.DataBytesOut,
                                    tick,
                                );
                                self.pid_slots[pid_idx].estats_rx_delta =
                                    self.pid_slots[pid_idx].estats_rx_delta.saturating_add(rx_d);
                                self.pid_slots[pid_idx].estats_tx_delta =
                                    self.pid_slots[pid_idx].estats_tx_delta.saturating_add(tx_d);
                            }
                        }
                    }
                }
            }
        }

        // 2. IPv6 TCP connections
        if self.fill_tcp_table(AF_INET6_U32) {
            let count = table_entry_count(&self.scratch_buf);
            let row_sz = core::mem::size_of::<MIB_TCP6ROW_OWNER_PID>();
            if 4 + count * row_sz <= self.scratch_buf.len() {
                for i in 0..count {
                    let row = unsafe {
                        core::ptr::read_unaligned(
                            self.scratch_buf
                                .as_ptr()
                                .add(4 + i * row_sz)
                                .cast::<MIB_TCP6ROW_OWNER_PID>(),
                        )
                    };
                    if !is_active_tcp_state(row.dwState) {
                        continue;
                    }
                    if row.ucRemoteAddr == LOOPBACK_V6
                        || row.ucRemoteAddr == [0; 16]
                        || row.ucLocalAddr == LOOPBACK_V6
                    {
                        continue;
                    }
                    if let Some(pid_idx) = self.find_or_insert_pid(row.dwOwningPid, tick) {
                        self.pid_slots[pid_idx].seen_tick = tick;
                        self.pid_slots[pid_idx].tcp_conns =
                            self.pid_slots[pid_idx].tcp_conns.saturating_add(1);
                    }
                }
            }
        }

        // 3. IPv4 UDP endpoints (tracks QUIC/HTTP3, VoIP, gaming)
        if self.fill_udp_table(AF_INET_U32) {
            let count = table_entry_count(&self.scratch_buf);
            let row_sz = core::mem::size_of::<MIB_UDPROW_OWNER_PID>();
            if 4 + count * row_sz <= self.scratch_buf.len() {
                for i in 0..count {
                    let row = unsafe {
                        core::ptr::read_unaligned(
                            self.scratch_buf
                                .as_ptr()
                                .add(4 + i * row_sz)
                                .cast::<MIB_UDPROW_OWNER_PID>(),
                        )
                    };
                    if row.dwLocalAddr.to_ne_bytes()[0] == 127 {
                        continue;
                    }
                    if let Some(pid_idx) = self.find_or_insert_pid(row.dwOwningPid, tick) {
                        self.pid_slots[pid_idx].seen_tick = tick;
                        self.pid_slots[pid_idx].udp_endpoints =
                            self.pid_slots[pid_idx].udp_endpoints.saturating_add(1);
                    }
                }
            }
        }

        // 4. IPv6 UDP endpoints
        if self.fill_udp_table(AF_INET6_U32) {
            let count = table_entry_count(&self.scratch_buf);
            let row_sz = core::mem::size_of::<MIB_UDP6ROW_OWNER_PID>();
            if 4 + count * row_sz <= self.scratch_buf.len() {
                for i in 0..count {
                    let row = unsafe {
                        core::ptr::read_unaligned(
                            self.scratch_buf
                                .as_ptr()
                                .add(4 + i * row_sz)
                                .cast::<MIB_UDP6ROW_OWNER_PID>(),
                        )
                    };
                    if row.ucLocalAddr == LOOPBACK_V6 {
                        continue;
                    }
                    if let Some(pid_idx) = self.find_or_insert_pid(row.dwOwningPid, tick) {
                        self.pid_slots[pid_idx].seen_tick = tick;
                        self.pid_slots[pid_idx].udp_endpoints =
                            self.pid_slots[pid_idx].udp_endpoints.saturating_add(1);
                    }
                }
            }
        }
    }

    #[cfg(windows)]
    fn fill_tcp_table(&mut self, af: u32) -> bool {
        use windows_sys::Win32::Foundation::NO_ERROR;
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            GetExtendedTcpTable, TCP_TABLE_OWNER_PID_ALL,
        };

        let mut size: u32 = self.scratch_buf.len() as u32;
        if size < 4096 {
            self.scratch_buf.resize(8192, 0);
            size = self.scratch_buf.len() as u32;
        }
        let mut status = unsafe {
            GetExtendedTcpTable(
                self.scratch_buf.as_mut_ptr().cast(),
                &mut size,
                0,
                af,
                TCP_TABLE_OWNER_PID_ALL,
                0,
            )
        };
        if status == 122 && size > 0 {
            // ERROR_INSUFFICIENT_BUFFER
            self.scratch_buf.resize(size as usize + 512, 0);
            size = self.scratch_buf.len() as u32;
            status = unsafe {
                GetExtendedTcpTable(
                    self.scratch_buf.as_mut_ptr().cast(),
                    &mut size,
                    0,
                    af,
                    TCP_TABLE_OWNER_PID_ALL,
                    0,
                )
            };
        }
        status == NO_ERROR && self.scratch_buf.len() >= 4
    }

    #[cfg(windows)]
    fn fill_udp_table(&mut self, af: u32) -> bool {
        use windows_sys::Win32::Foundation::NO_ERROR;
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            GetExtendedUdpTable, UDP_TABLE_OWNER_PID,
        };

        let mut size: u32 = self.scratch_buf.len() as u32;
        if size < 4096 {
            self.scratch_buf.resize(8192, 0);
            size = self.scratch_buf.len() as u32;
        }
        let mut status = unsafe {
            GetExtendedUdpTable(
                self.scratch_buf.as_mut_ptr().cast(),
                &mut size,
                0,
                af,
                UDP_TABLE_OWNER_PID,
                0,
            )
        };
        if status == 122 && size > 0 {
            self.scratch_buf.resize(size as usize + 512, 0);
            size = self.scratch_buf.len() as u32;
            status = unsafe {
                GetExtendedUdpTable(
                    self.scratch_buf.as_mut_ptr().cast(),
                    &mut size,
                    0,
                    af,
                    UDP_TABLE_OWNER_PID,
                    0,
                )
            };
        }
        status == NO_ERROR && self.scratch_buf.len() >= 4
    }

    #[cfg(not(windows))]
    fn collect_active_sockets(&mut self, _tick: u32, _use_estats: bool) {}
}

impl Default for AppNetworkTracker {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
fn table_entry_count(buf: &[u8]) -> usize {
    if buf.len() < 4 {
        return 0;
    }
    u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize
}

#[cfg(windows)]
fn is_active_tcp_state(state: u32) -> bool {
    matches!(state, 3 | 5 | 6 | 7 | 8)
}

#[cfg(windows)]
fn hash_tcp4_row(row: &windows_sys::Win32::NetworkManagement::IpHelper::MIB_TCPROW_OWNER_PID) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for v in [
        row.dwLocalAddr,
        row.dwLocalPort,
        row.dwRemoteAddr,
        row.dwRemotePort,
        row.dwOwningPid,
    ] {
        for b in v.to_ne_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    h
}

#[cfg(windows)]
#[inline]
fn estats_rw_is_enabled(rw: &windows_sys::Win32::NetworkManagement::IpHelper::TCP_ESTATS_DATA_RW_v0) -> bool {
    // EnableCollection (`BOOLEAN` / `u8`) sits at offset 0 of TCP_ESTATS_DATA_RW_v0.
    unsafe { *(rw as *const _ as *const u8) != 0 }
}

#[cfg(windows)]
fn resolve_pid_name_direct(pid: u32) -> Option<(ArrayString<48>, ArrayString<MAX_EXE_PATH_LEN>)> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };

    let mut out = ArrayString::<48>::new();
    if pid == 0 {
        let _ = out.try_push_str("System Idle");
        return Some((out, ArrayString::new()));
    }
    if pid == 4 {
        let _ = out.try_push_str("System");
        return Some((out, ArrayString::new()));
    }

    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if !handle.is_null() {
        let mut wide = [0_u16; 520];
        let mut len = wide.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(handle, 0, wide.as_mut_ptr(), &mut len) };
        unsafe {
            CloseHandle(handle);
        }
        if ok != 0 && len > 0 {
            let slice = &wide[..len as usize];
            let start = slice
                .iter()
                .rposition(|&c| c == b'\\' as u16 || c == b'/' as u16)
                .map(|p| p + 1)
                .unwrap_or(0);
            for ch in char::decode_utf16(slice[start..].iter().copied()) {
                let c = ch.unwrap_or(char::REPLACEMENT_CHARACTER);
                if out.try_push(c).is_err() {
                    break;
                }
            }
            let mut full_path = ArrayString::<MAX_EXE_PATH_LEN>::new();
            for ch in char::decode_utf16(slice.iter().copied()) {
                let c = ch.unwrap_or(char::REPLACEMENT_CHARACTER);
                if full_path.try_push(c).is_err() {
                    full_path.clear();
                    break;
                }
            }
            if !out.is_empty() {
                return Some((out, full_path));
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn resolve_pid_name_direct(pid: u32) -> Option<(ArrayString<48>, ArrayString<MAX_EXE_PATH_LEN>)> {
    if pid == 0 {
        let mut out = ArrayString::<48>::new();
        let _ = out.try_push_str("System Idle");
        return Some((out, ArrayString::new()));
    }
    if pid == 4 {
        let mut out = ArrayString::<48>::new();
        let _ = out.try_push_str("System");
        return Some((out, ArrayString::new()));
    }
    None
}

#[cfg(windows)]
fn refresh_toolhelp_names(cache: &mut Vec<(u32, ArrayString<48>)>) {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };

    cache.clear();
    let snap = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snap == INVALID_HANDLE_VALUE || snap.is_null() {
        return;
    }

    let mut entry: PROCESSENTRY32W = unsafe { core::mem::zeroed() };
    entry.dwSize = core::mem::size_of::<PROCESSENTRY32W>() as u32;

    if unsafe { Process32FirstW(snap, &mut entry) } != 0 {
        loop {
            let end = entry
                .szExeFile
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(entry.szExeFile.len());
            let mut name = ArrayString::<48>::new();
            for ch in char::decode_utf16(entry.szExeFile[..end].iter().copied()) {
                let c = ch.unwrap_or(char::REPLACEMENT_CHARACTER);
                if name.try_push(c).is_err() {
                    break;
                }
            }
            if !name.is_empty() {
                cache.push((entry.th32ProcessID, name));
            }
            if unsafe { Process32NextW(snap, &mut entry) } == 0 {
                break;
            }
        }
    }

    unsafe {
        CloseHandle(snap);
    }
    cache.sort_unstable_by_key(|&(pid, _)| pid);
}

#[cfg(windows)]
fn query_pid_io_counters(pid: u32) -> (u64, u64) {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        GetProcessIoCounters, IO_COUNTERS, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    if pid <= 4 {
        return (0, 0);
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return (0, 0);
    }
    let mut io: IO_COUNTERS = unsafe { core::mem::zeroed() };
    let ok = unsafe { GetProcessIoCounters(handle, &mut io) };
    unsafe {
        CloseHandle(handle);
    }
    if ok != 0 {
        (io.ReadTransferCount, io.WriteTransferCount)
    } else {
        (0, 0)
    }
}

#[cfg(not(windows))]
fn query_pid_io_counters(_pid: u32) -> (u64, u64) {
    (0, 0)
}

/// Proportionally distributes remaining NIC `(rx_delta, tx_delta)` across active PIDs.
pub fn distribute_nic_bytes(
    nic_rx: u64,
    nic_tx: u64,
    weights: &[(u64, u64, u32)],
    out: &mut [(u64, u64)],
) {
    for slot in out.iter_mut() {
        *slot = (0, 0);
    }
    if weights.is_empty() || out.len() < weights.len() {
        return;
    }

    let sum_r: u128 = weights.iter().map(|w| w.0 as u128).sum();
    let sum_w: u128 = weights.iter().map(|w| w.1 as u128).sum();
    let sum_c: u128 = weights.iter().map(|w| w.2 as u128).sum();

    if nic_rx > 0 {
        let mut assigned = 0_u64;
        let mut top_idx = 0_usize;
        let mut top_val = 0_u128;
        for (i, w) in weights.iter().enumerate() {
            let share = if sum_r > 0 {
                let v = ((nic_rx as u128 * w.0 as u128) / sum_r) as u64;
                if (w.0 as u128) >= top_val {
                    top_val = w.0 as u128;
                    top_idx = i;
                }
                v
            } else if sum_c > 0 {
                let v = ((nic_rx as u128 * w.2 as u128) / sum_c) as u64;
                if (w.2 as u128) >= top_val {
                    top_val = w.2 as u128;
                    top_idx = i;
                }
                v
            } else {
                0
            };
            out[i].0 = share;
            assigned = assigned.saturating_add(share);
        }
        if assigned < nic_rx {
            out[top_idx].0 = out[top_idx].0.saturating_add(nic_rx - assigned);
        }
    }

    if nic_tx > 0 {
        let mut assigned = 0_u64;
        let mut top_idx = 0_usize;
        let mut top_val = 0_u128;
        for (i, w) in weights.iter().enumerate() {
            let share = if sum_w > 0 {
                let v = ((nic_tx as u128 * w.1 as u128) / sum_w) as u64;
                if (w.1 as u128) >= top_val {
                    top_val = w.1 as u128;
                    top_idx = i;
                }
                v
            } else if sum_c > 0 {
                let v = ((nic_tx as u128 * w.2 as u128) / sum_c) as u64;
                if (w.2 as u128) >= top_val {
                    top_val = w.2 as u128;
                    top_idx = i;
                }
                v
            } else {
                0
            };
            out[i].1 = share;
            assigned = assigned.saturating_add(share);
        }
        if assigned < nic_tx {
            out[top_idx].1 = out[top_idx].1.saturating_add(nic_tx - assigned);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppHistoryRecord {
    pub epoch_hour: u64,
    pub app: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
}

/// Persistent per-application hourly/daily usage log stored in `%APPDATA%\NetFlash\app_history.jsonl`.
#[derive(Clone, Debug, Default)]
pub struct PersistentAppHistory {
    records: BTreeMap<(u64, String), (u64, u64)>,
}

impl PersistentAppHistory {
    pub fn load_from_path(path: &Path) -> Self {
        Self::load_from_path_at(path, current_unix_secs(), local_utc_offset_secs())
    }

    fn load_from_path_at(path: &Path, now_unix: u64, offset_secs: i64) -> Self {
        let mut hist = Self::default();
        let Ok(file) = File::open(path) else {
            return hist;
        };
        let mut dropped_corrupt = false;
        let mut raw_lines = 0_usize;
        let reader = BufReader::new(file);
        for line in reader.lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(rec) = serde_json::from_str::<AppHistoryRecord>(trimmed) {
                if !is_sane_app_record(&rec, now_unix) {
                    dropped_corrupt = true;
                    continue;
                }
                raw_lines += 1;
                hist.merge_record_at(&rec, now_unix);
            } else {
                dropped_corrupt = true;
            }
        }
        let rollup_cutoff_hour = now_unix.saturating_sub(48 * 3600) / 3600;
        let max_hourly_merged = MAX_SANE_HOURLY_APP_BYTES.saturating_mul(2);
        let max_daily_merged = MAX_SANE_DAILY_APP_BYTES.saturating_mul(2);
        let before = hist.records.len();
        hist.records.retain(|(hour, _), (rx, tx)| {
            let limit = if *hour >= rollup_cutoff_hour {
                max_hourly_merged
            } else {
                max_daily_merged
            };
            *rx <= limit && *tx <= limit
        });
        if hist.records.len() != before {
            dropped_corrupt = true;
        }
        let rolled = hist.rollup_and_prune_with_offset(now_unix, offset_secs);
        if dropped_corrupt || rolled || raw_lines > hist.records.len() {
            let _ = hist.rewrite_compacted(path);
        }
        hist
    }

    /// Clears all persisted per-app history records and writes an empty file.
    pub fn clear_all(&mut self, path: &Path) -> std::io::Result<()> {
        self.records.clear();
        self.rewrite_compacted(path)
    }

    fn merge_record_at(&mut self, rec: &AppHistoryRecord, now_unix: u64) {
        if !is_sane_app_record(rec, now_unix) {
            return;
        }
        let entry = self
            .records
            .entry((rec.epoch_hour, rec.app.clone()))
            .or_insert((0, 0));
        entry.0 = entry.0.saturating_add(rec.rx_bytes);
        entry.1 = entry.1.saturating_add(rec.tx_bytes);
    }

    pub fn record_deltas_and_append(
        &mut self,
        path: &Path,
        unix_secs: u64,
        deltas: &[(String, u64, u64)],
    ) {
        if deltas.is_empty() {
            return;
        }
        let epoch_hour = unix_secs / 3600;
        let mut appended = Vec::new();
        for (app, rx, tx) in deltas {
            if *rx == 0 && *tx == 0 {
                continue;
            }
            let rec = AppHistoryRecord {
                epoch_hour,
                app: app.clone(),
                rx_bytes: *rx,
                tx_bytes: *tx,
            };
            self.merge_record_at(&rec, unix_secs);
            appended.push(rec);
        }
        if appended.is_empty() {
            return;
        }

        let rolled = self.rollup_and_prune_with_offset(unix_secs, local_utc_offset_secs());
        if rolled {
            let _ = self.rewrite_compacted(path);
            return;
        }

        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            for rec in appended {
                if let Ok(line) = serde_json::to_string(&rec) {
                    let _ = writeln!(file, "{line}");
                }
            }
        }
    }

    /// Merges hourly per-app records older than 48h into one record per local day per app,
    /// prunes records older than 45 days, and caps each bucket to `MAX_APPS_PER_BUCKET` names.
    /// Returns `true` if records changed.
    pub fn rollup_and_prune_with_offset(&mut self, now_unix: u64, offset_secs: i64) -> bool {
        let prune_cutoff_hour = now_unix.saturating_sub(45 * 86_400) / 3600;
        let rollup_cutoff_hour = now_unix.saturating_sub(48 * 3600) / 3600;

        let mut merged: BTreeMap<(u64, String), (u64, u64)> = BTreeMap::new();
        let mut changed = false;

        for ((epoch_hour, app), &(rx, tx)) in &self.records {
            if *epoch_hour < prune_cutoff_hour {
                changed = true;
                continue;
            }
            let target_hour = if *epoch_hour < rollup_cutoff_hour {
                let canonical = canonical_day_epoch_hour(*epoch_hour, offset_secs);
                if canonical != *epoch_hour {
                    changed = true;
                }
                canonical
            } else {
                *epoch_hour
            };

            let key = (target_hour, app.clone());
            if let Some(entry) = merged.get_mut(&key) {
                entry.0 = entry.0.saturating_add(rx);
                entry.1 = entry.1.saturating_add(tx);
                changed = true;
            } else {
                merged.insert(key, (rx, tx));
            }
        }

        if changed {
            self.records = merged;
        }
        if self.enforce_per_bucket_cap() {
            changed = true;
        }
        changed
    }

    /// Keeps at most `MAX_APPS_PER_BUCKET` distinct app entries per `epoch_hour` bucket,
    /// folding any remaining long tail into one `"Other"` entry per bucket.
    pub fn enforce_per_bucket_cap(&mut self) -> bool {
        let mut over_cap_hours: Vec<u64> = Vec::new();
        let mut cur_hour: Option<u64> = None;
        let mut cur_count: usize = 0;

        for &(hour, _) in self.records.keys() {
            if cur_hour == Some(hour) {
                cur_count += 1;
            } else {
                if let Some(h) = cur_hour {
                    if cur_count > MAX_APPS_PER_BUCKET {
                        over_cap_hours.push(h);
                    }
                }
                cur_hour = Some(hour);
                cur_count = 1;
            }
        }
        if let Some(h) = cur_hour {
            if cur_count > MAX_APPS_PER_BUCKET {
                over_cap_hours.push(h);
            }
        }

        if over_cap_hours.is_empty() {
            return false;
        }

        for hour in over_cap_hours {
            let bucket_keys: Vec<(u64, String)> = self
                .records
                .range((hour, String::new())..=(hour, "\u{10ffff}".to_string()))
                .map(|(k, _)| k.clone())
                .collect();

            let mut other_rx = 0_u64;
            let mut other_tx = 0_u64;
            let mut named: Vec<(String, u64, u64)> = Vec::with_capacity(bucket_keys.len());
            for key in bucket_keys {
                if let Some((rx, tx)) = self.records.remove(&key) {
                    if key.1 == OTHER_APP_NAME {
                        other_rx = other_rx.saturating_add(rx);
                        other_tx = other_tx.saturating_add(tx);
                    } else {
                        named.push((key.1, rx, tx));
                    }
                }
            }

            named.sort_by(|a, b| {
                b.1.saturating_add(b.2)
                    .cmp(&a.1.saturating_add(a.2))
                    .then_with(|| a.0.cmp(&b.0))
            });

            let keep_named = MAX_APPS_PER_BUCKET.saturating_sub(1);
            for (idx, (app, rx, tx)) in named.into_iter().enumerate() {
                if idx < keep_named {
                    self.records.insert((hour, app), (rx, tx));
                } else {
                    other_rx = other_rx.saturating_add(rx);
                    other_tx = other_tx.saturating_add(tx);
                }
            }
            self.records
                .insert((hour, OTHER_APP_NAME.to_string()), (other_rx, other_tx));
        }
        true
    }

    pub fn rewrite_compacted(&mut self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp_path = path.with_extension("jsonl.tmp");
        {
            let file = File::create(&tmp_path)?;
            let mut writer = BufWriter::new(file);
            for ((epoch_hour, app), (rx_bytes, tx_bytes)) in &self.records {
                let rec = AppHistoryRecord {
                    epoch_hour: *epoch_hour,
                    app: app.clone(),
                    rx_bytes: *rx_bytes,
                    tx_bytes: *tx_bytes,
                };
                let line = serde_json::to_string(&rec)
                    .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
                writeln!(writer, "{line}")?;
            }
            writer.flush()?;
        }
        fs::rename(&tmp_path, path)?;
        Ok(())
    }

    #[allow(dead_code)]
    pub fn prune_older_than_days(&mut self, now_unix: u64, keep_days: u64) {
        let cutoff_hour = now_unix.saturating_sub(keep_days * 86_400) / 3600;
        self.records.retain(|(hour, _), _| *hour >= cutoff_hour);
    }

    /// Aggregates top per-app usage for the selected history range and overlays live rates.
    pub fn aggregate_for_range(
        &self,
        range: HistoryRange,
        session_apps: &[AppUsageEntry],
        now_unix: u64,
    ) -> Vec<AppUsageEntry> {
        aggregate_app_history_with_offset(
            &self.records,
            range,
            session_apps,
            now_unix,
            local_utc_offset_secs(),
        )
    }
}

#[inline]
fn is_sane_app_record(rec: &AppHistoryRecord, now_unix: u64) -> bool {
    let rollup_cutoff_hour = now_unix.saturating_sub(48 * 3600) / 3600;
    let limit = if rec.epoch_hour >= rollup_cutoff_hour {
        MAX_SANE_HOURLY_APP_BYTES
    } else {
        MAX_SANE_DAILY_APP_BYTES
    };
    if rec.rx_bytes > limit || rec.tx_bytes > limit {
        return false;
    }
    if rec.app.starts_with("pid-") && rec.rx_bytes.saturating_add(rec.tx_bytes) > (10_u64 << 30) {
        return false;
    }
    true
}

pub fn aggregate_app_history_with_offset(
    records: &BTreeMap<(u64, String), (u64, u64)>,
    range: HistoryRange,
    session_apps: &[AppUsageEntry],
    now_unix: u64,
    offset_secs: i64,
) -> Vec<AppUsageEntry> {
    if range == HistoryRange::LastHour {
        let mut out = session_apps.to_vec();
        out.sort_by(|a, b| {
            (b.total_rx_bytes + b.total_tx_bytes)
                .cmp(&(a.total_rx_bytes + a.total_tx_bytes))
                .then((b.rx_bps + b.tx_bps).cmp(&(a.rx_bps + a.tx_bps)))
        });
        out.truncate(64);
        return out;
    }

    let local_now = (now_unix as i64) + offset_secs;
    let today_day = local_now.div_euclid(86_400);
    let min_day = match range {
        HistoryRange::TodayHourly => today_day,
        HistoryRange::Last7Days => today_day - 6,
        HistoryRange::Last30Days => today_day - 29,
        HistoryRange::LastHour => today_day,
    };

    let mut merged: BTreeMap<String, AppUsageEntry> = BTreeMap::new();
    for ((epoch_hour, app_name), &(rx, tx)) in records {
        let rec_mid_utc = (*epoch_hour as i64) * 3600 + 1800;
        let rec_day = (rec_mid_utc + offset_secs).div_euclid(86_400);
        if rec_day >= min_day && rec_day <= today_day {
            let entry = merged
                .entry(app_name.clone())
                .or_insert_with(|| AppUsageEntry {
                    name: app_name.clone(),
                    ..AppUsageEntry::default()
                });
            entry.total_rx_bytes = entry.total_rx_bytes.saturating_add(rx);
            entry.total_tx_bytes = entry.total_tx_bytes.saturating_add(tx);
        }
    }

    // Overlay live rates and any unflushed session traffic
    for live in session_apps {
        let entry = merged
            .entry(live.name.clone())
            .or_insert_with(|| AppUsageEntry {
                name: live.name.clone(),
                ..AppUsageEntry::default()
            });
        entry.active_connections = live.active_connections;
        entry.rx_bps = live.rx_bps;
        entry.tx_bps = live.tx_bps;
        if entry.exe_path.is_none() {
            entry.exe_path = live.exe_path.clone();
        }
        if entry.total_rx_bytes < live.total_rx_bytes {
            entry.total_rx_bytes = live.total_rx_bytes;
        }
        if entry.total_tx_bytes < live.total_tx_bytes {
            entry.total_tx_bytes = live.total_tx_bytes;
        }
    }

    let mut out: Vec<AppUsageEntry> = merged.into_values().collect();
    out.sort_by(|a, b| {
        (b.total_rx_bytes + b.total_tx_bytes)
            .cmp(&(a.total_rx_bytes + a.total_tx_bytes))
            .then((b.rx_bps + b.tx_bps).cmp(&(a.rx_bps + a.tx_bps)))
            .then(a.name.cmp(&b.name))
    });
    out.truncate(64);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proportional_distribution_conserves_total_nic_bytes() {
        let weights = [(300_u64, 100_u64, 2_u32), (100, 300, 1)];
        let mut out = [(0_u64, 0_u64); 2];
        distribute_nic_bytes(1000, 800, &weights, &mut out);

        assert_eq!(out[0].0 + out[1].0, 1000);
        assert_eq!(out[0].1 + out[1].1, 800);
        assert_eq!(out[0].0, 750);
        assert_eq!(out[1].0, 250);
        assert_eq!(out[0].1, 200);
        assert_eq!(out[1].1, 600);

        // Falls back to active connection weights when process I/O counters are flat
        let flat = [(0_u64, 0_u64, 3_u32), (0, 0, 1)];
        distribute_nic_bytes(400, 0, &flat, &mut out);
        assert_eq!(out[0].0, 300);
        assert_eq!(out[1].0, 100);
    }

    #[test]
    fn persistent_app_history_saves_reloads_and_aggregates_ranges() {
        let dir = std::env::temp_dir().join(format!("netflash_apphist_test_{}", std::process::id()));
        let path = dir.join("app_history.jsonl");
        let _ = fs::remove_dir_all(&dir);

        let today_days = (current_unix_secs() / 86_400) as i64;
        let base_unix = (today_days as u64) * 86_400 + 12 * 3600 + 1800;

        let mut hist = PersistentAppHistory::default();
        hist.record_deltas_and_append(
            &path,
            base_unix,
            &[
                ("chrome.exe".to_string(), 2000, 500),
                ("discord.exe".to_string(), 1000, 200),
            ],
        );
        hist.record_deltas_and_append(
            &path,
            base_unix - 3 * 86_400,
            &[("steam.exe".to_string(), 5000, 400)],
        );

        let reloaded = PersistentAppHistory::load_from_path(&path);
        let today_apps = aggregate_app_history_with_offset(
            &reloaded.records,
            HistoryRange::TodayHourly,
            &[],
            base_unix,
            0,
        );
        assert_eq!(today_apps.len(), 2);
        assert_eq!(today_apps[0].name, "chrome.exe");
        assert_eq!(today_apps[0].total_rx_bytes, 2000);

        let seven_apps = aggregate_app_history_with_offset(
            &reloaded.records,
            HistoryRange::Last7Days,
            &[],
            base_unix,
            0,
        );
        assert_eq!(seven_apps.len(), 3);
        assert_eq!(seven_apps[0].name, "steam.exe");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tracker_rejects_sentinel_estats_and_heals_poisoned_history() {
        let mut tracker = AppNetworkTracker::new();
        assert_eq!(tracker.record_estats_sample(42, u64::MAX, u64::MAX, 1), (0, 0));
        assert_eq!(tracker.record_estats_sample(42, 1000, 500, 2), (0, 0));
        assert_eq!(tracker.record_estats_sample(42, 2500, 900, 3), (1500, 400));
        // Port reuse counter reset should return (0, 0) rather than an inflated delta.
        assert_eq!(tracker.record_estats_sample(42, 100, 50, 4), (0, 0));

        let dir = std::env::temp_dir().join(format!("netflash_heal_test_{}", std::process::id()));
        let path = dir.join("app_history.jsonl");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");

        let hour = current_unix_secs() / 3600;
        let poisoned = format!(
            "{{\"epoch_hour\":{hour},\"app\":\"SearchHost.exe\",\"rx_bytes\":18446744073709551615,\"tx_bytes\":0}}\n\
             {{\"epoch_hour\":{hour},\"app\":\"chrome.exe\",\"rx_bytes\":4096,\"tx_bytes\":1024}}\n"
        );
        fs::write(&path, poisoned).expect("write poisoned history");

        let mut healed = PersistentAppHistory::load_from_path(&path);
        assert_eq!(healed.records.len(), 1);
        assert_eq!(healed.records.get(&(hour, "chrome.exe".to_string())), Some(&(4096, 1024)));

        // Rewritten file on disk must no longer contain the poisoned u64::MAX entry.
        let disk_contents = fs::read_to_string(&path).expect("read healed history");
        assert!(!disk_contents.contains("SearchHost.exe"));
        assert!(disk_contents.contains("chrome.exe"));

        healed.clear_all(&path).expect("clear history");
        assert!(healed.records.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tracking_mode_respects_toggle_and_elevation() {
        let mut tracker = AppNetworkTracker::new();
        tracker.is_elevated = false;
        tracker.estats_forbidden = false;
        assert_eq!(tracker.tracking_mode(false), AppTrackingMode::Estimate);
        assert_eq!(
            tracker.tracking_mode(true),
            AppTrackingMode::ExactRequestedButNotElevated
        );

        tracker.is_elevated = true;
        assert_eq!(tracker.tracking_mode(false), AppTrackingMode::Estimate);
        assert_eq!(tracker.tracking_mode(true), AppTrackingMode::ExactActive);

        tracker.estats_forbidden = true;
        assert_eq!(
            tracker.tracking_mode(true),
            AppTrackingMode::ExactRequestedButNotElevated
        );
    }

    #[test]
    fn app_history_rolls_48h_to_daily_prunes_45_days_and_preserves_25_plus_apps() {
        let dir = std::env::temp_dir().join(format!("netflash_app_rollup_test_{}", std::process::id()));
        let path = dir.join("app_history.jsonl");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");

        let now_unix = 2_000_000_000_u64;
        let cur_h = now_unix / 3600;
        let old_5d_h = cur_h - 5 * 24;
        let old_20d_h = cur_h - 20 * 24;
        let expired_h = cur_h - 46 * 24;

        let mut raw_jsonl = String::new();
        for idx in 1..=28_u64 {
            let app = format!("app{idx:02}.exe");
            raw_jsonl.push_str(&format!(
                "{{\"epoch_hour\":{old_5d_h},\"app\":\"{app}\",\"rx_bytes\":{},\"tx_bytes\":100}}\n",
                idx * 1000
            ));
            raw_jsonl.push_str(&format!(
                "{{\"epoch_hour\":{},\"app\":\"{app}\",\"rx_bytes\":500,\"tx_bytes\":50}}\n",
                old_5d_h + 1
            ));
            raw_jsonl.push_str(&format!(
                "{{\"epoch_hour\":{old_20d_h},\"app\":\"{app}\",\"rx_bytes\":200,\"tx_bytes\":20}}\n"
            ));
        }
        raw_jsonl.push_str(&format!(
            "{{\"epoch_hour\":{expired_h},\"app\":\"old.exe\",\"rx_bytes\":9999,\"tx_bytes\":999}}\n"
        ));
        fs::write(&path, raw_jsonl).expect("write old format jsonl");

        let loaded = PersistentAppHistory::load_from_path_at(&path, now_unix, 0);
        // Expired app (>45d) must be pruned, and all 28 apps across 5d & 20d retained (28 * 2 = 56 rolled keys).
        assert_eq!(loaded.records.len(), 56);

        let seven_days = aggregate_app_history_with_offset(
            &loaded.records,
            HistoryRange::Last7Days,
            &[],
            now_unix,
            0,
        );
        assert_eq!(seven_days.len(), 28);
        assert_eq!(seven_days[0].name, "app28.exe");
        assert_eq!(seven_days[0].total_rx_bytes, 28_500);
        assert_eq!(seven_days[0].total_tx_bytes, 150);

        let thirty_days = aggregate_app_history_with_offset(
            &loaded.records,
            HistoryRange::Last30Days,
            &[],
            now_unix,
            0,
        );
        assert_eq!(thirty_days.len(), 28);
        assert_eq!(thirty_days[0].total_rx_bytes, 28_700);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn app_history_enforces_200gib_hourly_and_4tib_daily_limits() {
        let now_unix = 2_000_000_000_u64;
        let cur_h = now_unix / 3600;
        let recent_h = cur_h - 2;
        let rolled_h = cur_h - 96;

        let gib = 1024_u64 * 1024 * 1024;
        let tib = 1024_u64 * gib;

        assert!(is_sane_app_record(
            &AppHistoryRecord {
                epoch_hour: recent_h,
                app: "ok_hour.exe".to_string(),
                rx_bytes: 150 * gib,
                tx_bytes: 10 * gib,
            },
            now_unix
        ));
        assert!(!is_sane_app_record(
            &AppHistoryRecord {
                epoch_hour: recent_h,
                app: "bad_hour.exe".to_string(),
                rx_bytes: 250 * gib,
                tx_bytes: 0,
            },
            now_unix
        ));
        assert!(is_sane_app_record(
            &AppHistoryRecord {
                epoch_hour: rolled_h,
                app: "ok_day.exe".to_string(),
                rx_bytes: tib,
                tx_bytes: 200 * gib,
            },
            now_unix
        ));
        assert!(!is_sane_app_record(
            &AppHistoryRecord {
                epoch_hour: rolled_h,
                app: "bad_day.exe".to_string(),
                rx_bytes: 5 * tib,
                tx_bytes: 0,
            },
            now_unix
        ));
    }

    #[test]
    fn app_history_caps_distinct_apps_per_bucket_and_folds_tail_into_other() {
        let dir = std::env::temp_dir().join(format!("netflash_cap_test_{}", std::process::id()));
        let path = dir.join("app_history.jsonl");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");

        let now_unix = 2_000_000_000_u64;
        let cur_h = now_unix / 3600;
        let old_h = cur_h - 72;

        // Write 90 distinct apps into both a recent hour and an old hour (rolled up on load).
        let mut raw = String::new();
        for i in 1..=90_u64 {
            let rx = i * 100;
            raw.push_str(&format!(
                "{{\"epoch_hour\":{cur_h},\"app\":\"h_{i:03}.exe\",\"rx_bytes\":{rx},\"tx_bytes\":1}}\n"
            ));
            raw.push_str(&format!(
                "{{\"epoch_hour\":{old_h},\"app\":\"d_{i:03}.exe\",\"rx_bytes\":{rx},\"tx_bytes\":2}}\n"
            ));
        }
        fs::write(&path, raw).expect("write uncapped jsonl");

        let mut loaded = PersistentAppHistory::load_from_path_at(&path, now_unix, 0);
        let rolled_h = canonical_day_epoch_hour(old_h, 0);

        let cur_entries: Vec<_> = loaded
            .records
            .iter()
            .filter(|((h, _), _)| *h == cur_h)
            .collect();
        let rolled_entries: Vec<_> = loaded
            .records
            .iter()
            .filter(|((h, _), _)| *h == rolled_h)
            .collect();
        assert_eq!(cur_entries.len(), MAX_APPS_PER_BUCKET);
        assert_eq!(rolled_entries.len(), MAX_APPS_PER_BUCKET);

        // Tail apps 1..=27 (27 apps) fold into "Other"; total rx for 1..=27 is 100 * (27*28/2) = 37800.
        let &(_, &(other_cur_rx, other_cur_tx)) = cur_entries
            .iter()
            .find(|((_, app), _)| app == OTHER_APP_NAME)
            .expect("cur bucket should contain Other");
        assert_eq!(other_cur_rx, 37_800);
        assert_eq!(other_cur_tx, 27);

        let &(_, &(other_old_rx, other_old_tx)) = rolled_entries
            .iter()
            .find(|((_, app), _)| app == OTHER_APP_NAME)
            .expect("rolled bucket should contain Other");
        assert_eq!(other_old_rx, 37_800);
        assert_eq!(other_old_tx, 54);

        // Verify flush also enforces the 64-app cap when flushing many new ephemeral names.
        let extra_deltas: Vec<(String, u64, u64)> = (91..=140_u64)
            .map(|i| (format!("temp_{i}.exe"), 50, 1))
            .collect();
        loaded.record_deltas_and_append(&path, now_unix, &extra_deltas);

        let cur_count_after = loaded
            .records
            .keys()
            .filter(|(h, _)| *h == cur_h)
            .count();
        assert_eq!(cur_count_after, MAX_APPS_PER_BUCKET);

        let reloaded_lines = fs::read_to_string(&path)
            .expect("read compacted file")
            .lines()
            .count();
        assert_eq!(reloaded_lines, MAX_APPS_PER_BUCKET * 2);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn app_usage_entry_deserializes_legacy_json_without_exe_path() {
        let legacy_json = r#"{"name":"chrome.exe","active_connections":3,"rx_bps":100,"tx_bps":50,"total_rx_bytes":1000,"total_tx_bytes":500}"#;
        let parsed: AppUsageEntry = serde_json::from_str(legacy_json).expect("decode legacy");
        assert_eq!(parsed.name, "chrome.exe");
        assert_eq!(parsed.exe_path, None);
    }
}
