use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use arrayvec::ArrayString;
use serde::{Deserialize, Serialize};

use crate::config::RateUnit;

pub const RING_CAPACITY: usize = 3600;
pub const MAX_ADAPTERS: usize = 64;

/// Single 1 Hz telemetry sample stored inside the fixed-size ring buffer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TelemetrySample {
    pub timestamp_unix: u64,
    pub rx_bps: u64,
    pub tx_bps: u64,
    pub cpu_pct: f32,
    pub mem_pct: f32,
    #[serde(default)]
    pub gpu_pct: f32,
    pub mem_used_bytes: u64,
    pub mem_total_bytes: u64,
}

/// Summary statistics over the active ring buffer session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionStats {
    pub peak_rx_bps: u64,
    pub avg_rx_bps: u64,
    pub peak_tx_bps: u64,
    pub avg_tx_bps: u64,
    pub peak_cpu_pct: f32,
    pub peak_mem_pct: f32,
    #[serde(default)]
    pub peak_gpu_pct: f32,
}

/// Read-only snapshot of an individual network interface sent to the dashboard.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdapterSnapshot {
    pub name: String,
    pub description: String,
    pub is_physical: bool,
    pub is_up: bool,
    pub rx_bps: u64,
    pub tx_bps: u64,
    pub session_rx_bytes: u64,
    pub session_tx_bytes: u64,
}

/// Aggregated traffic bucket for Today (hourly) or 7/30-day charts.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryBucket {
    pub label: String,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub peak_rx_bps: u64,
    pub peak_tx_bps: u64,
}

/// Fixed-capacity circular buffer storing up to 1 hour (3600 samples) with zero runtime allocations.
pub struct SampleRingBuffer {
    samples: Box<[TelemetrySample; RING_CAPACITY]>,
    write_idx: usize,
    len: usize,
    last_sub_count: u16,
}

impl SampleRingBuffer {
    /// Allocates the fixed `[TelemetrySample; 3600]` backing array once at startup.
    pub fn new() -> Self {
        let mut backing = Vec::with_capacity(RING_CAPACITY);
        backing.resize(RING_CAPACITY, TelemetrySample::default());
        let samples: Box<[TelemetrySample; RING_CAPACITY]> = backing
            .into_boxed_slice()
            .try_into()
            .unwrap_or_else(|_| unreachable!("ring capacity mismatch"));
        Self {
            samples,
            write_idx: 0,
            len: 0,
            last_sub_count: 0,
        }
    }

    /// Pushes one sample into the circular buffer without allocating.
    pub fn push(&mut self, sample: TelemetrySample) {
        self.samples[self.write_idx] = sample;
        self.write_idx = (self.write_idx + 1) % RING_CAPACITY;
        if self.len < RING_CAPACITY {
            self.len += 1;
        }
        self.last_sub_count = 1;
    }

    /// Pushes a polled sample normalized to 1-second slots so 500/1000/2000 ms polling
    /// always represents a true 1-hour ring and sleep/delay gaps are recorded as zero-rate slots.
    pub fn push_normalized(&mut self, sample: TelemetrySample) {
        if self.len == 0 {
            self.push(sample);
            return;
        }
        let last_idx = if self.write_idx == 0 {
            RING_CAPACITY - 1
        } else {
            self.write_idx - 1
        };
        let last = self.samples[last_idx];

        if sample.timestamp_unix <= last.timestamp_unix {
            let n = (self.last_sub_count.max(1) as u64).saturating_add(1).min(16);
            let nf = n as f32;
            let prev_w = (n - 1) as f32;
            self.samples[last_idx] = TelemetrySample {
                timestamp_unix: last.timestamp_unix,
                rx_bps: (last.rx_bps * (n - 1) + sample.rx_bps) / n,
                tx_bps: (last.tx_bps * (n - 1) + sample.tx_bps) / n,
                cpu_pct: (last.cpu_pct * prev_w + sample.cpu_pct) / nf,
                mem_pct: (last.mem_pct * prev_w + sample.mem_pct) / nf,
                gpu_pct: (last.gpu_pct * prev_w + sample.gpu_pct) / nf,
                mem_used_bytes: sample.mem_used_bytes,
                mem_total_bytes: sample.mem_total_bytes,
            };
            self.last_sub_count = n as u16;
            return;
        }

        let dt = sample.timestamp_unix - last.timestamp_unix;
        if dt <= 4 {
            for offset in 1..dt {
                self.push(TelemetrySample {
                    timestamp_unix: last.timestamp_unix + offset,
                    ..sample
                });
            }
            self.push(sample);
        } else {
            let missing = dt - 1;
            let fill_count = missing.min((RING_CAPACITY - 1) as u64);
            let start_ts = sample.timestamp_unix - fill_count;
            for offset in 0..fill_count {
                self.push(TelemetrySample {
                    timestamp_unix: start_ts + offset,
                    rx_bps: 0,
                    tx_bps: 0,
                    cpu_pct: 0.0,
                    mem_pct: 0.0,
                    gpu_pct: 0.0,
                    mem_used_bytes: 0,
                    mem_total_bytes: sample.mem_total_bytes,
                });
            }
            self.push(sample);
        }
    }

    #[allow(dead_code)]
    pub fn len(&self) -> usize {
        self.len
    }

    #[allow(dead_code)]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[allow(dead_code)]
    pub fn latest(&self) -> Option<TelemetrySample> {
        if self.len == 0 {
            return None;
        }
        let idx = if self.write_idx == 0 {
            RING_CAPACITY - 1
        } else {
            self.write_idx - 1
        };
        Some(self.samples[idx])
    }

    /// Copies up to `max_count` most recent samples in chronological order.
    pub fn copy_recent(&self, max_count: usize) -> Vec<TelemetrySample> {
        let take_len = self.len.min(max_count);
        let mut out = Vec::with_capacity(take_len);
        if take_len == 0 {
            return out;
        }
        let start = if self.len < RING_CAPACITY {
            self.len - take_len
        } else {
            (self.write_idx + RING_CAPACITY - take_len) % RING_CAPACITY
        };
        for offset in 0..take_len {
            let idx = (start + offset) % RING_CAPACITY;
            out.push(self.samples[idx]);
        }
        out
    }

    /// Computes peak and average statistics across all buffered samples without allocating.
    pub fn session_stats(&self) -> SessionStats {
        if self.len == 0 {
            return SessionStats::default();
        }
        let mut sum_rx: u128 = 0;
        let mut sum_tx: u128 = 0;
        let mut peak_rx: u64 = 0;
        let mut peak_tx: u64 = 0;
        let mut peak_cpu: f32 = 0.0;
        let mut peak_mem: f32 = 0.0;
        let mut peak_gpu: f32 = 0.0;

        let start = if self.len < RING_CAPACITY {
            0
        } else {
            self.write_idx
        };
        for offset in 0..self.len {
            let sample = &self.samples[(start + offset) % RING_CAPACITY];
            sum_rx += sample.rx_bps as u128;
            sum_tx += sample.tx_bps as u128;
            peak_rx = peak_rx.max(sample.rx_bps);
            peak_tx = peak_tx.max(sample.tx_bps);
            peak_cpu = peak_cpu.max(sample.cpu_pct);
            peak_mem = peak_mem.max(sample.mem_pct);
            peak_gpu = peak_gpu.max(sample.gpu_pct);
        }

        let count = self.len as u128;
        SessionStats {
            peak_rx_bps: peak_rx,
            avg_rx_bps: (sum_rx / count) as u64,
            peak_tx_bps: peak_tx,
            avg_tx_bps: (sum_tx / count) as u64,
            peak_cpu_pct: peak_cpu,
            peak_mem_pct: peak_mem,
            peak_gpu_pct: peak_gpu,
        }
    }
}

impl Default for SampleRingBuffer {
    fn default() -> Self {
        Self::new()
    }
}

/// Pre-allocated fixed-size slot tracking a network interface across polling ticks.
#[derive(Clone, Copy)]
struct AdapterSlot {
    active: bool,
    seen_this_tick: bool,
    luid: u64,
    alias: ArrayString<64>,
    description: ArrayString<64>,
    is_physical: bool,
    is_up: bool,
    prev_in: u64,
    prev_out: u64,
    rx_bps: u64,
    tx_bps: u64,
    session_rx_bytes: u64,
    session_tx_bytes: u64,
}

impl Default for AdapterSlot {
    fn default() -> Self {
        Self {
            active: false,
            seen_this_tick: false,
            luid: 0,
            alias: ArrayString::new(),
            description: ArrayString::new(),
            is_physical: false,
            is_up: false,
            prev_in: 0,
            prev_out: 0,
            rx_bps: 0,
            tx_bps: 0,
            session_rx_bytes: 0,
            session_tx_bytes: 0,
        }
    }
}

/// Zero-allocation steady-state system & network telemetry collector.
pub struct TelemetryCollector {
    adapters: Box<[AdapterSlot; MAX_ADAPTERS]>,
    prev_cpu_times: Option<(u64, u64, u64)>,
    gpu_monitor: Option<GpuMonitor>,
    gpu_init_failed: bool,
    last_sample_instant: Option<Instant>,
    started_at: Instant,
    pub ring: SampleRingBuffer,
    pub last_rx_delta: u64,
    pub last_tx_delta: u64,
    pending_rx_bytes: u64,
    pending_tx_bytes: u64,
    pending_max_rx_bps: u64,
    pending_max_tx_bps: u64,
    last_history_flush: Instant,
}

impl TelemetryCollector {
    /// Initializes pre-allocated adapter slots and the 3600-sample ring buffer.
    pub fn new() -> Self {
        let mut slots = Vec::with_capacity(MAX_ADAPTERS);
        slots.resize(MAX_ADAPTERS, AdapterSlot::default());
        let adapters: Box<[AdapterSlot; MAX_ADAPTERS]> = slots
            .into_boxed_slice()
            .try_into()
            .unwrap_or_else(|_| unreachable!("adapter capacity mismatch"));
        let now = Instant::now();
        Self {
            adapters,
            prev_cpu_times: None,
            gpu_monitor: None,
            gpu_init_failed: false,
            last_sample_instant: None,
            started_at: now,
            ring: SampleRingBuffer::new(),
            last_rx_delta: 0,
            last_tx_delta: 0,
            pending_rx_bytes: 0,
            pending_tx_bytes: 0,
            pending_max_rx_bps: 0,
            pending_max_tx_bps: 0,
            last_history_flush: now,
        }
    }

    pub fn uptime_secs(&self) -> u64 {
        self.started_at.elapsed().as_secs()
    }

    /// Executes one polling tick with zero heap allocations in steady state.
    pub fn poll(&mut self, selected_adapter: Option<&str>, poll_gpu: bool) -> TelemetrySample {
        let now = Instant::now();
        let elapsed_secs = self
            .last_sample_instant
            .map(|prev| now.duration_since(prev).as_secs_f64())
            .unwrap_or(0.0);
        self.last_sample_instant = Some(now);

        let (rx_bps, tx_bps, rx_delta, tx_delta) =
            self.poll_network(elapsed_secs, selected_adapter);
        let cpu_pct = self.poll_cpu();
        let (mem_pct, mem_used_bytes, mem_total_bytes) = poll_memory();
        let gpu_pct = if poll_gpu {
            if self.gpu_monitor.is_none() && !self.gpu_init_failed {
                match GpuMonitor::new() {
                    Some(mon) => self.gpu_monitor = Some(mon),
                    None => self.gpu_init_failed = true,
                }
            }
            self.gpu_monitor.as_mut().map_or(0.0, GpuMonitor::poll)
        } else {
            self.gpu_monitor = None;
            self.gpu_init_failed = false;
            0.0
        };

        let sample = TelemetrySample {
            timestamp_unix: current_unix_secs(),
            rx_bps,
            tx_bps,
            cpu_pct,
            mem_pct,
            gpu_pct,
            mem_used_bytes,
            mem_total_bytes,
        };
        self.ring.push_normalized(sample);

        self.last_rx_delta = rx_delta;
        self.last_tx_delta = tx_delta;
        self.pending_rx_bytes = self.pending_rx_bytes.saturating_add(rx_delta);
        self.pending_tx_bytes = self.pending_tx_bytes.saturating_add(tx_delta);
        self.pending_max_rx_bps = self.pending_max_rx_bps.max(rx_bps);
        self.pending_max_tx_bps = self.pending_max_tx_bps.max(tx_bps);

        sample
    }

    pub fn unflushed_rx_bytes(&self) -> u64 {
        self.pending_rx_bytes
    }

    pub fn unflushed_tx_bytes(&self) -> u64 {
        self.pending_tx_bytes
    }

    /// Consumes accumulated deltas since the last persistent history flush.
    pub fn take_pending_history_delta(&mut self) -> (u64, u64, u64, u64) {
        let delta = (
            self.pending_rx_bytes,
            self.pending_tx_bytes,
            self.pending_max_rx_bps,
            self.pending_max_tx_bps,
        );
        self.pending_rx_bytes = 0;
        self.pending_tx_bytes = 0;
        self.pending_max_rx_bps = 0;
        self.pending_max_tx_bps = 0;
        self.last_history_flush = Instant::now();
        delta
    }

    pub fn should_flush_history(&self, interval_secs: u64) -> bool {
        self.last_history_flush.elapsed().as_secs() >= interval_secs
    }

    /// Exports active adapters for dashboard display (called only on IPC snapshot requests).
    pub fn adapter_snapshots(&self) -> Vec<AdapterSnapshot> {
        let mut list = Vec::new();
        for slot in self.adapters.iter() {
            if !slot.active {
                continue;
            }
            list.push(AdapterSnapshot {
                name: slot.alias.as_str().to_string(),
                description: slot.description.as_str().to_string(),
                is_physical: slot.is_physical,
                is_up: slot.is_up,
                rx_bps: slot.rx_bps,
                tx_bps: slot.tx_bps,
                session_rx_bytes: slot.session_rx_bytes,
                session_tx_bytes: slot.session_tx_bytes,
            });
        }
        list.sort_by(|a, b| {
            b.is_up
                .cmp(&a.is_up)
                .then(b.is_physical.cmp(&a.is_physical))
                .then((b.rx_bps + b.tx_bps).cmp(&(a.rx_bps + a.tx_bps)))
                .then(a.name.cmp(&b.name))
        });
        list
    }

    #[cfg(windows)]
    fn poll_network(
        &mut self,
        elapsed_secs: f64,
        selected_adapter: Option<&str>,
    ) -> (u64, u64, u64, u64) {
        use windows_sys::Win32::Foundation::NO_ERROR;
        use windows_sys::Win32::NetworkManagement::IpHelper::{
            FreeMibTable, GetIfTable2, IF_TYPE_SOFTWARE_LOOPBACK, IF_TYPE_TUNNEL, MIB_IF_ROW2,
            MIB_IF_TABLE2,
        };
        use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;

        for slot in self.adapters.iter_mut() {
            slot.seen_this_tick = false;
        }

        let mut table_ptr: *mut MIB_IF_TABLE2 = core::ptr::null_mut();
        let status = unsafe { GetIfTable2(&mut table_ptr) };
        if status != NO_ERROR || table_ptr.is_null() {
            return (0, 0, 0, 0);
        }

        let mut selected_rx_bps: u64 = 0;
        let mut selected_tx_bps: u64 = 0;
        let mut selected_rx_delta: u64 = 0;
        let mut selected_tx_delta: u64 = 0;

        let mut physical_rx_bps: u64 = 0;
        let mut physical_tx_bps: u64 = 0;
        let mut physical_rx_delta: u64 = 0;
        let mut physical_tx_delta: u64 = 0;
        let mut saw_up_physical = false;

        let mut fallback_rx_bps: u64 = 0;
        let mut fallback_tx_bps: u64 = 0;
        let mut fallback_rx_delta: u64 = 0;
        let mut fallback_tx_delta: u64 = 0;

        unsafe {
            let num_entries = (*table_ptr).NumEntries as usize;
            let rows_ptr: *const MIB_IF_ROW2 = (*table_ptr).Table.as_ptr();
            let rows = core::slice::from_raw_parts(rows_ptr, num_entries);

            for row in rows {
                if row.Type == IF_TYPE_SOFTWARE_LOOPBACK {
                    continue;
                }

                let luid =
                    core::ptr::read_unaligned(&row.InterfaceLuid as *const _ as *const u64);
                let flags: u8 = *(&row.InterfaceAndOperStatusFlags as *const _ as *const u8);
                let hardware_if = (flags & 0x01) != 0;
                let filter_if = (flags & 0x02) != 0;
                let is_tunnel = row.Type == IF_TYPE_TUNNEL;
                let is_up = row.OperStatus == IfOperStatusUp;

                let mut alias_buf = ArrayString::<64>::new();
                decode_utf16_into(&row.Alias, &mut alias_buf);
                let mut desc_buf = ArrayString::<64>::new();
                decode_utf16_into(&row.Description, &mut desc_buf);

                if alias_buf.is_empty() && desc_buf.is_empty() {
                    continue;
                }

                let is_physical = hardware_if
                    && !filter_if
                    && !is_tunnel
                    && !is_virtual_description(desc_buf.as_str())
                    && !is_virtual_description(alias_buf.as_str());

                let slot_idx = self.find_or_insert_slot(luid);
                let Some(idx) = slot_idx else {
                    continue;
                };
                let slot = &mut self.adapters[idx];
                let was_active = slot.active;
                slot.active = true;
                slot.seen_this_tick = true;
                slot.luid = luid;
                slot.alias = alias_buf;
                slot.description = desc_buf;
                slot.is_physical = is_physical;
                slot.is_up = is_up;

                let (rx_delta, tx_delta, rx_rate, tx_rate) = if was_active && elapsed_secs > 0.0 {
                    let rd = compute_counter_delta(slot.prev_in, row.InOctets);
                    let td = compute_counter_delta(slot.prev_out, row.OutOctets);
                    let rr = compute_rate_bps(rd, elapsed_secs);
                    let tr = compute_rate_bps(td, elapsed_secs);
                    (rd, td, rr, tr)
                } else {
                    (0, 0, 0, 0)
                };

                slot.prev_in = row.InOctets;
                slot.prev_out = row.OutOctets;
                slot.rx_bps = if is_up { rx_rate } else { 0 };
                slot.tx_bps = if is_up { tx_rate } else { 0 };
                if is_up {
                    slot.session_rx_bytes = slot.session_rx_bytes.saturating_add(rx_delta);
                    slot.session_tx_bytes = slot.session_tx_bytes.saturating_add(tx_delta);
                }

                if !is_up {
                    continue;
                }

                if let Some(target_name) = selected_adapter {
                    if slot.alias.as_str().eq_ignore_ascii_case(target_name)
                        || slot.description.as_str().eq_ignore_ascii_case(target_name)
                    {
                        selected_rx_bps = selected_rx_bps.saturating_add(rx_rate);
                        selected_tx_bps = selected_tx_bps.saturating_add(tx_rate);
                        selected_rx_delta = selected_rx_delta.saturating_add(rx_delta);
                        selected_tx_delta = selected_tx_delta.saturating_add(tx_delta);
                    }
                } else if is_physical {
                    saw_up_physical = true;
                    physical_rx_bps = physical_rx_bps.saturating_add(rx_rate);
                    physical_tx_bps = physical_tx_bps.saturating_add(tx_rate);
                    physical_rx_delta = physical_rx_delta.saturating_add(rx_delta);
                    physical_tx_delta = physical_tx_delta.saturating_add(tx_delta);
                } else if !is_tunnel && !filter_if {
                    fallback_rx_bps = fallback_rx_bps.saturating_add(rx_rate);
                    fallback_tx_bps = fallback_tx_bps.saturating_add(tx_rate);
                    fallback_rx_delta = fallback_rx_delta.saturating_add(rx_delta);
                    fallback_tx_delta = fallback_tx_delta.saturating_add(tx_delta);
                }
            }

            FreeMibTable(table_ptr.cast());
        }

        for slot in self.adapters.iter_mut() {
            if !slot.seen_this_tick {
                slot.active = false;
                slot.rx_bps = 0;
                slot.tx_bps = 0;
            }
        }

        if selected_adapter.is_some() {
            (
                selected_rx_bps,
                selected_tx_bps,
                selected_rx_delta,
                selected_tx_delta,
            )
        } else if saw_up_physical {
            (
                physical_rx_bps,
                physical_tx_bps,
                physical_rx_delta,
                physical_tx_delta,
            )
        } else {
            (
                fallback_rx_bps,
                fallback_tx_bps,
                fallback_rx_delta,
                fallback_tx_delta,
            )
        }
    }

    #[cfg(not(windows))]
    fn poll_network(
        &mut self,
        _elapsed_secs: f64,
        _selected_adapter: Option<&str>,
    ) -> (u64, u64, u64, u64) {
        (0, 0, 0, 0)
    }

    fn find_or_insert_slot(&mut self, luid: u64) -> Option<usize> {
        let mut free_idx = None;
        for (i, slot) in self.adapters.iter().enumerate() {
            if slot.active && slot.luid == luid {
                return Some(i);
            }
            if !slot.active && free_idx.is_none() {
                free_idx = Some(i);
            }
        }
        if let Some(idx) = free_idx {
            self.adapters[idx] = AdapterSlot::default();
            Some(idx)
        } else {
            None
        }
    }

    #[cfg(windows)]
    fn poll_cpu(&mut self) -> f32 {
        use windows_sys::Win32::Foundation::FILETIME;
        use windows_sys::Win32::System::Threading::GetSystemTimes;

        let mut idle: FILETIME = unsafe { core::mem::zeroed() };
        let mut kernel: FILETIME = unsafe { core::mem::zeroed() };
        let mut user: FILETIME = unsafe { core::mem::zeroed() };

        let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
        if ok == 0 {
            return 0.0;
        }

        let cur_idle = filetime_to_u64(idle);
        let cur_kernel = filetime_to_u64(kernel);
        let cur_user = filetime_to_u64(user);

        let pct = match self.prev_cpu_times {
            Some((prev_idle, prev_kernel, prev_user)) => compute_cpu_percent(
                prev_idle,
                prev_kernel,
                prev_user,
                cur_idle,
                cur_kernel,
                cur_user,
            ),
            None => 0.0,
        };
        self.prev_cpu_times = Some((cur_idle, cur_kernel, cur_user));
        pct
    }

    #[cfg(not(windows))]
    fn poll_cpu(&mut self) -> f32 {
        0.0
    }
}

impl Default for TelemetryCollector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(windows)]
fn poll_memory() -> (f32, u64, u64) {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut status: MEMORYSTATUSEX = unsafe { core::mem::zeroed() };
    status.dwLength = core::mem::size_of::<MEMORYSTATUSEX>() as u32;
    let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
    if ok == 0 || status.ullTotalPhys == 0 {
        return (0.0, 0, 0);
    }

    let total = status.ullTotalPhys;
    let used = total.saturating_sub(status.ullAvailPhys);
    let pct = ((used as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32;
    (pct, used, total)
}

#[cfg(not(windows))]
fn poll_memory() -> (f32, u64, u64) {
    (0.0, 0, 0)
}

const MAX_GPU_ENGINES: usize = 32;

#[cfg(windows)]
fn extract_gpu_engine_key_u16(name: &[u16]) -> &[u16] {
    if name.len() > 4
        && name[0] == b'p' as u16
        && name[1] == b'i' as u16
        && name[2] == b'd' as u16
        && name[3] == b'_' as u16
    {
        if let Some(rel) = name[4..].iter().position(|&ch| ch == b'_' as u16) {
            let start = 4 + rel + 1;
            if start < name.len() {
                return &name[start..];
            }
        }
    }
    name
}

fn extract_gpu_engine_key_str(name: &str) -> &str {
    if let Some(rest) = name.strip_prefix("pid_") {
        if let Some((_, suffix)) = rest.split_once('_') {
            if !suffix.is_empty() {
                return suffix;
            }
        }
    }
    name
}

/// Sums per-PID utilization across each GPU engine and returns the highest engine percentage,
/// matching Windows Task Manager GPU engine aggregation.
pub fn aggregate_gpu_engine_samples(samples: &[(&str, f64)]) -> f32 {
    let mut keys = [""; MAX_GPU_ENGINES];
    let mut totals = [0.0_f64; MAX_GPU_ENGINES];
    let mut count = 0_usize;

    for &(raw_name, val) in samples {
        if !val.is_finite() || val < 0.0 {
            continue;
        }
        let key = extract_gpu_engine_key_str(raw_name);
        if key.is_empty() {
            continue;
        }
        if let Some(idx) = keys[..count].iter().position(|&k| k == key) {
            totals[idx] += val;
        } else if count < MAX_GPU_ENGINES {
            keys[count] = key;
            totals[count] = val;
            count += 1;
        }
    }

    let mut max_pct = 0.0_f64;
    for &tot in &totals[..count] {
        max_pct = max_pct.max(tot.min(100.0));
    }
    max_pct.clamp(0.0, 100.0) as f32
}

#[cfg(windows)]
struct GpuMonitor {
    pdh_module: windows_sys::Win32::Foundation::HMODULE,
    query: *mut core::ffi::c_void,
    counter: *mut core::ffi::c_void,
    collect_query_data: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32,
    get_formatted_array: unsafe extern "system" fn(
        *mut core::ffi::c_void,
        u32,
        *mut u32,
        *mut u32,
        *mut core::ffi::c_void,
    ) -> u32,
    close_query: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32,
    buf: Vec<u64>,
}

#[cfg(windows)]
unsafe impl Send for GpuMonitor {}

#[cfg(windows)]
impl Drop for GpuMonitor {
    fn drop(&mut self) {
        unsafe {
            if !self.query.is_null() {
                (self.close_query)(self.query);
                self.query = core::ptr::null_mut();
            }
            if !self.pdh_module.is_null() {
                windows_sys::Win32::Foundation::FreeLibrary(self.pdh_module);
                self.pdh_module = core::ptr::null_mut();
            }
        }
    }
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
struct PdhFmtCounterValueDouble {
    c_status: u32,
    double_value: f64,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy)]
struct PdhFmtCounterValueItemW {
    sz_name: *const u16,
    fmt_value: PdhFmtCounterValueDouble,
}

#[cfg(windows)]
impl GpuMonitor {
    fn new() -> Option<Self> {
        use core::ffi::c_void;
        use windows_sys::Win32::Foundation::FreeLibrary;
        use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

        type PdhOpenQueryWFn = unsafe extern "system" fn(*const u16, usize, *mut *mut c_void) -> u32;
        type PdhAddEnglishCounterWFn =
            unsafe extern "system" fn(*mut c_void, *const u16, usize, *mut *mut c_void) -> u32;
        type PdhCollectQueryDataFn = unsafe extern "system" fn(*mut c_void) -> u32;
        type PdhGetFormattedCounterArrayWFn =
            unsafe extern "system" fn(*mut c_void, u32, *mut u32, *mut u32, *mut c_void) -> u32;
        type PdhCloseQueryFn = unsafe extern "system" fn(*mut c_void) -> u32;

        const PDH_DLL_W: [u16; 8] = [
            b'p' as u16, b'd' as u16, b'h' as u16, b'.' as u16, b'd' as u16, b'l' as u16,
            b'l' as u16, 0,
        ];
        let pdh_module = unsafe { LoadLibraryW(PDH_DLL_W.as_ptr()) };
        if pdh_module.is_null() {
            return None;
        }

        let open_fn = unsafe { GetProcAddress(pdh_module, c"PdhOpenQueryW".as_ptr().cast()) };
        let add_fn =
            unsafe { GetProcAddress(pdh_module, c"PdhAddEnglishCounterW".as_ptr().cast()) };
        let collect_fn =
            unsafe { GetProcAddress(pdh_module, c"PdhCollectQueryData".as_ptr().cast()) };
        let array_fn =
            unsafe { GetProcAddress(pdh_module, c"PdhGetFormattedCounterArrayW".as_ptr().cast()) };
        let close_fn = unsafe { GetProcAddress(pdh_module, c"PdhCloseQuery".as_ptr().cast()) };

        let (Some(open_fn), Some(add_fn), Some(collect_fn), Some(array_fn), Some(close_fn)) =
            (open_fn, add_fn, collect_fn, array_fn, close_fn)
        else {
            unsafe { FreeLibrary(pdh_module) };
            return None;
        };

        let open_query: PdhOpenQueryWFn = unsafe { core::mem::transmute(open_fn) };
        let add_counter: PdhAddEnglishCounterWFn = unsafe { core::mem::transmute(add_fn) };
        let collect_query_data: PdhCollectQueryDataFn = unsafe { core::mem::transmute(collect_fn) };
        let get_formatted_array: PdhGetFormattedCounterArrayWFn =
            unsafe { core::mem::transmute(array_fn) };
        let close_query: PdhCloseQueryFn = unsafe { core::mem::transmute(close_fn) };

        let mut query: *mut c_void = core::ptr::null_mut();
        if unsafe { open_query(core::ptr::null(), 0, &mut query) } != 0 || query.is_null() {
            unsafe { FreeLibrary(pdh_module) };
            return None;
        }

        let counter_path_w: Vec<u16> = "\\GPU Engine(*)\\Utilization Percentage\0"
            .encode_utf16()
            .collect();
        let mut counter: *mut c_void = core::ptr::null_mut();
        if unsafe { add_counter(query, counter_path_w.as_ptr(), 0, &mut counter) } != 0
            || counter.is_null()
        {
            unsafe {
                close_query(query);
                FreeLibrary(pdh_module);
            }
            return None;
        }

        // Prime first snapshot so the next tick computes valid rate utilization immediately.
        let _ = unsafe { collect_query_data(query) };

        Some(Self {
            pdh_module,
            query,
            counter,
            collect_query_data,
            get_formatted_array,
            close_query,
            buf: vec![0_u64; 1024],
        })
    }

    fn poll(&mut self) -> f32 {
        const PDH_FMT_DOUBLE: u32 = 0x0000_0200;
        const PDH_MORE_DATA: u32 = 0x8000_07D2;
        const PDH_CSTATUS_VALID_DATA: u32 = 0;
        const PDH_CSTATUS_NEW_DATA: u32 = 1;
        const MAX_U64_WORDS: usize = 65_536;

        if self.query.is_null() || self.counter.is_null() {
            return 0.0;
        }
        if unsafe { (self.collect_query_data)(self.query) } != 0 {
            return 0.0;
        }

        let mut item_count: u32 = 0;
        let mut byte_len = (self.buf.len() * core::mem::size_of::<u64>()) as u32;
        let mut status = unsafe {
            (self.get_formatted_array)(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut byte_len,
                &mut item_count,
                self.buf.as_mut_ptr().cast(),
            )
        };

        if status == PDH_MORE_DATA {
            let needed_words = (byte_len as usize).div_ceil(8).clamp(self.buf.len(), MAX_U64_WORDS);
            if needed_words > self.buf.len() {
                self.buf.resize(needed_words, 0);
            }
            byte_len = (self.buf.len() * core::mem::size_of::<u64>()) as u32;
            item_count = 0;
            status = unsafe {
                (self.get_formatted_array)(
                    self.counter,
                    PDH_FMT_DOUBLE,
                    &mut byte_len,
                    &mut item_count,
                    self.buf.as_mut_ptr().cast(),
                )
            };
        }

        if status != 0 || item_count == 0 {
            return 0.0;
        }

        let max_items_fit =
            (self.buf.len() * 8) / core::mem::size_of::<PdhFmtCounterValueItemW>();
        let valid_items = (item_count as usize).min(max_items_fit);
        let items = unsafe {
            core::slice::from_raw_parts(
                self.buf.as_ptr().cast::<PdhFmtCounterValueItemW>(),
                valid_items,
            )
        };

        let mut keys: [&[u16]; MAX_GPU_ENGINES] = [&[]; MAX_GPU_ENGINES];
        let mut totals = [0.0_f64; MAX_GPU_ENGINES];
        let mut engine_count = 0_usize;

        for item in items {
            if item.fmt_value.c_status != PDH_CSTATUS_VALID_DATA
                && item.fmt_value.c_status != PDH_CSTATUS_NEW_DATA
            {
                continue;
            }
            let val = item.fmt_value.double_value;
            if !val.is_finite() || val < 0.0 || item.sz_name.is_null() {
                continue;
            }

            let mut name_len = 0_usize;
            unsafe {
                while name_len < 260 && *item.sz_name.add(name_len) != 0 {
                    name_len += 1;
                }
            }
            if name_len == 0 {
                continue;
            }
            let raw_name = unsafe { core::slice::from_raw_parts(item.sz_name, name_len) };
            let key = extract_gpu_engine_key_u16(raw_name);
            if key.is_empty() {
                continue;
            }

            if let Some(idx) = keys[..engine_count].iter().position(|&k| k == key) {
                totals[idx] += val;
            } else if engine_count < MAX_GPU_ENGINES {
                keys[engine_count] = key;
                totals[engine_count] = val;
                engine_count += 1;
            }
        }

        let mut max_pct = 0.0_f64;
        for &tot in &totals[..engine_count] {
            max_pct = max_pct.max(tot.min(100.0));
        }
        max_pct.clamp(0.0, 100.0) as f32
    }
}

#[cfg(not(windows))]
struct GpuMonitor;

#[cfg(not(windows))]
impl GpuMonitor {
    fn new() -> Option<Self> {
        Some(Self)
    }

    fn poll(&mut self) -> f32 {
        0.0
    }
}

#[cfg(windows)]
#[inline]
fn filetime_to_u64(ft: windows_sys::Win32::Foundation::FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

/// Computes delta guarding cleanly against NIC reset, sleep, or 64-bit counter wrap.
#[inline]
pub fn compute_counter_delta(prev: u64, current: u64) -> u64 {
    current.saturating_sub(prev)
}

/// Converts byte delta and elapsed seconds into bytes/sec, rejecting sleep spikes (> 10s).
#[inline]
pub fn compute_rate_bps(delta_bytes: u64, elapsed_secs: f64) -> u64 {
    if !elapsed_secs.is_finite() || elapsed_secs <= 0.001 || elapsed_secs > 10.0 {
        return 0;
    }
    ((delta_bytes as f64) / elapsed_secs).round().max(0.0) as u64
}

/// Computes CPU utilization percentage from two `GetSystemTimes` snapshots.
#[inline]
pub fn compute_cpu_percent(
    prev_idle: u64,
    prev_kernel: u64,
    prev_user: u64,
    cur_idle: u64,
    cur_kernel: u64,
    cur_user: u64,
) -> f32 {
    if cur_idle < prev_idle || cur_kernel < prev_kernel || cur_user < prev_user {
        return 0.0;
    }
    let idle = cur_idle - prev_idle;
    let kernel = cur_kernel - prev_kernel;
    let user = cur_user - prev_user;
    let total = kernel.saturating_add(user);
    if total == 0 {
        return 0.0;
    }
    let busy = total.saturating_sub(idle);
    ((busy as f64 / total as f64) * 100.0).clamp(0.0, 100.0) as f32
}

/// Decodes null-terminated UTF-16 directly into a stack `ArrayString` with zero heap allocation.
fn decode_utf16_into<const N: usize>(wide: &[u16], out: &mut ArrayString<N>) {
    out.clear();
    let len = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
    for ch in char::decode_utf16(wide[..len].iter().copied()) {
        let ch = ch.unwrap_or(char::REPLACEMENT_CHARACTER);
        if out.try_push(ch).is_err() {
            break;
        }
    }
}

fn contains_ascii_ignore_case(haystack: &str, needle: &[u8]) -> bool {
    let hb = haystack.as_bytes();
    if needle.is_empty() || hb.len() < needle.len() {
        return false;
    }
    hb.windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

fn is_virtual_description(text: &str) -> bool {
    const PATTERNS: &[&[u8]] = &[
        b"loopback",
        b"teredo",
        b"isatap",
        b"pseudo",
        b"vethernet",
        b"vmware",
        b"virtualbox",
        b"hyper-v",
        b"wintun",
        b"tap-windows",
        b"wireguard",
        b"km-test",
        b"qos packet",
        b"lightweight filter",
        b"wan miniport",
        b"kernel debug",
    ];
    PATTERNS
        .iter()
        .any(|pattern| contains_ascii_ignore_case(text, pattern))
}

/// Formats throughput into a stack `ArrayString<32>` with zero heap allocation.
pub fn format_rate_stack(bytes_per_sec: u64, unit: RateUnit) -> ArrayString<32> {
    let mut out = ArrayString::new();
    match unit {
        RateUnit::BytesPerSec => {
            const KB: f64 = 1024.0;
            const MB: f64 = 1024.0 * 1024.0;
            const GB: f64 = 1024.0 * 1024.0 * 1024.0;
            let v = bytes_per_sec as f64;
            if bytes_per_sec < 1024 {
                let _ = write!(out, "{bytes_per_sec} B/s");
            } else if v < MB {
                let scaled = v / KB;
                if scaled >= 100.0 {
                    let _ = write!(out, "{scaled:.0} KB/s");
                } else {
                    let _ = write!(out, "{scaled:.1} KB/s");
                }
            } else if v < GB {
                let scaled = v / MB;
                if scaled >= 100.0 {
                    let _ = write!(out, "{scaled:.0} MB/s");
                } else {
                    let _ = write!(out, "{scaled:.1} MB/s");
                }
            } else {
                let scaled = v / GB;
                let _ = write!(out, "{scaled:.2} GB/s");
            }
        }
        RateUnit::BitsPerSec => {
            let bits = bytes_per_sec.saturating_mul(8);
            const K: f64 = 1_000.0;
            const M: f64 = 1_000_000.0;
            const G: f64 = 1_000_000_000.0;
            let v = bits as f64;
            if bits < 1_000 {
                let _ = write!(out, "{bits} bps");
            } else if v < M {
                let scaled = v / K;
                if scaled >= 100.0 {
                    let _ = write!(out, "{scaled:.0} Kbps");
                } else {
                    let _ = write!(out, "{scaled:.1} Kbps");
                }
            } else if v < G {
                let scaled = v / M;
                if scaled >= 100.0 {
                    let _ = write!(out, "{scaled:.0} Mbps");
                } else {
                    let _ = write!(out, "{scaled:.1} Mbps");
                }
            } else {
                let scaled = v / G;
                let _ = write!(out, "{scaled:.2} Gbps");
            }
        }
    }
    out
}

/// Formats cumulative byte counts into a stack `ArrayString<32>` with zero heap allocation.
pub fn format_bytes_stack(bytes: u64) -> ArrayString<32> {
    let mut out = ArrayString::new();
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const TB: f64 = 1024.0 * 1024.0 * 1024.0 * 1024.0;

    let v = bytes as f64;
    if bytes < 1024 {
        let _ = write!(out, "{bytes} B");
    } else if v < MB {
        let _ = write!(out, "{:.1} KB", v / KB);
    } else if v < GB {
        let _ = write!(out, "{:.1} MB", v / MB);
    } else if v < TB {
        let _ = write!(out, "{:.2} GB", v / GB);
    } else {
        let _ = write!(out, "{:.2} TB", v / TB);
    }
    out
}

pub fn format_rate(bytes_per_sec: u64, unit: RateUnit) -> String {
    format_rate_stack(bytes_per_sec, unit).as_str().to_string()
}

pub fn format_bytes(bytes: u64) -> String {
    format_bytes_stack(bytes).as_str().to_string()
}

pub fn format_uptime(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3600;
    let mins = (secs % 3600) / 60;
    let rem_secs = secs % 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else if mins > 0 {
        format!("{mins}m {rem_secs}s")
    } else {
        format!("{rem_secs}s")
    }
}

pub fn current_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryRecord {
    pub epoch_hour: u64,
    pub rx_bytes: u64,
    pub tx_bytes: u64,
    pub max_rx_bps: u64,
    pub max_tx_bps: u64,
}

/// Persistent hourly/daily traffic accumulator backed by compact JSONL (`history.jsonl`).
#[derive(Clone, Debug, Default)]
pub struct PersistentHistory {
    records: BTreeMap<u64, HistoryRecord>,
}

impl PersistentHistory {
    /// Loads existing JSONL delta records, rolls >48h hourly entries into daily totals,
    /// and prunes records older than 45 days.
    pub fn load_from_path(path: &Path) -> Self {
        Self::load_from_path_at(path, current_unix_secs(), local_utc_offset_secs())
    }

    fn load_from_path_at(path: &Path, now_unix: u64, offset_secs: i64) -> Self {
        let mut history = Self::default();
        let Ok(file) = File::open(path) else {
            return history;
        };
        let mut raw_lines = 0_usize;
        let reader = BufReader::new(file);
        for line in reader.lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(rec) = serde_json::from_str::<HistoryRecord>(trimmed) {
                raw_lines += 1;
                history.merge_record(rec);
            }
        }
        let rolled = history.rollup_and_prune_with_offset(now_unix, offset_secs);
        if rolled || raw_lines > history.records.len() {
            let _ = history.rewrite_compacted(path);
        }
        history
    }

    fn merge_record(&mut self, rec: HistoryRecord) {
        let entry = self.records.entry(rec.epoch_hour).or_insert(HistoryRecord {
            epoch_hour: rec.epoch_hour,
            rx_bytes: 0,
            tx_bytes: 0,
            max_rx_bps: 0,
            max_tx_bps: 0,
        });
        entry.rx_bytes = entry.rx_bytes.saturating_add(rec.rx_bytes);
        entry.tx_bytes = entry.tx_bytes.saturating_add(rec.tx_bytes);
        entry.max_rx_bps = entry.max_rx_bps.max(rec.max_rx_bps);
        entry.max_tx_bps = entry.max_tx_bps.max(rec.max_tx_bps);
    }

    /// Merges a delta chunk in memory, appends to disk, and rolls/prunes on maintenance cadence.
    pub fn record_and_append(
        &mut self,
        path: &Path,
        unix_secs: u64,
        rx_bytes: u64,
        tx_bytes: u64,
        max_rx_bps: u64,
        max_tx_bps: u64,
    ) {
        if rx_bytes == 0 && tx_bytes == 0 && max_rx_bps == 0 && max_tx_bps == 0 {
            return;
        }
        let delta = HistoryRecord {
            epoch_hour: unix_secs / 3600,
            rx_bytes,
            tx_bytes,
            max_rx_bps,
            max_tx_bps,
        };
        self.merge_record(delta);
        let rolled = self.rollup_and_prune_with_offset(unix_secs, local_utc_offset_secs());

        if rolled {
            let _ = self.rewrite_compacted(path);
            return;
        }

        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            if let Ok(line) = serde_json::to_string(&delta) {
                let _ = writeln!(file, "{line}");
            }
        }
    }

    /// Merges hourly records older than 48h into one daily record and prunes > 45 days.
    /// Returns `true` if any record was merged or pruned.
    pub fn rollup_and_prune_with_offset(&mut self, now_unix: u64, offset_secs: i64) -> bool {
        let prune_cutoff_hour = now_unix.saturating_sub(45 * 86_400) / 3600;
        let rollup_cutoff_hour = now_unix.saturating_sub(48 * 3600) / 3600;

        let mut merged: BTreeMap<u64, HistoryRecord> = BTreeMap::new();
        let mut changed = false;

        for (&epoch_hour, &rec) in &self.records {
            if epoch_hour < prune_cutoff_hour {
                changed = true;
                continue;
            }
            let target_hour = if epoch_hour < rollup_cutoff_hour {
                let canonical = canonical_day_epoch_hour(epoch_hour, offset_secs);
                if canonical != epoch_hour || merged.contains_key(&canonical) {
                    changed = true;
                }
                canonical
            } else {
                epoch_hour
            };

            let entry = merged.entry(target_hour).or_insert(HistoryRecord {
                epoch_hour: target_hour,
                rx_bytes: 0,
                tx_bytes: 0,
                max_rx_bps: 0,
                max_tx_bps: 0,
            });
            entry.rx_bytes = entry.rx_bytes.saturating_add(rec.rx_bytes);
            entry.tx_bytes = entry.tx_bytes.saturating_add(rec.tx_bytes);
            entry.max_rx_bps = entry.max_rx_bps.max(rec.max_rx_bps);
            entry.max_tx_bps = entry.max_tx_bps.max(rec.max_tx_bps);
        }

        if changed {
            self.records = merged;
        }
        changed
    }

    /// Compacts merged records into a clean single-record-per-key file.
    pub fn rewrite_compacted(&mut self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp_path = path.with_extension("jsonl.tmp");
        {
            let file = File::create(&tmp_path)?;
            let mut writer = BufWriter::new(file);
            for rec in self.records.values() {
                let line = serde_json::to_string(rec)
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
        self.records.retain(|&hour, _| hour >= cutoff_hour);
    }

    /// Aggregates 24 hourly buckets for the current local day.
    pub fn aggregate_today_hourly(&self, now_unix: u64) -> Vec<HistoryBucket> {
        aggregate_today_hourly_with_offset(&self.records, now_unix, local_utc_offset_secs())
    }

    /// Aggregates `days` daily buckets ending on today's local date.
    pub fn aggregate_last_n_days(&self, now_unix: u64, days: usize) -> Vec<HistoryBucket> {
        aggregate_last_n_days_with_offset(&self.records, now_unix, days, local_utc_offset_secs())
    }

    /// Returns cumulative `(rx_bytes, tx_bytes)` transferred during the current local calendar day.
    pub fn today_totals(&self, now_unix: u64) -> (u64, u64) {
        let buckets = self.aggregate_today_hourly(now_unix);
        let mut rx = 0_u64;
        let mut tx = 0_u64;
        for b in buckets {
            rx = rx.saturating_add(b.rx_bytes);
            tx = tx.saturating_add(b.tx_bytes);
        }
        (rx, tx)
    }
}

/// Returns the canonical `epoch_hour` (`~01:00 AM` local) representing an `epoch_hour`'s local day.
pub fn canonical_day_epoch_hour(epoch_hour: u64, offset_secs: i64) -> u64 {
    let rec_mid_utc = (epoch_hour as i64) * 3600 + 1800;
    let rec_day = (rec_mid_utc + offset_secs).div_euclid(86_400);
    ((rec_day * 86_400 + 7200 - offset_secs).div_euclid(3600)).max(0) as u64
}

/// Deterministic hourly aggregation for Today (`00`..`23` in local time).
pub fn aggregate_today_hourly_with_offset(
    records: &BTreeMap<u64, HistoryRecord>,
    now_unix: u64,
    offset_secs: i64,
) -> Vec<HistoryBucket> {
    let local_now = (now_unix as i64) + offset_secs;
    let today_day = local_now.div_euclid(86_400);

    let mut buckets: Vec<HistoryBucket> = (0..24)
        .map(|hour| HistoryBucket {
            label: format!("{hour:02}"),
            ..HistoryBucket::default()
        })
        .collect();

    for rec in records.values() {
        let rec_mid_utc = (rec.epoch_hour as i64) * 3600 + 1800;
        let rec_local = rec_mid_utc + offset_secs;
        let rec_day = rec_local.div_euclid(86_400);
        if rec_day == today_day {
            let hour = rec_local.rem_euclid(86_400) / 3600;
            if let Some(bucket) = buckets.get_mut(hour as usize) {
                bucket.rx_bytes = bucket.rx_bytes.saturating_add(rec.rx_bytes);
                bucket.tx_bytes = bucket.tx_bytes.saturating_add(rec.tx_bytes);
                bucket.peak_rx_bps = bucket.peak_rx_bps.max(rec.max_rx_bps);
                bucket.peak_tx_bps = bucket.peak_tx_bps.max(rec.max_tx_bps);
            }
        }
    }
    buckets
}

/// Deterministic daily aggregation over the trailing `days` calendar days.
pub fn aggregate_last_n_days_with_offset(
    records: &BTreeMap<u64, HistoryRecord>,
    now_unix: u64,
    days: usize,
    offset_secs: i64,
) -> Vec<HistoryBucket> {
    let count = days.max(1);
    let local_now = (now_unix as i64) + offset_secs;
    let today_day = local_now.div_euclid(86_400);
    let first_day = today_day - (count as i64 - 1);

    let mut buckets: Vec<HistoryBucket> = (0..count)
        .map(|i| {
            let day = first_day + i as i64;
            let (_, month, dom) = civil_from_days(day);
            HistoryBucket {
                label: format!("{month:02}/{dom:02}"),
                ..HistoryBucket::default()
            }
        })
        .collect();

    for rec in records.values() {
        let rec_mid_utc = (rec.epoch_hour as i64) * 3600 + 1800;
        let rec_local = rec_mid_utc + offset_secs;
        let rec_day = rec_local.div_euclid(86_400);
        if rec_day >= first_day && rec_day <= today_day {
            let idx = (rec_day - first_day) as usize;
            if let Some(bucket) = buckets.get_mut(idx) {
                bucket.rx_bytes = bucket.rx_bytes.saturating_add(rec.rx_bytes);
                bucket.tx_bytes = bucket.tx_bytes.saturating_add(rec.tx_bytes);
                bucket.peak_rx_bps = bucket.peak_rx_bps.max(rec.max_rx_bps);
                bucket.peak_tx_bps = bucket.peak_tx_bps.max(rec.max_tx_bps);
            }
        }
    }
    buckets
}

/// Aggregates in-memory 1 Hz samples into compact 5-minute buckets for the Last Hour bar chart.
pub fn aggregate_last_hour_buckets(samples: &[TelemetrySample]) -> Vec<HistoryBucket> {
    if samples.is_empty() {
        return Vec::new();
    }
    let chunk_size = (samples.len() / 12).max(1);
    let mut buckets = Vec::new();
    let offset = local_utc_offset_secs();

    for chunk in samples.chunks(chunk_size) {
        let last_ts = chunk.last().map(|s| s.timestamp_unix).unwrap_or(0);
        let local_secs = (last_ts as i64) + offset;
        let sec_of_day = local_secs.rem_euclid(86_400);
        let hh = sec_of_day / 3600;
        let mm = (sec_of_day % 3600) / 60;

        let mut rx_bytes: u64 = 0;
        let mut tx_bytes: u64 = 0;
        let mut peak_rx: u64 = 0;
        let mut peak_tx: u64 = 0;
        for s in chunk {
            rx_bytes = rx_bytes.saturating_add(s.rx_bps);
            tx_bytes = tx_bytes.saturating_add(s.tx_bps);
            peak_rx = peak_rx.max(s.rx_bps);
            peak_tx = peak_tx.max(s.tx_bps);
        }
        buckets.push(HistoryBucket {
            label: format!("{hh:02}:{mm:02}"),
            rx_bytes,
            tx_bytes,
            peak_rx_bps: peak_rx,
            peak_tx_bps: peak_tx,
        });
    }
    buckets
}

#[cfg(windows)]
pub fn local_utc_offset_secs() -> i64 {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetSystemTime};

    let mut local: SYSTEMTIME = unsafe { core::mem::zeroed() };
    let mut utc: SYSTEMTIME = unsafe { core::mem::zeroed() };
    unsafe {
        GetLocalTime(&mut local);
        GetSystemTime(&mut utc);
    }

    let local_secs = days_from_civil(local.wYear as i64, local.wMonth as u32, local.wDay as u32)
        * 86_400
        + (local.wHour as i64) * 3600
        + (local.wMinute as i64) * 60
        + (local.wSecond as i64);
    let utc_secs = days_from_civil(utc.wYear as i64, utc.wMonth as u32, utc.wDay as u32)
        * 86_400
        + (utc.wHour as i64) * 3600
        + (utc.wMinute as i64) * 60
        + (utc.wSecond as i64);
    local_secs - utc_secs
}

#[cfg(not(windows))]
pub fn local_utc_offset_secs() -> i64 {
    0
}

/// Converts proleptic Gregorian `(year, month, day)` to days since `1970-01-01`.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m_i = m as i64;
    let doy = (153 * (m_i + if m_i > 2 { -3 } else { 9 }) + 2) / 5 + (d as i64) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Converts days since `1970-01-01` back to proleptic Gregorian `(year, month, day)`.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_byte_and_bit_rates_accurately() {
        assert_eq!(format_rate(0, RateUnit::BytesPerSec), "0 B/s");
        assert_eq!(format_rate(512, RateUnit::BytesPerSec), "512 B/s");
        assert_eq!(
            format_rate(620 * 1024, RateUnit::BytesPerSec),
            "620 KB/s"
        );
        assert_eq!(
            format_rate(5_033_164, RateUnit::BytesPerSec),
            "4.8 MB/s"
        );
        assert_eq!(
            format_rate(2 * 1024 * 1024 * 1024, RateUnit::BytesPerSec),
            "2.00 GB/s"
        );

        assert_eq!(format_rate(0, RateUnit::BitsPerSec), "0 bps");
        assert_eq!(format_rate(125_000, RateUnit::BitsPerSec), "1.0 Mbps");
        assert_eq!(format_rate(12_500_000, RateUnit::BitsPerSec), "100 Mbps");
        assert_eq!(format_rate(150_000_000, RateUnit::BitsPerSec), "1.20 Gbps");
    }

    #[test]
    fn counter_delta_and_rate_protect_against_wraps_and_sleep_spikes() {
        assert_eq!(compute_counter_delta(5_000, 3_000), 0);
        assert_eq!(compute_counter_delta(1_000, 2_500), 1_500);
        assert_eq!(compute_rate_bps(1_000_000, 0.0), 0);
        assert_eq!(compute_rate_bps(1_000_000, 30.0), 0);
        assert_eq!(compute_rate_bps(500_000, 0.5), 1_000_000);
    }

    #[test]
    fn cpu_percent_math_handles_edge_cases() {
        assert!((compute_cpu_percent(100, 200, 100, 100, 200, 100) - 0.0).abs() < 0.01);
        assert!((compute_cpu_percent(100, 200, 100, 50, 200, 100) - 0.0).abs() < 0.01);
        let pct = compute_cpu_percent(0, 0, 0, 75, 50, 50);
        assert!((pct - 25.0).abs() < 0.1);
    }

    #[test]
    fn ring_buffer_rollover_preserves_latest_3600_samples() {
        let mut ring = SampleRingBuffer::new();
        for i in 1..=4000_u64 {
            ring.push(TelemetrySample {
                timestamp_unix: i,
                rx_bps: i * 10,
                tx_bps: i * 5,
                cpu_pct: 25.0,
                mem_pct: 50.0,
                gpu_pct: 0.0,
                mem_used_bytes: 1024,
                mem_total_bytes: 2048,
            });
        }
        assert_eq!(ring.len(), RING_CAPACITY);
        assert_eq!(ring.latest().unwrap().timestamp_unix, 4000);

        let all = ring.copy_recent(RING_CAPACITY);
        assert_eq!(all.len(), RING_CAPACITY);
        assert_eq!(all.first().unwrap().timestamp_unix, 401);
        assert_eq!(all.last().unwrap().timestamp_unix, 4000);

        let stats = ring.session_stats();
        assert_eq!(stats.peak_rx_bps, 40_000);
        assert_eq!(stats.peak_tx_bps, 20_000);
    }

    #[test]
    fn persistent_history_saves_reloads_and_aggregates_days_and_hours() {
        let dir = std::env::temp_dir().join(format!("netflash_hist_test_{}", std::process::id()));
        let path = dir.join("history.jsonl");
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(civil_from_days(days_from_civil(2026, 6, 15)), (2026, 6, 15));

        let today_days = (current_unix_secs() / 86_400) as i64;
        let base_unix = (today_days as u64) * 86_400 + 12 * 3600 + 1800;
        let (_, m_two_ago, d_two_ago) = civil_from_days(today_days - 2);
        let (_, m_today, d_today) = civil_from_days(today_days);

        let mut hist = PersistentHistory::default();
        hist.record_and_append(&path, base_unix, 1000, 500, 200, 100);
        hist.record_and_append(&path, base_unix + 10, 2000, 500, 350, 150);
        hist.record_and_append(&path, base_unix - 2 * 86_400, 4000, 1000, 500, 200);

        let reloaded = PersistentHistory::load_from_path(&path);
        let hourly = aggregate_today_hourly_with_offset(&reloaded.records, base_unix, 0);
        assert_eq!(hourly.len(), 24);
        assert_eq!(hourly[12].rx_bytes, 3000);
        assert_eq!(hourly[12].tx_bytes, 1000);
        assert_eq!(hourly[12].peak_rx_bps, 350);

        let seven = aggregate_last_n_days_with_offset(&reloaded.records, base_unix, 7, 0);
        assert_eq!(seven.len(), 7);
        assert_eq!(seven[4].label, format!("{m_two_ago:02}/{d_two_ago:02}"));
        assert_eq!(seven[4].rx_bytes, 4000);
        assert_eq!(seven[6].label, format!("{m_today:02}/{d_today:02}"));
        assert_eq!(seven[6].rx_bytes, 3000);

        let thirty = aggregate_last_n_days_with_offset(&reloaded.records, base_unix, 30, 0);
        assert_eq!(thirty.len(), 30);
        assert_eq!(thirty[29].rx_bytes, 3000);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn ring_buffer_normalized_handles_500ms_2000ms_and_sleep_gaps() {
        // 500ms polling (2 polls per second) stays 1 slot per second.
        let mut ring_500 = SampleRingBuffer::new();
        for i in 0..10_u64 {
            let ts = 1000 + (i / 2);
            ring_500.push_normalized(TelemetrySample {
                timestamp_unix: ts,
                rx_bps: if i % 2 == 0 { 100 } else { 200 },
                tx_bps: 50,
                cpu_pct: 20.0,
                mem_pct: 40.0,
                gpu_pct: 0.0,
                mem_used_bytes: 100,
                mem_total_bytes: 200,
            });
        }
        assert_eq!(ring_500.len(), 5);
        assert_eq!(ring_500.latest().unwrap().rx_bps, 150);

        // 2000ms polling spans intermediate seconds so 3600 slots = true 1 hour.
        let mut ring_2000 = SampleRingBuffer::new();
        ring_2000.push_normalized(TelemetrySample {
            timestamp_unix: 100,
            rx_bps: 1000,
            ..TelemetrySample::default()
        });
        ring_2000.push_normalized(TelemetrySample {
            timestamp_unix: 102,
            rx_bps: 2000,
            ..TelemetrySample::default()
        });
        assert_eq!(ring_2000.len(), 3);
        let recent = ring_2000.copy_recent(3);
        assert_eq!(recent[1].timestamp_unix, 101);
        assert_eq!(recent[1].rx_bps, 2000);

        // Sleep/delay gap (>4s) records zero-rate gap slots instead of stretching values.
        ring_2000.push_normalized(TelemetrySample {
            timestamp_unix: 120,
            rx_bps: 0,
            cpu_pct: 15.0,
            ..TelemetrySample::default()
        });
        let after_sleep = ring_2000.copy_recent(30);
        assert_eq!(after_sleep.len(), 21);
        assert_eq!(after_sleep[10].rx_bps, 0);
        assert_eq!(after_sleep[10].cpu_pct, 0.0);
        assert_eq!(after_sleep.last().unwrap().timestamp_unix, 120);
    }

    #[test]
    fn persistent_history_rolls_48h_to_daily_and_prunes_45_days() {
        let dir = std::env::temp_dir().join(format!("netflash_rollup_test_{}", std::process::id()));
        let path = dir.join("history.jsonl");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");

        let now_unix = 2_000_000_000_u64;
        let recent_h = now_unix / 3600 - 5;
        let old_day_base_h = now_unix / 3600 - 72; // 3 days ago
        let old_h1 = old_day_base_h;
        let old_h2 = old_day_base_h + 1;
        let expired_h = now_unix / 3600 - (46 * 24); // 46 days ago

        // Write an old-format JSONL file with multiple hourly records across days.
        let legacy_jsonl = format!(
            "{{\"epoch_hour\":{recent_h},\"rx_bytes\":100,\"tx_bytes\":10,\"max_rx_bps\":20,\"max_tx_bps\":5}}\n\
             {{\"epoch_hour\":{old_h1},\"rx_bytes\":500,\"tx_bytes\":50,\"max_rx_bps\":80,\"max_tx_bps\":9}}\n\
             {{\"epoch_hour\":{old_h2},\"rx_bytes\":700,\"tx_bytes\":30,\"max_rx_bps\":40,\"max_tx_bps\":12}}\n\
             {{\"epoch_hour\":{expired_h},\"rx_bytes\":9999,\"tx_bytes\":999,\"max_rx_bps\":999,\"max_tx_bps\":99}}\n"
        );
        fs::write(&path, legacy_jsonl).expect("write legacy jsonl");

        let loaded = PersistentHistory::load_from_path_at(&path, now_unix, 0);
        // Should contain 1 recent hourly record + 1 rolled-up daily record (expired pruned).
        assert_eq!(loaded.records.len(), 2);
        assert_eq!(loaded.records.get(&recent_h).unwrap().rx_bytes, 100);
        let rolled_key = canonical_day_epoch_hour(old_h1, 0);
        let rolled_rec = loaded.records.get(&rolled_key).unwrap();
        assert_eq!(rolled_rec.rx_bytes, 1200);
        assert_eq!(rolled_rec.tx_bytes, 80);
        assert_eq!(rolled_rec.max_rx_bps, 80);
        assert_eq!(rolled_rec.max_tx_bps, 12);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn gpu_engine_aggregation_sums_pids_per_engine_and_takes_max() {
        let samples = [
            (
                "pid_100_luid_0x00000000_0x0001_phys_0_eng_0_engtype_3D",
                22.5,
            ),
            (
                "pid_200_luid_0x00000000_0x0001_phys_0_eng_0_engtype_3D",
                17.5,
            ),
            (
                "pid_100_luid_0x00000000_0x0001_phys_0_eng_2_engtype_VideoDecode",
                14.0,
            ),
            (
                "pid_300_luid_0x00000000_0x0001_phys_0_eng_1_engtype_Copy",
                -5.0,
            ),
        ];
        // Engine 3D = 22.5 + 17.5 = 40.0; VideoDecode = 14.0; max = 40.0
        let total = aggregate_gpu_engine_samples(&samples);
        assert!((total - 40.0).abs() < 0.01);

        // Engine totals above 100% clamp to 100.0
        let clamped = aggregate_gpu_engine_samples(&[
            ("pid_1_luid_a_eng_0_engtype_3D", 70.0),
            ("pid_2_luid_a_eng_0_engtype_3D", 55.0),
        ]);
        assert!((clamped - 100.0).abs() < 0.01);
    }
}
