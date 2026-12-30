use whatdid_core::{Report, Sample};
pub mod ai;
pub mod bench;
pub mod development;
mod files;
pub mod history;
pub mod history_tui;
pub mod html;
pub mod live;
pub mod markdown;
pub mod schema;
pub mod session;
mod text;
mod timeline;

pub fn json(r: &Report) -> serde_json::Result<String> {
    serde_json::to_string(r)
}

pub fn html_notice(path: &str, width: usize, ascii: bool, color: bool) -> String {
    let arrow = if ascii { "->" } else { "→" };
    let line = format!("HTML {arrow} {}", text::safe(path, ascii));
    text::style(text::fit(&line, width.max(1), ascii), color, 36)
}

fn duration(ns: u128) -> String {
    if ns < 1_000_000 {
        format!("{:.1} us", ns as f64 / 1000.)
    } else if ns < 1_000_000_000 {
        format!("{:.2} ms", ns as f64 / 1e6)
    } else {
        format!("{:.3} s", ns as f64 / 1e9)
    }
}

// Status and metric values are ASCII. Keep even very long numbers visible.
fn wrap(text: &str, width: usize) -> String {
    let mut rest = text;
    let mut lines = Vec::new();
    while rest.len() > width {
        let split = rest[..=width].rfind(' ').unwrap_or(width);
        lines.push(&rest[..split]);
        rest = rest[split..].trim_start();
    }
    lines.push(rest);
    lines.join("\n")
}

pub fn summary(r: &Report, width: usize, ascii: bool, color: bool) -> String {
    let width = width.max(1);
    let ok = r.exit_code == 0;
    let mark = match (ascii, ok) {
        (true, true) => "OK",
        (true, false) => "FAIL",
        (false, true) => "✓",
        (false, false) => "✗",
    };
    let status = r.signal.map_or_else(
        || format!("exit {}", r.exit_code),
        |s| format!("signal {s}"),
    );
    let heading = format!("{mark} whatdid  {status}");
    let compact = format!("{mark} {status}");
    let heading = if heading.chars().count() <= width {
        heading
    } else if compact.chars().count() <= width {
        compact
    } else {
        wrap(&status, width)
    };
    let heading = if color {
        format!("\x1b[1;{}m{heading}\x1b[0m", if ok { 32 } else { 31 })
    } else {
        heading
    };
    let cpu = |v: Option<u64>| v.map_or_else(|| "N/A".into(), |v| duration(v.into()));
    let memory = r.usage.peak_memory_bytes.map_or_else(
        || "N/A".into(),
        |v| format!("{:.2} MiB", v as f64 / 1048576.),
    );
    let mut fields = vec![
        ("Wall", duration(r.elapsed_ns)),
        ("User", cpu(r.usage.user_cpu_ns)),
        ("System", cpu(r.usage.system_cpu_ns)),
        ("Peak RSS", memory),
    ];
    let resources = &r.resources;
    fields.push((
        "Avg CPU",
        resources
            .average_cpu_percent
            .map_or_else(|| "N/A".into(), |v| format!("{v:.1}%")),
    ));
    if resources.io_source.is_some() {
        let partial = resources.io_elapsed_ns.is_some_and(|at| at < r.elapsed_ns);
        fields.push((
            if partial { "~Read" } else { "Read" },
            bytes(resources.read_bytes),
        ));
        fields.push((
            if partial { "~Write" } else { "Write" },
            bytes(resources.write_bytes),
        ));
    }
    let mut output = format!("{heading}\n{}", resource_grid(&fields, width, ascii, color));
    let samples = &resources.samples;
    if samples.len() >= 2 && width >= 12 {
        // Reserve the same space on every row so time buckets stay aligned.
        let show_max = width >= 42;
        let columns = (width - 9 - if show_max { 20 } else { 0 }).min(56);
        let mut plot = |label: &str, values: Vec<Option<f64>>, floor: f64, code| {
            if values.iter().flatten().count() < 2 {
                return;
            }
            let peak = values.iter().flatten().copied().fold(0.0, f64::max);
            let value = match label {
                "CPU" => format!("{peak:.1}%"),
                "RSS" => bytes(Some(peak as u64)),
                _ if peak < 1.0 => "<1 B/s".to_owned(),
                _ if peak >= u64::MAX as f64 => format!("{peak:.2e} B/s"),
                _ => format!("{}/s", bytes(Some(peak.round() as u64))),
            };
            let suffix = if show_max && value.len() <= 14 {
                format!("  max {value}")
            } else {
                String::new()
            };
            let line = sparkline(&values, columns, ascii, floor);
            let line = text::style(line, color, code);
            output.push_str(&format!("\n{label:<9}{line}{suffix}"));
        };
        plot(
            "CPU",
            samples.iter().map(|p| p.cpu_percent).collect(),
            100.0,
            36,
        );
        plot(
            "RSS",
            samples
                .iter()
                .map(|p| p.rss_bytes.map(|v| v as f64))
                .collect(),
            0.0,
            35,
        );
        for (label, read) in [("Read/s", true), ("Write/s", false)] {
            let values = rates(samples, read);
            if values.iter().flatten().any(|v| *v > 0.0) {
                plot(label, values, 0.0, if read { 34 } else { 33 });
            }
        }
    }
    if let Some(tree) = &r.processes {
        output.push_str("\n\n");
        output.push_str(&timeline::render(tree, r.elapsed_ns, width, ascii, color));
    }
    if let Some(impact) = &r.files {
        output.push_str("\n\n");
        output.push_str(&files::render(impact, width, ascii, color));
    }
    output
}

fn bytes(value: Option<u64>) -> String {
    let Some(n) = value else { return "N/A".into() };
    if n < 1024 {
        return format!("{n} B");
    }
    let mut amount = n as f64;
    for unit in ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"] {
        amount /= 1024.;
        if amount < 1024. {
            return format!("{amount:.2} {unit}");
        }
    }
    unreachable!("u64 fits in EiB")
}

fn rates(points: &[Sample], read: bool) -> Vec<Option<f64>> {
    let mut last = Some(0);
    let mut time = 0;
    points
        .iter()
        .map(|p| {
            let current = if read { p.read_bytes } else { p.write_bytes };
            let dt = p.elapsed_ns.saturating_sub(time);
            let rate = current
                .zip(last)
                .and_then(|(v, l)| v.checked_sub(l))
                .filter(|_| dt > 0)
                .map(|delta| delta as f64 * 1e9 / dt as f64);
            time = p.elapsed_ns;
            last = current;
            rate
        })
        .collect()
}

fn sparkline(values: &[Option<f64>], columns: usize, ascii: bool, floor: f64) -> String {
    let levels = if ascii {
        ['.', ':', '-', '=', '+', '*', '#', '@']
    } else {
        ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█']
    };
    let peak = values.iter().flatten().copied().fold(floor, f64::max);
    let n = columns.min(values.len());
    (0..n)
        .map(|i| {
            let bucket = &values[i * values.len() / n..(i + 1) * values.len() / n];
            match bucket.iter().flatten().copied().reduce(f64::max) {
                None => '?',
                Some(_) if peak == 0.0 => levels[0],
                Some(v) => levels[(v / peak * 7.).round() as usize],
            }
        })
        .collect()
}

fn resource_grid(fields: &[(&str, String)], width: usize, ascii: bool, color: bool) -> String {
    // Measure plain ASCII cells before applying terminal styles.
    let sep = if ascii { "  |  " } else { "  ·  " };
    // Keep CPU times and I/O totals paired at intermediate widths.
    let [wall, user, system, rss, cpu, io @ ..] = fields else {
        return metrics(fields, width, ascii);
    };
    let wide = [wall, user, system, rss];
    let primary = [wall, cpu, rss];
    let times = [user, system];
    let compact = [wall, rss];
    let avg = [cpu];
    let totals = io.iter().collect::<Vec<_>>();
    let extra = fields[4..].iter().collect::<Vec<_>>();
    for rows in [
        &[&wide[..], &extra][..],
        &[&primary[..], &times, &totals],
        &[&compact[..], &times, &avg, &totals],
    ] {
        let columns = rows[0].len();
        let mut sizes = [0; 4];
        for row in rows {
            for (i, (key, value)) in row.iter().enumerate() {
                sizes[i] = sizes[i].max(key.len() + 1 + value.len());
            }
        }
        if sizes.iter().sum::<usize>() + 5 * (columns - 1) > width {
            continue;
        }
        let mut lines = Vec::new();
        for row in rows.iter().filter(|row| !row.is_empty()) {
            let mut line = String::new();
            for (i, (key, value)) in row.iter().enumerate() {
                if i > 0 {
                    line.push_str(&text::style(sep.into(), color, 2));
                }
                line.push_str(key);
                line.push_str(&" ".repeat(sizes[i] - key.len() - value.len()));
                line.push_str(&text::style(value.clone(), color, 1));
            }
            lines.push(line);
        }
        return lines.join("\n");
    }
    metrics(fields, width, ascii)
}

fn metrics(fields: &[(&str, String)], width: usize, ascii: bool) -> String {
    let sep = if ascii { "  |  " } else { "  ·  " };
    let row = fields
        .iter()
        .map(|(k, v)| format!("{k} {v}"))
        .collect::<Vec<_>>()
        .join(sep);
    if row.chars().count() <= width {
        row
    } else {
        fields
            .iter()
            .map(|(k, v)| {
                if 10 + v.len() <= width {
                    format!("{k:<9} {v}")
                } else if k.len() + v.len() < width {
                    format!("{k} {v}")
                } else {
                    format!("{}\n{}", wrap(k, width), wrap(v, width))
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Report {
        Report {
            files: None,
            processes: None,
            exit_code: 0,
            signal: None,
            elapsed_ns: 12_500_000,
            resources: Default::default(),
            usage: whatdid_core::Usage {
                user_cpu_ns: Some(2000),
                system_cpu_ns: None,
                peak_memory_bytes: Some(1572864),
            },
        }
    }
    #[test]
    fn wide_snapshot() {
        assert_eq!(
            summary(&sample(), 100, false, false),
            "✓ whatdid  exit 0\nWall 12.50 ms  ·  User 2.0 us  ·  System N/A  ·  Peak RSS 1.50 MiB\nAvg CPU   N/A"
        );
        let styled = summary(&sample(), 100, false, true);
        assert!(styled.starts_with("\x1b[1;32m✓ whatdid  exit 0\x1b[0m"));
        assert!(styled.contains("Wall \x1b[1m12.50 ms\x1b[0m"));
    }
    #[test]
    fn narrow_snapshot() {
        let mut r = sample();
        r.exit_code = 130;
        r.signal = Some(2);
        assert_eq!(
            summary(&r, 32, true, false),
            "FAIL whatdid  signal 2\nWall      12.50 ms\nUser      2.0 us\nSystem    N/A\nPeak RSS  1.50 MiB\nAvg CPU   N/A"
        );
        assert!(summary(&r, 16, true, false).starts_with("FAIL signal 2\n"));
    }
    #[test]
    fn fits_tiny_terminals() {
        let mut r = sample();
        r.exit_code = i32::MIN;
        r.elapsed_ns = u64::MAX.into();
        r.usage.peak_memory_bytes = Some(u64::MAX);
        for width in 1..=120 {
            for ascii in [false, true] {
                let text = summary(&r, width, ascii, false);
                assert!(
                    text.lines()
                        .all(|line| !line.is_empty() && line.chars().count() <= width),
                    "{width}: {text}"
                );
            }
        }
    }
    #[test]
    fn compact_snapshot() {
        assert_eq!(
            summary(&sample(), 16, true, false),
            "OK exit 0\nWall 12.50 ms\nUser      2.0 us\nSystem    N/A\nPeak RSS\n1.50 MiB\nAvg CPU   N/A"
        );
    }
    #[test]
    fn missing_is_null() {
        assert!(json(&sample()).unwrap().contains("\"system_cpu_ns\":null"));
    }

    #[test]
    fn trends_snapshot() {
        let mut r = sample();
        r.resources.io_source = Some("test");
        r.resources.write_bytes = Some(2048);
        r.resources.average_cpu_percent = Some(50.0);
        for i in 0..3u64 {
            r.resources.samples.push(Sample {
                elapsed_ns: u128::from(i + 1) * 1_000_000_000,
                cpu_percent: Some(i as f64 * 50.0),
                rss_bytes: Some(1024 * (i + 1)),
                read_bytes: None,
                write_bytes: Some(i * 1024),
            });
        }
        let text = summary(&r, 100, false, false);
        assert!(text.ends_with("Avg CPU 50.0%  ·  Read    N/A  ·  Write 2.00 KiB\nCPU      ▁▅█  max 100.0%\nRSS      ▃▆█  max 3.00 KiB\nWrite/s  ▁██  max 1.00 KiB/s"),"{text}");
        assert!(summary(&r, 80, false, true).contains("\x1b[36m▁▅█\x1b[0m"));
        for width in [40, 60, 80] {
            let grid = summary(&r, width, true, false);
            assert!(
                grid.lines()
                    .any(|l| l.contains("Read") && l.contains("Write")),
                "{grid}"
            );
        }
        assert!(!summary(&r, 41, false, false).contains("max "));
        r.resources.samples[2].cpu_percent = Some(20.0);
        r.resources.samples = r.resources.samples.repeat(50);
        assert!(summary(&r, 42, false, false).contains("max 50.0%"));
        for width in 1..=100 {
            let ascii = summary(&r, width, true, false);
            assert!(ascii.is_ascii());
            assert!(ascii.lines().all(|l| l.len() <= width));
        }
    }

    #[test]
    fn gaps_and_bucket_peaks() {
        let values = [None, Some(1.), Some(100.), Some(0.)];
        assert_eq!(sparkline(&values, 4, true, 100.), "?.@.");
        assert_eq!(sparkline(&values, 2, false, 100.), "▁█");
        assert_eq!(sparkline(&[Some(0.5), Some(0.)], 2, false, 100.), "▁▁");
    }
}
