use crate::history::{Process, Sample};
use ntapi::ntexapi::{
    NtQuerySystemInformation, SYSTEM_PROCESS_INFORMATION, SystemProcessInformation,
};
use std::{
    collections::HashMap,
    mem::{size_of, zeroed},
    ptr::null,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::Sender,
    },
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::FILETIME,
    System::{Performance::*, SystemInformation::*, Threading::GetSystemTimes},
};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

struct Counters {
    query: isize,
    disk: isize,
    gpu: isize,
}
impl Drop for Counters {
    fn drop(&mut self) {
        unsafe {
            if self.query != 0 {
                PdhCloseQuery(self.query);
            }
        }
    }
}
impl Counters {
    fn new() -> Self {
        let mut c = Self {
            query: 0,
            disk: 0,
            gpu: 0,
        };
        unsafe {
            if PdhOpenQueryW(null(), 0, &mut c.query) == 0 {
                PdhAddEnglishCounterW(
                    c.query,
                    wide(r"\PhysicalDisk(*)\% Idle Time").as_ptr(),
                    0,
                    &mut c.disk,
                );
                PdhAddEnglishCounterW(
                    c.query,
                    wide(r"\GPU Engine(*)\Utilization Percentage").as_ptr(),
                    0,
                    &mut c.gpu,
                );
                PdhCollectQueryData(c.query);
            }
        }
        c
    }
    fn values(handle: isize) -> Vec<(String, f64)> {
        let mut out = vec![];
        if handle == 0 {
            return out;
        }
        let (mut bytes, mut count) = (0, 0);
        // PDH stores the item array and pointed-to UTF-16 names in the same buffer.
        unsafe {
            if PdhGetFormattedCounterArrayW(
                handle,
                PDH_FMT_DOUBLE,
                &mut bytes,
                &mut count,
                std::ptr::null_mut(),
            ) != PDH_MORE_DATA
                || bytes > 32 * 1024 * 1024
            {
                return out;
            }
            let mut storage = vec![0u64; (bytes as usize).div_ceil(8)];
            let ptr = storage.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(handle, PDH_FMT_DOUBLE, &mut bytes, &mut count, ptr)
                != 0
            {
                return out;
            }
            for item in std::slice::from_raw_parts(ptr, count as usize) {
                if item.FmtValue.CStatus > 1 || item.szName.is_null() {
                    continue;
                }
                let mut len = 0;
                while *item.szName.add(len) != 0 {
                    len += 1
                }
                let name = String::from_utf16_lossy(std::slice::from_raw_parts(item.szName, len));
                let v = item.FmtValue.Anonymous.doubleValue;
                if v.is_finite() {
                    out.push((name, v.clamp(0., 100.)))
                }
            }
        }
        out
    }
    fn read(&self, s: &mut Sample) {
        if self.query == 0 || unsafe { PdhCollectQueryData(self.query) } != 0 {
            return;
        }
        s.disk = Self::values(self.disk)
            .into_iter()
            .filter(|(k, _)| !k.starts_with('_'))
            .map(|(_, v)| 100. - v)
            .reduce(f64::max);
        let mut engines = HashMap::<String, f64>::new();
        let mut pids = HashMap::<u32, f64>::new();
        for (name, v) in Self::values(self.gpu) {
            if let Some((pid, key)) = name
                .strip_prefix("pid_")
                .and_then(|n| n.split_once("_luid_"))
                && let Ok(pid) = pid.parse::<u32>()
            {
                *engines.entry(key.to_owned()).or_default() += v;
                let x = pids.entry(pid).or_default();
                *x = x.max(v);
            }
        }
        s.gpu = engines.into_values().reduce(f64::max).map(|v| v.min(100.));
        for p in &mut s.processes {
            p.gpu = pids.get(&p.pid).copied();
        }
    }
}

fn totals() -> Option<(u64, u64)> {
    fn ticks(t: FILETIME) -> u64 {
        (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
    }
    unsafe {
        let (mut i, mut k, mut u) = (zeroed(), zeroed(), zeroed());
        (GetSystemTimes(&mut i, &mut k, &mut u) != 0).then(|| (ticks(k) + ticks(u), ticks(i)))
    }
}

#[derive(Default)]
struct Processes {
    buf: Vec<u64>,
    prev: HashMap<(u32, i64), (u64, u64)>,
}
impl Processes {
    fn read(&mut self, capacity: u64, seconds: f64) -> Vec<Process> {
        let mut result = vec![];
        let mut next = HashMap::new();
        self.buf.resize(self.buf.len().max(65536), 0);
        // Take one snapshot instead of opening a handle to every process.
        unsafe {
            let mut used = 0;
            loop {
                let status = NtQuerySystemInformation(
                    SystemProcessInformation,
                    self.buf.as_mut_ptr().cast(),
                    (self.buf.len() * 8) as u32,
                    &mut used,
                );
                if status >= 0 {
                    break;
                }
                if status as u32 != 0xc0000004
                    || used > 64 * 1024 * 1024
                    || used as usize <= self.buf.len() * 8
                {
                    self.prev.clear();
                    return result;
                }
                self.buf.resize(used as usize / 8 + 8192, 0);
            }
            let mut offset = 0;
            while offset + size_of::<SYSTEM_PROCESS_INFORMATION>() <= used as usize {
                // Some implementations pack consecutive entries on narrower boundaries.
                let p = self
                    .buf
                    .as_ptr()
                    .byte_add(offset)
                    .cast::<SYSTEM_PROCESS_INFORMATION>()
                    .read_unaligned();
                let pid = p.UniqueProcessId as u32;
                if pid != 0 && !p.ImageName.Buffer.is_null() {
                    let name = String::from_utf16_lossy(std::slice::from_raw_parts(
                        p.ImageName.Buffer,
                        p.ImageName.Length as usize / 2,
                    ));
                    let cpu = (*p.KernelTime.QuadPart() + *p.UserTime.QuadPart()) as u64;
                    let io =
                        (*p.ReadTransferCount.QuadPart() + *p.WriteTransferCount.QuadPart()) as u64;
                    let key = (pid, *p.CreateTime.QuadPart());
                    let (pc, pi) = self.prev.get(&key).copied().unwrap_or((cpu, io));
                    next.insert(key, (cpu, io));
                    result.push(Process {
                        name,
                        pid,
                        cpu: (100. * cpu.saturating_sub(pc) as f64 / capacity.max(1) as f64)
                            .min(100.),
                        io_mib_s: io.saturating_sub(pi) as f64 / 1048576. / seconds,
                        ram_mib: p.WorkingSetSize as u64 / 1048576,
                        gpu: None,
                    });
                }
                if p.NextEntryOffset == 0 || p.NextEntryOffset % 2 != 0 {
                    break;
                }
                offset += p.NextEntryOffset as usize;
            }
        }
        self.prev = next;
        result
    }
}

pub fn start(tx: Sender<Sample>) {
    let lag = Arc::new(AtomicU64::new(0));
    let clock = lag.clone();
    thread::spawn(move || {
        loop {
            let t = Instant::now();
            thread::sleep(Duration::from_millis(100));
            let delay = (t.elapsed().as_millis() as u64).saturating_sub(100);
            if delay < 10000 {
                clock.fetch_max(delay, Ordering::Relaxed);
            }
        }
    });
    thread::spawn(move || {
        let counters = Counters::new();
        let mut procs = Processes::default();
        procs.read(1, 1.);
        let mut prev = totals();
        let mut last = Instant::now();
        loop {
            thread::sleep(Duration::from_secs(1).saturating_sub(last.elapsed()));
            let seconds = last.elapsed().as_secs_f64();
            last = Instant::now();
            let Some((total, idle)) = totals() else {
                continue;
            };
            let Some((old, old_idle)) = prev.replace((total, idle)) else {
                continue;
            };
            let capacity = total.saturating_sub(old);
            if capacity == 0 {
                continue;
            }
            let (mut mem, mut time) = unsafe { (zeroed::<MEMORYSTATUSEX>(), zeroed()) };
            mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            unsafe {
                GlobalMemoryStatusEx(&mut mem);
                GetLocalTime(&mut time);
            }
            let mut s = Sample {
                time: format!("{:02}:{:02}:{:02}", time.wHour, time.wMinute, time.wSecond),
                timestamp_ms: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as u64,
                cpu: 100. * capacity.saturating_sub(idle.saturating_sub(old_idle)) as f64
                    / capacity as f64,
                ram: mem.dwMemoryLoad as f64,
                delay_ms: lag.swap(0, Ordering::Relaxed),
                processes: procs.read(capacity, seconds),
                ..Default::default()
            };
            counters.read(&mut s);
            if seconds < 10. && tx.send(s).is_err() {
                break;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn process_snapshot_includes_this_process() {
        let snapshot = super::Processes::default().read(1, 1.);
        assert!(snapshot.iter().any(|p| p.pid == std::process::id()));
        assert!(snapshot.len() > 1);
    }
}
