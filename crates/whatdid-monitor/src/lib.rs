use std::time::Duration;
use whatdid_core::{Counters, Resources, Sample};

const LIMIT: usize = 512;

pub fn interval(elapsed: Duration) -> Duration {
    Duration::from_millis(match elapsed.as_secs() {
        0..=9 => 100,
        10..=59 => 250,
        60..=599 => 1000,
        _ => 5000,
    })
}

pub fn percent(cpu: Option<u64>, wall: u128) -> Option<f64> {
    let cpu = cpu?;
    (wall > 0).then_some(cpu as f64 * 100.0 / wall as f64)
}

#[derive(Default)]
pub struct Monitor {
    pub resources: Resources,
    previous: Option<(u128, u64)>,
    attachment: Option<Counters>,
    stride: usize,
    skipped: usize,
}

impl Monitor {
    /// Seed cumulative counters for an already-running process before recording deltas.
    pub fn seed(&mut self, at: u128, c: Counters) {
        self.attachment = Some(c);
        self.previous = c.cpu_ns.map(|v| (at, v));
    }

    pub fn record_io(&mut self, at: u128, c: Counters) {
        if c.read_bytes.is_some() || c.write_bytes.is_some() {
            self.resources.io_elapsed_ns = Some(at);
            self.resources.read_bytes = c.read_bytes;
            self.resources.write_bytes = c.write_bytes;
        }
    }
    pub fn record(&mut self, at: u128, mut c: Counters) {
        if let Some(base) = self.attachment {
            let delta = |value: Option<u64>, initial| {
                value.zip(initial).and_then(|(v, b)| v.checked_sub(b))
            };
            c.read_bytes = delta(c.read_bytes, base.read_bytes);
            c.write_bytes = delta(c.write_bytes, base.write_bytes);
        }
        self.record_io(at, c);
        self.skipped += 1;
        if self.skipped < self.stride {
            return;
        }
        self.skipped = 0;
        let points = &mut self.resources.samples;
        // Retain a bounded timeline spanning the whole command. The final
        // retained point remains the baseline for the next CPU delta.
        if points.len() == LIMIT {
            let mut index = 0;
            points.retain(|_| {
                index += 1;
                index % 2 == 0
            });
            self.stride = self.stride.max(1).saturating_mul(2);
        }
        let baseline = self
            .previous
            .or_else(|| self.attachment.is_none().then_some((0, 0)));
        let cpu_percent = baseline.and_then(|(last_at, last_cpu)| {
            percent(
                c.cpu_ns.and_then(|v| v.checked_sub(last_cpu)),
                at.saturating_sub(last_at),
            )
        });
        if let Some(v) = c.cpu_ns {
            self.previous = Some((at, v));
        }
        self.resources.samples.push(Sample {
            elapsed_ns: at,
            cpu_percent,
            rss_bytes: c.rss_bytes,
            read_bytes: c.read_bytes,
            write_bytes: c.write_bytes,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adaptive_intervals() {
        for (sec, ms) in [
            (0, 100),
            (9, 100),
            (10, 250),
            (59, 250),
            (60, 1000),
            (599, 1000),
            (600, 5000),
        ] {
            assert_eq!(
                interval(Duration::from_secs(sec)),
                Duration::from_millis(ms)
            );
        }
    }

    #[test]
    fn deltas_and_missing_data() {
        let mut m = Monitor::default();
        m.record(
            100,
            Counters {
                cpu_ns: Some(200),
                read_bytes: Some(4096),
                ..Default::default()
            },
        );
        m.record(200, Counters::default());
        m.record(
            300,
            Counters {
                cpu_ns: Some(250),
                ..Default::default()
            },
        );
        m.record(
            400,
            Counters {
                cpu_ns: Some(10),
                ..Default::default()
            },
        );
        let points = &m.resources.samples;
        assert_eq!(points[0].cpu_percent, Some(200.));
        assert_eq!(points[1].cpu_percent, None);
        assert_eq!(points[2].cpu_percent, Some(25.));
        assert_eq!(points[3].cpu_percent, None);
        assert_eq!(m.resources.read_bytes, Some(4096));
        assert_eq!(m.resources.io_elapsed_ns, Some(100));
        assert_eq!(percent(Some(5), 0), None);
    }

    #[test]
    fn seed_prevents_preexisting_cpu_spike() {
        let mut m = Monitor::default();
        m.seed(
            0,
            Counters {
                cpu_ns: Some(5_000_000),
                rss_bytes: Some(2048),
                ..Default::default()
            },
        );
        m.record(
            100_000_000,
            Counters {
                cpu_ns: Some(55_000_000),
                rss_bytes: Some(4096),
                ..Default::default()
            },
        );
        assert_eq!(m.resources.samples.len(), 1);
        assert_eq!(m.resources.samples[0].cpu_percent, Some(50.0));
    }

    #[test]
    fn attachment_excludes_prior_io_and_unknown_cpu() {
        let mut m = Monitor::default();
        m.seed(
            0,
            Counters {
                read_bytes: Some(100),
                ..Default::default()
            },
        );
        m.record(
            100,
            Counters {
                cpu_ns: Some(900),
                read_bytes: Some(105),
                write_bytes: Some(22),
                ..Default::default()
            },
        );
        let p = &m.resources.samples[0];
        assert_eq!(
            (p.cpu_percent, p.read_bytes, p.write_bytes),
            (None, Some(5), None)
        );
        m.record(
            200,
            Counters {
                cpu_ns: Some(920),
                read_bytes: Some(1),
                ..Default::default()
            },
        );
        assert_eq!(m.resources.samples[1].read_bytes, None);
        assert_eq!(m.resources.samples[1].cpu_percent, Some(20.));
    }

    #[test]
    fn long_history_stays_bounded() {
        let mut m = Monitor::default();
        for i in 1..=100_000u64 {
            m.record(
                u128::from(i),
                Counters {
                    cpu_ns: Some(i),
                    write_bytes: Some(i),
                    ..Default::default()
                },
            );
            assert!(m.resources.samples.len() <= LIMIT);
        }
        let points = &m.resources.samples;
        assert!(points.first().unwrap().elapsed_ns < 1000);
        assert!(points.last().unwrap().elapsed_ns > 99_000);
        assert!(points.windows(2).all(|w| w[0].elapsed_ns < w[1].elapsed_ns));
        assert!(points.iter().all(|p| p.cpu_percent == Some(100.0)));
        assert_eq!(m.resources.write_bytes, Some(100_000));
    }
}
