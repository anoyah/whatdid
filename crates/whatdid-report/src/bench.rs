use crate::{bytes, duration, sparkline, text};
use whatdid_core::bench::{BenchStats, BenchmarkReport};

pub fn json(report: &BenchmarkReport) -> serde_json::Result<String> {
    serde_json::to_string(report)
}

pub fn render(r: &BenchmarkReport, width: usize, ascii: bool, color: bool) -> String {
    let width = width.max(1);
    let sep = if ascii { " | " } else { " · " };
    let ok = r.failed == 0 && r.regression.as_ref().is_none_or(|reg| reg.passed);
    let mark = match (ascii, ok) {
        (true, true) => "OK",
        (true, false) => "FAIL",
        (false, true) => "✓",
        (false, false) => "✗",
    };
    let head = format!(
        "{mark} Benchmark{sep}{} run{} ({} ok{}){sep}warmup {}",
        r.runs,
        if r.runs == 1 { "" } else { "s" },
        r.succeeded,
        if r.failed > 0 {
            format!(", {} fail", r.failed)
        } else {
            String::new()
        },
        r.warmup,
    );
    let mut lines = vec![text::style(
        text::fit(&head, width, ascii),
        color,
        if ok { 32 } else { 31 },
    )];

    let metric_rows: Vec<(&str, &BenchStats, bool)> = [
        r.wall_ns.as_ref().map(|s| ("Wall", s, false)),
        r.cpu_total_ns.as_ref().map(|s| ("CPU Total", s, false)),
        r.peak_memory_bytes.as_ref().map(|s| ("Peak RSS", s, true)),
        r.files_delta_bytes.as_ref().map(|s| ("File Δ", s, true)),
    ]
    .into_iter()
    .flatten()
    .collect();

    if width >= 76 {
        let header = format!(
            "{:<9} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9}",
            "METRIC", "MEAN", "MEDIAN", "STDDEV", "MIN", "P95", "P99"
        );
        lines.push(text::style(text::fit(&header, width, ascii), color, 2));
        for (label, s, is_bytes) in metric_rows {
            let label = if ascii && label == "File Δ" {
                "File dB"
            } else {
                label
            };
            let fmt = |v: f64| {
                if is_bytes {
                    if v < 0.0 {
                        format!("-{}", bytes(Some((-v).round() as u64)))
                    } else {
                        bytes(Some(v.round().max(0.0) as u64))
                    }
                } else {
                    duration(v.round().max(0.0) as u128)
                }
            };
            let row = format!(
                "{:<9} {:>9} {:>9} {:>9} {:>9} {:>9} {:>9}",
                label,
                fmt(s.mean),
                fmt(s.median),
                fmt(s.stddev),
                fmt(s.min),
                fmt(s.p95),
                fmt(s.p99),
            );
            lines.push(text::fit(&row, width, ascii));
        }
    } else {
        for (label, s, is_bytes) in metric_rows {
            let label = if ascii && label == "File Δ" {
                "File dB"
            } else {
                label
            };
            let fmt = |v: f64| {
                if is_bytes {
                    if v < 0.0 {
                        format!("-{}", bytes(Some((-v).round() as u64)))
                    } else {
                        bytes(Some(v.round().max(0.0) as u64))
                    }
                } else {
                    duration(v.round().max(0.0) as u128)
                }
            };
            let line = format!(
                "{label}: med {}  mean {}  ±{}  p95 {}",
                fmt(s.median),
                fmt(s.mean),
                fmt(s.stddev),
                fmt(s.p95),
            );
            lines.push(text::fit(&line, width, ascii));
        }
    }

    if let Some(last_files) = r.samples.iter().rev().find_map(|s| s.files.as_ref()) {
        let f_line = format!(
            "Files     last run +{} ~{} -{}  delta {} B{}",
            last_files.added,
            last_files.modified,
            last_files.deleted,
            last_files.delta_bytes,
            if last_files.scan_errors > 0 {
                format!(" ({} scan errors)", last_files.scan_errors)
            } else {
                String::new()
            }
        );
        lines.push(text::fit(&f_line, width, ascii));
    }

    if r.samples.len() >= 2 && width >= 18 {
        let wall_vals: Vec<Option<f64>> = r
            .samples
            .iter()
            .map(|s| Some(s.elapsed_ns as f64))
            .collect();
        let plot = sparkline(&wall_vals, (width - 10).min(48), ascii, 0.0);
        lines.push(text::fit(&format!("Runs      {plot}"), width, ascii));
    }

    if let Some(reg) = &r.regression {
        let status = if reg.passed { "PASS" } else { "REGRESSION" };
        let pct = reg
            .percent_change
            .map_or_else(|| "N/A".into(), |p| format!("{p:+.1}%"));
        let line = format!(
            "Check     {status}  baseline {} -> current {} ({pct}, max +{:.1}%)",
            duration(reg.baseline_median_ns.round().max(0.0) as u128),
            duration(reg.current_median_ns.round().max(0.0) as u128),
            reg.max_regression_percent,
        );
        lines.push(text::style(
            text::fit(&line, width, ascii),
            color,
            if reg.passed { 32 } else { 31 },
        ));
    }

    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatdid_core::bench::{BenchRun, RegressionCheck};

    fn sample_report(passed: bool) -> BenchmarkReport {
        BenchmarkReport {
            warmup: 1,
            runs: 3,
            succeeded: 3,
            failed: 0,
            wall_ns: BenchStats::from_values([100e6, 110e6, 120e6]),
            cpu_total_ns: BenchStats::from_values([50e6, 55e6, 60e6]),
            peak_memory_bytes: BenchStats::from_values([1_048_576.0, 2_097_152.0, 2_097_152.0]),
            files_delta_bytes: None,
            samples: vec![
                BenchRun {
                    index: 1,
                    exit_code: 0,
                    signal: None,
                    elapsed_ns: 100_000_000,
                    user_cpu_ns: Some(40_000_000),
                    system_cpu_ns: Some(10_000_000),
                    peak_memory_bytes: Some(1_048_576),
                    average_cpu_percent: Some(50.0),
                    files: None,
                },
                BenchRun {
                    index: 2,
                    exit_code: 0,
                    signal: None,
                    elapsed_ns: 110_000_000,
                    user_cpu_ns: Some(45_000_000),
                    system_cpu_ns: Some(10_000_000),
                    peak_memory_bytes: Some(2_097_152),
                    average_cpu_percent: Some(50.0),
                    files: None,
                },
                BenchRun {
                    index: 3,
                    exit_code: 0,
                    signal: None,
                    elapsed_ns: 120_000_000,
                    user_cpu_ns: Some(50_000_000),
                    system_cpu_ns: Some(10_000_000),
                    peak_memory_bytes: Some(2_097_152),
                    average_cpu_percent: Some(50.0),
                    files: None,
                },
            ],
            regression: Some(RegressionCheck::evaluate(
                100e6,
                if passed { 105e6 } else { 125e6 },
                10.0,
            )),
        }
    }

    #[test]
    fn renders_wide_and_narrow_without_overflow() {
        let r = sample_report(true);
        let wide = render(&r, 84, true, false);
        assert!(wide.is_ascii());
        assert!(wide.contains("METRIC"));
        assert!(wide.contains("PASS"));
        for w in [24, 40, 60, 78, 84, 120] {
            let out = render(&r, w, true, false);
            assert!(
                out.lines().all(|l| l.chars().count() <= w),
                "width {w}: {out}"
            );
        }
    }

    #[test]
    fn regression_failure_is_highlighted() {
        let r = sample_report(false);
        let out = render(&r, 100, true, false);
        assert!(out.contains("FAIL Benchmark"));
        assert!(out.contains("REGRESSION"));
        assert!(out.contains("+25.0%"));
    }
}
