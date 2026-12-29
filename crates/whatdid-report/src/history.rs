use crate::{bytes, duration, sparkline, text};
use whatdid_core::history::{
    HistoryRecord, HistoryStats, MetricDelta, PruneResult, RunComparison, RunSource, SeriesStats,
    TrendReport,
};

pub fn recorded_notice(id: i64, width: usize, ascii: bool, color: bool) -> String {
    let arrow = if ascii { "->" } else { "→" };
    let line = format!("History {arrow} #{id}");
    text::style(text::fit(&line, width.max(1), ascii), color, 36)
}

pub fn json_list(records: &[HistoryRecord]) -> serde_json::Result<String> {
    serde_json::to_string(records)
}

pub fn json_show(record: &HistoryRecord) -> serde_json::Result<String> {
    serde_json::to_string(record)
}

pub fn json_compare(cmp: &RunComparison) -> serde_json::Result<String> {
    serde_json::to_string(cmp)
}

pub fn json_trends(trends: &TrendReport) -> serde_json::Result<String> {
    serde_json::to_string(trends)
}

pub fn json_stats(stats: &HistoryStats) -> serde_json::Result<String> {
    serde_json::to_string(stats)
}

pub fn json_prune(result: &PruneResult) -> serde_json::Result<String> {
    serde_json::to_string(result)
}

pub fn json_deleted(id: i64) -> serde_json::Result<String> {
    serde_json::to_string(&serde_json::json!({ "deleted": true, "id": id }))
}

pub fn list(records: &[HistoryRecord], width: usize, ascii: bool, color: bool) -> String {
    let width = width.max(1);
    if records.is_empty() {
        return text::fit("No recorded runs match the current filter.", width, ascii);
    }
    let sep = if ascii { " | " } else { " · " };
    let mut lines = Vec::with_capacity(records.len() + 2);
    let heading = format!(
        "History{sep}{} run{}",
        records.len(),
        if records.len() == 1 { "" } else { "s" }
    );
    lines.push(text::style(text::fit(&heading, width, ascii), color, 1));

    if width >= 96 {
        let header = format!(
            "{:>5}  {:<6}  {:<18}  {:>10}  {:>7}  {:>10}  {:>12}  {}",
            "ID", "STATUS", "TARGET", "WALL", "CPU", "RSS", "CHANGES", "WHEN"
        );
        lines.push(text::style(text::fit(&header, width, ascii), color, 2));
        for r in records {
            let status = status_badge(r.exit_code, r.signal, ascii);
            let target = target_label(r, 18, ascii);
            let wall = duration(r.elapsed_ns);
            let cpu = r
                .average_cpu_percent
                .map_or_else(|| "N/A".into(), |v| format!("{v:.1}%"));
            let rss = bytes(r.peak_memory_bytes);
            let changes = compact_changes(r);
            let when = format_timestamp_utc(r.recorded_at_ms);
            let row = format!(
                "#{:<4}  {:<6}  {:<18}  {:>10}  {:>7}  {:>10}  {:>12}  {}",
                r.id, status, target, wall, cpu, rss, changes, when
            );
            let fitted = text::fit(&row, width, ascii);
            if color && r.exit_code != 0 {
                lines.push(text::style(fitted, true, 31));
            } else {
                lines.push(fitted);
            }
        }
    } else if width >= 76 {
        let header = format!(
            "{:>5}  {:<6}  {:<14}  {:>10}  {:>7}  {:>10}  {}",
            "ID", "STATUS", "TARGET", "WALL", "CPU", "RSS", "WHEN"
        );
        lines.push(text::style(text::fit(&header, width, ascii), color, 2));
        for r in records {
            let status = status_badge(r.exit_code, r.signal, ascii);
            let target = target_label(r, 14, ascii);
            let wall = duration(r.elapsed_ns);
            let cpu = r
                .average_cpu_percent
                .map_or_else(|| "N/A".into(), |v| format!("{v:.1}%"));
            let rss = bytes(r.peak_memory_bytes);
            let when = format_timestamp_utc(r.recorded_at_ms);
            let row = format!(
                "#{:<4}  {:<6}  {:<14}  {:>10}  {:>7}  {:>10}  {}",
                r.id, status, target, wall, cpu, rss, when
            );
            let fitted = text::fit(&row, width, ascii);
            if color && r.exit_code != 0 {
                lines.push(text::style(fitted, true, 31));
            } else {
                lines.push(fitted);
            }
        }
    } else {
        for r in records {
            let status = status_badge(r.exit_code, r.signal, ascii);
            let target = target_label(r, 16, ascii);
            let wall = duration(r.elapsed_ns);
            let cpu = r
                .average_cpu_percent
                .map_or_else(|| "N/A".into(), |v| format!("{v:.1}%"));
            let line = format!("#{} {status} {target} {wall} {cpu}", r.id);
            let fitted = text::fit(&line, width, ascii);
            if color && r.exit_code != 0 {
                lines.push(text::style(fitted, true, 31));
            } else {
                lines.push(fitted);
            }
        }
    }
    lines.join("\n")
}

pub fn show(r: &HistoryRecord, width: usize, ascii: bool, color: bool) -> String {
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
    let head = format!("{mark} Run #{}  {status}", r.id);
    let mut lines = vec![text::style(
        text::fit(&head, width, ascii),
        color,
        if ok { 32 } else { 31 },
    )];
    let source = match r.source {
        RunSource::Command => "command",
        RunSource::Watch => "watch",
    };
    let program = r.program.as_deref().unwrap_or("<redacted>");
    let tag = r.tag.as_deref().unwrap_or("-");
    let rows: Vec<(&str, String)> = vec![
        ("Recorded", format_timestamp_utc(r.recorded_at_ms)),
        ("Source", source.into()),
        ("Program", text::safe(program, ascii)),
        ("Tag", text::safe(tag, ascii)),
        ("Wall", duration(r.elapsed_ns)),
        (
            "User CPU",
            r.user_cpu_ns
                .map_or_else(|| "N/A".into(), |v| duration(v.into())),
        ),
        (
            "Sys CPU",
            r.system_cpu_ns
                .map_or_else(|| "N/A".into(), |v| duration(v.into())),
        ),
        (
            "Avg CPU",
            r.average_cpu_percent
                .map_or_else(|| "N/A".into(), |v| format!("{v:.1}%")),
        ),
        ("Peak RSS", bytes(r.peak_memory_bytes)),
        ("Read", bytes(r.read_bytes)),
        ("Write", bytes(r.write_bytes)),
        ("I/O Src", r.io_source.as_deref().unwrap_or("N/A").into()),
        ("Samples", r.sample_count.to_string()),
    ];
    for (k, v) in rows {
        lines.push(text::fit(&format!("{k:<10} {v}"), width, ascii));
    }
    if r.files_mode.is_some() {
        let mode = r.files_mode.as_deref().unwrap_or("metadata");
        let a = r.files_added.unwrap_or(0);
        let m = r.files_modified.unwrap_or(0);
        let d = r.files_deleted.unwrap_or(0);
        let delta = r
            .files_delta_bytes
            .map_or_else(|| "N/A".into(), signed_bytes);
        lines.push(text::fit(
            &format!("Files      {mode}  +{a} ~{m} -{d}  {delta}"),
            width,
            ascii,
        ));
    }
    if let Some(obs) = r.processes_observed {
        let conc = r
            .processes_peak_concurrent
            .map_or_else(|| "N/A".into(), |v| v.to_string());
        lines.push(text::fit(
            &format!("Processes  {obs} observed  peak concurrent {conc}"),
            width,
            ascii,
        ));
    }
    lines.push(text::style(
        text::fit(
            "Privacy: arguments, environment, file paths and diffs are never stored.",
            width,
            ascii,
        ),
        color,
        2,
    ));
    lines.join("\n")
}

pub fn compare(cmp: &RunComparison, width: usize, ascii: bool, color: bool) -> String {
    let width = width.max(1);
    let arrow = if ascii { "->" } else { "→" };
    let head = format!("Compare #{} {arrow} #{}", cmp.baseline.id, cmp.target.id);
    let mut lines = vec![text::style(text::fit(&head, width, ascii), color, 1)];
    let meta = format!(
        "  #{} {} ({})  {arrow}  #{} {} ({})",
        cmp.baseline.id,
        target_label(&cmp.baseline, 16, ascii),
        status_badge(cmp.baseline.exit_code, cmp.baseline.signal, ascii),
        cmp.target.id,
        target_label(&cmp.target, 16, ascii),
        status_badge(cmp.target.exit_code, cmp.target.signal, ascii),
    );
    lines.push(text::fit(&meta, width, ascii));

    if width >= 68 {
        let header = format!(
            "{:<18}  {:>12}  {:>12}  {:>12}  {:>9}",
            "METRIC", "BASELINE", "TARGET", "DELTA", "CHANGE"
        );
        lines.push(text::style(text::fit(&header, width, ascii), color, 2));
        for m in &cmp.metrics {
            if m.baseline.is_none() && m.target.is_none() {
                continue;
            }
            let row = format!(
                "{:<18}  {:>12}  {:>12}  {:>12}  {:>9}",
                metric_label(m.name),
                format_metric(m.baseline, m.unit),
                format_metric(m.target, m.unit),
                format_signed_metric(m.delta, m.unit),
                format_pct(m.percent_change),
            );
            let fitted = text::fit(&row, width, ascii);
            lines.push(style_delta(fitted, m, color));
        }
    } else {
        for m in &cmp.metrics {
            if m.baseline.is_none() && m.target.is_none() {
                continue;
            }
            let line = format!(
                "{}: {} {arrow} {} ({})",
                metric_label(m.name),
                format_metric(m.baseline, m.unit),
                format_metric(m.target, m.unit),
                format_pct(m.percent_change),
            );
            lines.push(style_delta(text::fit(&line, width, ascii), m, color));
        }
    }
    lines.join("\n")
}

pub fn trends(t: &TrendReport, width: usize, ascii: bool, color: bool) -> String {
    let width = width.max(1);
    if t.runs == 0 {
        return text::fit("No recorded runs match the current filter.", width, ascii);
    }
    let sep = if ascii { " | " } else { " · " };
    let mut parts = vec![format!("{} runs", t.runs)];
    parts.push(format!("{} ok", t.succeeded));
    if t.failed > 0 {
        parts.push(format!("{} fail", t.failed));
    }
    if let Some(p) = &t.program {
        parts.push(format!("program={}", text::safe(p, ascii)));
    }
    if let Some(tag) = &t.tag {
        parts.push(format!("tag={}", text::safe(tag, ascii)));
    }
    let heading = format!("Trends{sep}{}", parts.join(sep));
    let mut lines = vec![text::style(text::fit(&heading, width, ascii), color, 1)];

    let spark_cols = width.saturating_sub(14).clamp(4, 36);
    for s in &t.series {
        if s.count == 0 {
            continue;
        }
        let values: Vec<Option<f64>> = t
            .points
            .iter()
            .map(|p| match s.name {
                "wall_ns" => Some(p.elapsed_ns as f64),
                "average_cpu_percent" => p.average_cpu_percent,
                "peak_memory_bytes" => p.peak_memory_bytes.map(|v| v as f64),
                "read_bytes" => p.read_bytes.map(|v| v as f64),
                "write_bytes" => p.write_bytes.map(|v| v as f64),
                _ => None,
            })
            .collect();
        let floor = if s.name == "average_cpu_percent" {
            100.0
        } else {
            0.0
        };
        let plot = if values.len() >= 2 && width >= 20 {
            format!("  {}", sparkline(&values, spark_cols, ascii, floor))
        } else {
            String::new()
        };
        let label = format!("{:<10}", metric_label(s.name));
        let delta = format_pct(s.delta_percent);
        lines.push(text::fit(&format!("{label}{plot}  {delta}"), width, ascii));
        lines.push(text::style(
            text::fit(&format_series_stats(s), width, ascii),
            color,
            2,
        ));
    }
    lines.join("\n")
}

pub fn stats(s: &HistoryStats, width: usize, ascii: bool, color: bool) -> String {
    let width = width.max(1);
    let mut lines = vec![text::style(
        text::fit("History database", width, ascii),
        color,
        1,
    )];
    let size = bytes(s.size_bytes);
    let oldest = s
        .oldest_recorded_at_ms
        .map_or_else(|| "N/A".into(), format_timestamp_utc);
    let newest = s
        .newest_recorded_at_ms
        .map_or_else(|| "N/A".into(), format_timestamp_utc);
    for (k, v) in [
        ("Path", text::safe(&s.path, ascii)),
        ("Size", size),
        ("Schema", format!("v{}", s.schema_version)),
        ("Runs", s.total_runs.to_string()),
        ("Programs", s.distinct_programs.to_string()),
        ("Tags", s.distinct_tags.to_string()),
        ("Oldest", oldest),
        ("Newest", newest),
    ] {
        lines.push(text::fit(&format!("{k:<10} {v}"), width, ascii));
    }
    lines.join("\n")
}

pub fn prune(res: &PruneResult, action: &str, width: usize, ascii: bool, color: bool) -> String {
    let width = width.max(1);
    let vac = if res.vacuumed { " (vacuumed)" } else { "" };
    let line = format!(
        "{action}: deleted {} run{}, {} remaining{vac}",
        res.deleted,
        if res.deleted == 1 { "" } else { "s" },
        res.remaining
    );
    text::style(text::fit(&line, width, ascii), color, 32)
}

fn format_series_stats(s: &SeriesStats) -> String {
    format!(
        "  min {}  med {}  avg {}  max {}  last {}",
        format_metric(s.min, s.unit),
        format_metric(s.median, s.unit),
        format_metric(s.mean, s.unit),
        format_metric(s.max, s.unit),
        format_metric(s.latest, s.unit),
    )
}

fn status_badge(exit_code: i32, signal: Option<i32>, ascii: bool) -> String {
    if let Some(sig) = signal {
        format!("sig{sig}")
    } else if exit_code == 0 {
        if ascii { "ok".into() } else { "✓ ok".into() }
    } else {
        format!("ex{exit_code}")
    }
}

fn target_label(r: &HistoryRecord, max_chars: usize, ascii: bool) -> String {
    let base = match (&r.program, &r.tag) {
        (Some(p), Some(t)) => format!("{p} [{t}]"),
        (Some(p), None) => p.clone(),
        (None, Some(t)) => format!("<redacted> [{t}]"),
        (None, None) => "<redacted>".into(),
    };
    let safe = text::safe(&base, ascii);
    if safe.chars().count() <= max_chars {
        safe
    } else {
        let mut out: String = safe.chars().take(max_chars.saturating_sub(1)).collect();
        out.push(if ascii { '~' } else { '…' });
        out
    }
}

fn compact_changes(r: &HistoryRecord) -> String {
    let mut parts = Vec::new();
    if let (Some(a), Some(m), Some(d)) = (r.files_added, r.files_modified, r.files_deleted) {
        parts.push(format!("+{a}~{m}-{d}"));
    }
    if let Some(p) = r.processes_observed {
        parts.push(format!("{p}p"));
    }
    if parts.is_empty() {
        "-".into()
    } else {
        parts.join(" ")
    }
}

fn metric_label(name: &str) -> &'static str {
    match name {
        "wall_ns" => "Wall",
        "cpu_total_ns" => "CPU Total",
        "user_cpu_ns" => "User CPU",
        "system_cpu_ns" => "Sys CPU",
        "average_cpu_percent" => "Avg CPU",
        "peak_memory_bytes" => "Peak RSS",
        "read_bytes" => "Read",
        "write_bytes" => "Write",
        "files_delta_bytes" => "File Delta",
        "processes_observed" => "Processes",
        _ => "Metric",
    }
}

fn format_metric(value: Option<f64>, unit: &str) -> String {
    let Some(v) = value else {
        return "N/A".into();
    };
    match unit {
        "ns" => {
            if v < 0.0 {
                format!("-{}", duration((-v).round() as u128))
            } else {
                duration(v.round() as u128)
            }
        }
        "bytes" => {
            if v < 0.0 {
                format!("-{}", bytes(Some((-v).round() as u64)))
            } else {
                bytes(Some(v.round() as u64))
            }
        }
        "%" => format!("{v:.1}%"),
        "count" => format!("{}", v.round() as i64),
        _ => format!("{v:.2}"),
    }
}

fn format_signed_metric(value: Option<f64>, unit: &str) -> String {
    let Some(v) = value else {
        return "N/A".into();
    };
    let sign = if v > 0.0 {
        "+"
    } else if v < 0.0 {
        "-"
    } else {
        ""
    };
    if unit == "%" {
        format!("{sign}{:.1} pp", v.abs())
    } else {
        format!("{sign}{}", format_metric(Some(v.abs()), unit))
    }
}

fn format_pct(value: Option<f64>) -> String {
    let Some(v) = value else {
        return "N/A".into();
    };
    format!("{v:+.1}%")
}

fn style_delta(line: String, m: &MetricDelta, color: bool) -> String {
    if !color {
        return line;
    }
    let cost_metric = matches!(
        m.name,
        "wall_ns" | "cpu_total_ns" | "user_cpu_ns" | "system_cpu_ns" | "peak_memory_bytes"
    );
    if !cost_metric {
        return line;
    }
    match m.percent_change {
        Some(pct) if pct >= 5.0 => text::style(line, true, 31),
        Some(pct) if pct <= -5.0 => text::style(line, true, 32),
        _ => line,
    }
}

fn signed_bytes(delta: i128) -> String {
    if delta == 0 {
        "0 B".into()
    } else if delta > 0 {
        format!("+{}", bytes(Some(delta.min(u64::MAX as i128) as u64)))
    } else {
        format!(
            "-{}",
            bytes(Some(delta.unsigned_abs().min(u64::MAX as u128) as u64))
        )
    }
}

/// Format UTC epoch milliseconds as `YYYY-MM-DD HH:MM` using civil-from-days.
fn format_timestamp_utc(ms: i64) -> String {
    let secs = ms.div_euclid(1_000);
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let hour = sod / 3_600;
    let minute = (sod % 3_600) / 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = if m <= 2 { y + 1 } else { y };
    (year, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatdid_core::history::{HistoryRecord, RunSource};

    fn rec(id: i64, elapsed_ms: u128, exit_code: i32) -> HistoryRecord {
        HistoryRecord {
            id,
            recorded_at_ms: 1_767_225_600_000 + id * 60_000,
            source: RunSource::Command,
            program: Some("cargo".into()),
            tag: Some("ci".into()),
            exit_code,
            signal: None,
            elapsed_ns: elapsed_ms * 1_000_000,
            user_cpu_ns: Some(10_000_000),
            system_cpu_ns: Some(5_000_000),
            peak_memory_bytes: Some(2 * 1024 * 1024),
            average_cpu_percent: Some(50.0),
            io_source: Some("test".into()),
            read_bytes: Some(1024),
            write_bytes: Some(2048),
            io_elapsed_ns: Some(elapsed_ms * 1_000_000),
            sample_count: 3,
            files_mode: Some("metadata".into()),
            files_added: Some(1),
            files_modified: Some(2),
            files_deleted: Some(0),
            files_delta_bytes: Some(512),
            files_scan_errors: Some(0),
            processes_observed: Some(3),
            processes_peak_concurrent: Some(2),
            processes_sampled_cpu_ns: Some(12_000_000),
            processes_peak_rss_sum_bytes: Some(3 * 1024 * 1024),
        }
    }

    #[test]
    fn list_renders_wide_and_narrow_without_overflow() {
        let rows = vec![rec(1, 100, 0), rec(2, 250, 1)];
        let wide = list(&rows, 100, true, false);
        assert!(wide.is_ascii());
        assert!(wide.contains("cargo [ci]"));
        assert!(wide.contains("2026-01-01 00:01"));
        assert!(wide.lines().all(|l| l.chars().count() <= 100));

        for w in [12, 24, 40, 60, 78, 120] {
            let out = list(&rows, w, true, false);
            assert!(
                out.lines().all(|l| l.chars().count() <= w),
                "width {w}: {out}"
            );
        }
    }

    #[test]
    fn show_and_compare_include_privacy_and_deltas() {
        let a = rec(1, 100, 0);
        let b = rec(2, 150, 0);
        let detail = show(&a, 80, true, false);
        assert!(detail.contains("never stored"));
        assert!(detail.contains("cargo"));

        let cmp = RunComparison {
            baseline: a,
            target: b,
            metrics: vec![
                MetricDelta::from_options("wall_ns", "ns", Some(100e6), Some(150e6)),
                MetricDelta::from_options("average_cpu_percent", "%", None, Some(50.0)),
            ],
        };
        let rendered = compare(&cmp, 80, true, false);
        assert!(rendered.contains("+50.0%"));
        assert!(rendered.contains("N/A"));
    }

    #[test]
    fn trends_and_stats_render_cleanly() {
        let report = TrendReport {
            program: Some("cargo".into()),
            tag: None,
            runs: 3,
            succeeded: 2,
            failed: 1,
            series: vec![SeriesStats {
                name: "wall_ns",
                unit: "ns",
                count: 3,
                missing: 0,
                min: Some(100e6),
                median: Some(150e6),
                mean: Some(150e6),
                max: Some(200e6),
                first: Some(100e6),
                latest: Some(200e6),
                delta_percent: Some(100.0),
            }],
            points: vec![
                whatdid_core::history::TrendPoint {
                    id: 1,
                    recorded_at_ms: 1000,
                    exit_code: 0,
                    elapsed_ns: 100_000_000,
                    average_cpu_percent: Some(50.0),
                    peak_memory_bytes: Some(1024),
                    read_bytes: None,
                    write_bytes: None,
                },
                whatdid_core::history::TrendPoint {
                    id: 2,
                    recorded_at_ms: 2000,
                    exit_code: 1,
                    elapsed_ns: 150_000_000,
                    average_cpu_percent: Some(60.0),
                    peak_memory_bytes: Some(2048),
                    read_bytes: None,
                    write_bytes: None,
                },
                whatdid_core::history::TrendPoint {
                    id: 3,
                    recorded_at_ms: 3000,
                    exit_code: 0,
                    elapsed_ns: 200_000_000,
                    average_cpu_percent: Some(70.0),
                    peak_memory_bytes: Some(3072),
                    read_bytes: None,
                    write_bytes: None,
                },
            ],
        };
        let rendered = trends(&report, 80, true, false);
        assert!(rendered.contains("Trends | 3 runs | 2 ok | 1 fail"));
        assert!(rendered.contains("+100.0%"));
        assert!(rendered.contains("min 100.00 ms"));

        let s = HistoryStats {
            path: "/tmp/history.db".into(),
            size_bytes: Some(16384),
            total_runs: 3,
            oldest_recorded_at_ms: Some(1_767_225_600_000),
            newest_recorded_at_ms: Some(1_767_225_660_000),
            distinct_programs: 1,
            distinct_tags: 1,
            schema_version: 1,
        };
        assert!(stats(&s, 80, true, false).contains("16.00 KiB"));
    }

    #[test]
    fn empty_states_and_utc_timestamp() {
        assert!(list(&[], 80, true, false).contains("No recorded runs"));
        assert_eq!(format_timestamp_utc(0), "1970-01-01 00:00");
        assert_eq!(format_timestamp_utc(1_767_225_600_000), "2026-01-01 00:00");
    }
}
