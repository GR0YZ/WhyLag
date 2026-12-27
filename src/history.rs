use serde::Serialize;
use std::collections::VecDeque;

#[derive(Clone, Debug, Default, Serialize)]
pub struct Process {
    pub name: String,
    pub pid: u32,
    pub cpu: f64,
    pub io_mib_s: f64,
    pub ram_mib: u64,
    pub gpu: Option<f64>,
}

#[derive(Clone, Default, Serialize)]
pub struct Sample {
    pub timestamp_ms: u64,
    pub time: String,
    pub cpu: f64,
    pub ram: f64,
    pub disk: Option<f64>,
    pub gpu: Option<f64>,
    pub delay_ms: u64,
    pub processes: Vec<Process>,
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize)]
pub enum Cause {
    Delay,
    Cpu,
    Ram,
    Disk,
    Gpu,
    Marker,
}

pub const RESOURCES: [Cause; 4] = [Cause::Cpu, Cause::Gpu, Cause::Ram, Cause::Disk];
pub const MAX_GAP_MS: u64 = 2200;

pub struct Analysis {
    pub before: [Option<f64>; 4],
    pub focus: Option<Cause>,
}

impl Sample {
    pub fn loads(&self) -> [Option<f64>; 4] {
        [Some(self.cpu), self.gpu, Some(self.ram), self.disk]
    }

    fn pressure(&self) -> Option<Cause> {
        if self.delay_ms >= 300 {
            Some(Cause::Delay)
        } else {
            self.busy_resource()
        }
    }

    fn busy_resource(&self) -> Option<Cause> {
        if self.cpu >= 92.0 {
            Some(Cause::Cpu)
        } else if self.disk.unwrap_or_default() >= 95.0 {
            Some(Cause::Disk)
        } else if self.ram >= 94.0 {
            Some(Cause::Ram)
        } else if self.gpu.unwrap_or_default() >= 98.0 {
            Some(Cause::Gpu)
        } else {
            None
        }
    }

    pub fn ranked(&self, cause: Cause) -> Vec<&Process> {
        let score = |p: &Process| match cause {
            Cause::Ram => p.ram_mib as f64,
            Cause::Disk => p.io_mib_s,
            Cause::Gpu => p.gpu.unwrap_or_default(),
            _ => p.cpu,
        };
        let mut rows: Vec<_> = self.processes.iter().collect();
        rows.sort_by(|a, b| score(b).total_cmp(&score(a)));
        rows
    }

    pub fn compact(&mut self) {
        let mut keep = std::collections::HashSet::new();
        for key in RESOURCES {
            keep.extend(self.ranked(key).iter().take(8).map(|p| p.pid));
        }
        self.processes.retain(|p| keep.contains(&p.pid));
    }

    fn severity(&self, c: Cause) -> f64 {
        match c {
            Cause::Marker => 0.,
            Cause::Delay => self.delay_ms as f64,
            Cause::Cpu => self.cpu,
            Cause::Disk => self.disk.unwrap_or_default(),
            Cause::Ram => self.ram,
            Cause::Gpu => self.gpu.unwrap_or_default(),
        }
    }
}

#[derive(Serialize)]
pub struct Event {
    pub cause: Cause,
    pub start: u64,
    pub end: u64,
    pub peak: u64,
}

#[derive(Default, Serialize)]
pub struct History {
    pub samples: VecDeque<Sample>,
    pub events: VecDeque<Event>,
}

impl History {
    pub fn find(&self, t: u64) -> Option<&Sample> {
        self.samples.iter().rev().find(|s| s.timestamp_ms == t)
    }

    // Markers are independent of automatic events, even during a long plateau.
    pub fn mark(&mut self) -> Option<u64> {
        let t = self.samples.back()?.timestamp_ms;
        if !self
            .events
            .back()
            .is_some_and(|e| e.cause == Cause::Marker && e.peak == t)
        {
            self.events.push_back(Event {
                cause: Cause::Marker,
                start: t,
                end: t,
                peak: t,
            });
        }
        Some(t)
    }

    // A user often hits the shortcut a second or two after the hitch.
    // Keep the original mark and offer a separate jump to a nearby reading.
    pub fn preceding_spike(&self, t: u64) -> Option<&Sample> {
        if !self
            .events
            .iter()
            .any(|e| e.cause == Cause::Marker && e.peak == t)
        {
            return None;
        }
        let mut next = t;
        for s in self
            .samples
            .iter()
            .rev()
            .skip_while(|s| s.timestamp_ms >= t)
        {
            if t - s.timestamp_ms > 3000 || next - s.timestamp_ms > MAX_GAP_MS {
                break;
            }
            if s.pressure().is_some() {
                return Some(s);
            }
            next = s.timestamp_ms;
        }
        None
    }

    pub fn analyze(&self, sample: &Sample) -> Analysis {
        let t = sample.timestamp_ms;
        let start = self
            .events
            .iter()
            .rev()
            .find(|e| e.cause != Cause::Marker && e.start <= t && t <= e.end)
            .map_or(t, |e| e.start);
        let mut totals = [0.; 4];
        let mut counts = [0u32; 4];
        let mut next = start;
        for s in self
            .samples
            .iter()
            .rev()
            .skip_while(|s| s.timestamp_ms >= start)
        {
            if start - s.timestamp_ms > 10_000 || next - s.timestamp_ms > MAX_GAP_MS {
                break;
            }
            next = s.timestamp_ms;
            for (i, v) in s.loads().into_iter().enumerate() {
                if let Some(v) = v {
                    totals[i] += v;
                    counts[i] += 1;
                }
            }
        }
        Analysis {
            before: std::array::from_fn(|i| {
                (counts[i] >= 3).then(|| totals[i] / f64::from(counts[i]))
            }),
            focus: sample.busy_resource(),
        }
    }

    pub fn push(&mut self, mut s: Sample) {
        let t = s.timestamp_ms;
        if self.samples.back().is_some_and(|p| p.timestamp_ms >= t) {
            *self = Self::default();
        }
        let cutoff = t.saturating_sub(1_800_000);
        while self
            .samples
            .front()
            .is_some_and(|p| p.timestamp_ms <= cutoff)
        {
            self.samples.pop_front();
        }
        self.events.retain(|e| e.end > cutoff);
        if let Some(e) = self.events.front_mut().filter(|e| e.start <= cutoff)
            && let Some(first) = self.samples.front()
        {
            e.start = first.timestamp_ms;
            if e.peak <= cutoff {
                e.peak = self
                    .samples
                    .iter()
                    .take_while(|p| p.timestamp_ms <= e.end)
                    .max_by(|a, b| a.severity(e.cause).total_cmp(&b.severity(e.cause)))
                    .map_or(e.start, |p| p.timestamp_ms);
            }
        }
        s.compact();
        let prev = self
            .samples
            .back()
            .filter(|p| t - p.timestamp_ms <= MAX_GAP_MS);
        if let Some(c) = s.pressure() {
            let last = self.events.iter().rposition(|e| e.cause != Cause::Marker);
            if let Some(i) = last.filter(|&i| {
                self.events[i].cause == c
                    && prev.is_some_and(|p| p.timestamp_ms == self.events[i].end)
            }) {
                let higher = self
                    .find(self.events[i].peak)
                    .is_none_or(|p| s.severity(c) > p.severity(c));
                let e = &mut self.events[i];
                if higher {
                    e.peak = t;
                }
                e.end = t;
            } else if c == Cause::Delay {
                self.events.push_back(Event {
                    cause: c,
                    start: t,
                    end: t,
                    peak: t,
                });
            } else if let Some(p) = prev.filter(|p| p.pressure() == Some(c)) {
                let peak = if p.severity(c) > s.severity(c) {
                    p.timestamp_ms
                } else {
                    t
                };
                self.events.push_back(Event {
                    cause: c,
                    start: p.timestamp_ms,
                    end: t,
                    peak,
                });
            }
        }
        self.samples.push_back(s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(t: u64, cpu: f64) -> Sample {
        Sample {
            timestamp_ms: t * 1000,
            cpu,
            ..Default::default()
        }
    }
    #[test]
    fn filters_spikes_and_groups_peaks() {
        let mut h = History::default();
        for (i, c) in [97., 20., 93., 99., 96., 10.].into_iter().enumerate() {
            h.push(at(i as u64 + 1, c));
        }
        assert_eq!(h.events.len(), 1);
        let e = &h.events[0];
        assert_eq!((e.start, e.peak, e.end), (3000, 4000, 5000));
    }
    #[test]
    fn gap_breaks_streak_delay_is_immediate() {
        let mut h = History::default();
        h.push(at(1, 98.));
        h.push(at(9, 99.));
        assert!(h.events.is_empty());
        h.push(Sample {
            delay_ms: 350,
            ..at(10, 0.)
        });
        assert_eq!(h.events[0].cause, Cause::Delay);
        h.push(at(1810, 5.));
        assert_eq!(h.samples.len(), 1);
        assert!(h.events.is_empty());
    }
    #[test]
    fn long_events_keep_an_accessible_peak() {
        let mut h = History::default();
        h.push(at(1, 100.));
        for n in 2..1810 {
            h.push(at(n, 95.));
        }
        assert_eq!(h.samples.len(), 1800);
        assert!(h.find(h.events[0].peak).is_some());
    }
    #[test]
    fn marks_do_not_split_or_hide_automatic_events() {
        let mut h = History::default();
        assert_eq!(h.mark(), None);
        h.push(at(1, 96.));
        h.mark();
        h.push(at(2, 97.));
        h.mark();
        h.mark();
        h.push(at(3, 99.));
        assert_eq!(h.events.len(), 3);
        assert_eq!((h.events[1].start, h.events[1].peak), (1000, 3000));
        assert_eq!(
            serde_json::to_value(&h).unwrap()["events"][2]["cause"],
            "Marker"
        );
        h.push(at(1802, 2.));
        assert_eq!(h.events.len(), 1);
        assert_eq!(h.events[0].start, 3000);
        h.push(at(1803, 2.));
        assert!(h.events.is_empty());
    }
    #[test]
    fn delayed_mark_links_only_to_a_recent_spike() {
        let mut h = History::default();
        for n in 1..=4 {
            h.push(at(n, if n == 1 { 99. } else { 8. }));
        }
        assert!(h.preceding_spike(4000).is_none());
        h.mark();
        assert_eq!(h.preceding_spike(4000).unwrap().timestamp_ms, 1000);
        h.push(at(5, 0.));
        h.mark();
        assert!(h.preceding_spike(5000).is_none());
        h.push(at(6, 99.));
        h.push(at(9, 0.));
        h.mark();
        assert!(h.preceding_spike(9000).is_none());
    }
    #[test]
    fn baseline_excludes_entire_event_and_missing_counters() {
        let mut h = History::default();
        h.push(at(1, 76.));
        for n in 2..12 {
            h.push(Sample {
                gpu: (n < 5).then_some(60.),
                disk: (n < 4).then_some(80.),
                ..at(n, n as f64)
            });
        }
        h.push(at(12, 93.));
        h.push(at(13, 95.));
        h.mark();
        h.push(at(14, 99.));
        let a = h.analyze(h.find(14000).unwrap());
        assert_eq!(a.before, [Some(6.5), Some(60.), Some(0.), None]);
        assert_eq!(a.focus, Some(Cause::Cpu));
        assert_eq!(h.analyze(h.find(13000).unwrap()).before, a.before);
    }
    #[test]
    fn gaps_and_short_history_leave_baseline_unknown() {
        let mut h = History::default();
        for n in [1, 2, 3, 7, 8] {
            h.push(at(n, 12.));
        }
        h.push(Sample {
            delay_ms: 444,
            gpu: Some(99.),
            ..at(9, 24.)
        });
        let a = h.analyze(h.samples.back().unwrap());
        assert_eq!(a.before, [None; 4]);
        assert_eq!(a.focus, Some(Cause::Gpu));
        assert_eq!(h.analyze(h.find(1000).unwrap()).focus, None);
    }
    #[test]
    fn preserves_distinct_io_leader() {
        let mut s = at(1, 0.);
        for pid in 1..50 {
            s.processes.push(Process {
                pid,
                cpu: pid as f64,
                io_mib_s: 50. - pid as f64,
                ..Default::default()
            });
        }
        s.compact();
        assert_eq!(s.ranked(Cause::Disk)[0].pid, 1);
        assert_eq!(s.ranked(Cause::Cpu)[0].pid, 49);
        assert!(s.processes.len() <= 32);
    }
}
