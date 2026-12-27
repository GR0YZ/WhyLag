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
}

impl Sample {
    fn pressure(&self) -> Option<Cause> {
        if self.delay_ms >= 300 {
            Some(Cause::Delay)
        } else if self.cpu >= 92.0 {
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
        for key in [Cause::Cpu, Cause::Ram, Cause::Disk, Cause::Gpu] {
            keep.extend(self.ranked(key).iter().take(8).map(|p| p.pid));
        }
        self.processes.retain(|p| keep.contains(&p.pid));
    }

    fn severity(&self, c: Cause) -> f64 {
        match c {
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
        let prev = self.samples.back().filter(|p| t - p.timestamp_ms <= 2200);
        if let Some(c) = s.pressure() {
            if let Some(e) = self
                .events
                .back()
                .filter(|e| e.cause == c && prev.is_some_and(|p| p.timestamp_ms == e.end))
            {
                let higher = self
                    .find(e.peak)
                    .is_none_or(|p| s.severity(c) > p.severity(c));
                let e = self.events.back_mut().unwrap();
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
