//! Convert parent-first OS observations to bounded process lifetimes.
#[cfg(test)]
mod tests;
use std::{collections::HashMap, time::Duration};
use whatdid_core::{Counters, ProcessScan, ProcessSpan, Timeline};

use whatdid_core::PROCESS_LIMIT;

pub fn interval(elapsed: Duration) -> Duration {
    Duration::from_millis(match elapsed.as_secs() {
        0..=9 => 50,
        10..=59 => 100,
        60..=599 => 250,
        _ => 500,
    })
}

fn span(id: usize, parent_id: Option<usize>, pid: u32, name: String, at: u128) -> ProcessSpan {
    ProcessSpan {
        id,
        parent_id,
        pid,
        name,
        first_seen_ns: at,
        last_seen_ns: at,
        missing_by_ns: None,
        span_ns: 0,
        cpu_ns: None,
        peak_rss_bytes: None,
        read_bytes: None,
        write_bytes: None,
    }
}

fn update(p: &mut ProcessSpan, c: Counters) {
    p.cpu_ns = p.cpu_ns.max(c.cpu_ns);
    p.peak_rss_bytes = p.peak_rss_bytes.max(c.rss_bytes);
    p.read_bytes = p.read_bytes.max(c.read_bytes);
    p.write_bytes = p.write_bytes.max(c.write_bytes);
}

pub struct Tracker {
    timeline: Timeline,
    ids: HashMap<(u32, u64), usize>,
    active: HashMap<u32, usize>,
}

impl Tracker {
    pub fn new(pid: u32, name: String) -> Self {
        Self {
            timeline: Timeline {
                spans: vec![span(0, None, pid, name, 0)],
                ..Default::default()
            },
            ids: HashMap::new(),
            active: HashMap::new(),
        }
    }

    pub fn record(&mut self, at: u128, scan: ProcessScan) {
        let t = &mut self.timeline;
        t.scans += 1;
        t.truncated |= scan.truncated;
        let root = t.spans[0].pid;
        if scan.readings.first().is_none_or(|p| p.pid != root) {
            t.incomplete_scans += 1;
            return;
        }
        let mut current = HashMap::new();
        let mut rss = Some(0u64);
        let mut incomplete = scan.incomplete;
        for reading in scan.readings {
            let pid = reading.pid;
            let id = if pid == root {
                0
            } else {
                let Some(&parent) = current.get(&reading.parent) else {
                    incomplete = true;
                    continue;
                };
                if let Some(&id) = self.ids.get(&(pid, reading.birth)) {
                    id
                } else {
                    if t.spans.len() >= PROCESS_LIMIT {
                        t.truncated = true;
                        incomplete = true;
                        continue;
                    }
                    let id = t.spans.len();
                    t.spans.push(span(id, Some(parent), pid, String::new(), at));
                    self.ids.insert((pid, reading.birth), id);
                    id
                }
            };
            current.insert(pid, id);
            let p = &mut t.spans[id];
            if !reading.name.is_empty() {
                p.name = reading.name;
            }
            p.last_seen_ns = at;
            p.missing_by_ns = None;
            update(p, reading.counters);
            rss = rss
                .zip(reading.counters.rss_bytes)
                .and_then(|(a, b)| a.checked_add(b));
        }
        for (pid, id) in &self.active {
            // A reused PID ends the previous identity even on a partial scan.
            if (!incomplete || current.contains_key(pid)) && current.get(pid) != Some(id) {
                t.spans[*id].missing_by_ns = Some(at);
            }
        }
        if incomplete {
            t.incomplete_scans += 1;
            self.active.extend(current);
            return;
        }
        t.peak_rss_sum_bytes = t.peak_rss_sum_bytes.max(rss);
        t.peak_concurrent = t.peak_concurrent.max(Some(current.len()));
        self.active = current;
    }

    pub fn snapshot(&self, elapsed: u128, additive_io: bool) -> Timeline {
        let mut t = Timeline {
            spans: self
                .timeline
                .spans
                .iter()
                .map(|p| ProcessSpan {
                    id: p.id,
                    parent_id: p.parent_id,
                    pid: p.pid,
                    name: p.name.clone(),
                    first_seen_ns: p.first_seen_ns,
                    last_seen_ns: p.last_seen_ns,
                    missing_by_ns: p.missing_by_ns,
                    span_ns: p
                        .missing_by_ns
                        .unwrap_or(elapsed)
                        .saturating_sub(p.first_seen_ns),
                    cpu_ns: p.cpu_ns,
                    peak_rss_bytes: p.peak_rss_bytes,
                    read_bytes: p.read_bytes,
                    write_bytes: p.write_bytes,
                })
                .collect(),
            scans: self.timeline.scans,
            incomplete_scans: self.timeline.incomplete_scans,
            truncated: self.timeline.truncated,
            peak_concurrent: self.timeline.peak_concurrent,
            sampled_cpu_ns: None,
            peak_rss_sum_bytes: self.timeline.peak_rss_sum_bytes,
            read_bytes: None,
            write_bytes: None,
            longest_child_ids: Vec::new(),
        };
        if let Some(root) = t.spans.first_mut() {
            root.last_seen_ns = elapsed;
            root.span_ns = elapsed.saturating_sub(root.first_seen_ns);
        }
        finalize_timeline(&mut t, elapsed, additive_io);
        t
    }

    pub fn finish(self, elapsed: u128, final_root: Counters, additive_io: bool) -> Timeline {
        let mut t = self.timeline;
        update(&mut t.spans[0], final_root);
        t.spans[0].last_seen_ns = elapsed;
        finalize_timeline(&mut t, elapsed, additive_io);
        t
    }
}

fn finalize_timeline(t: &mut Timeline, elapsed: u128, additive_io: bool) {
    for p in &mut t.spans {
        p.span_ns = p
            .missing_by_ns
            .unwrap_or(elapsed)
            .saturating_sub(p.first_seen_ns);
    }
    // Only direct counters belong here. Final Unix wait4 CPU can already
    // include waited descendants and Linux process I/O can do the same.
    let sum = |metric: fn(&ProcessSpan) -> Option<u64>| {
        t.spans
            .iter()
            .try_fold(0u64, |total, p| total.checked_add(metric(p)?))
    };
    t.sampled_cpu_ns = sum(|p| p.cpu_ns);
    if additive_io {
        t.read_bytes = sum(|p| p.read_bytes);
        t.write_bytes = sum(|p| p.write_bytes);
    }
    let mut ids: Vec<_> = (1..t.spans.len()).collect();
    ids.sort_by_key(|&id| std::cmp::Reverse(t.spans[id].span_ns));
    ids.truncate(3);
    t.longest_child_ids = ids;
}
