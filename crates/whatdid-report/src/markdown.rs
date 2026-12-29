use crate::{bytes, duration};
use whatdid_core::Report;
use whatdid_core::bench::{BenchStats, BenchmarkReport};

/// Render a single command execution `Report` as GitHub-flavored Markdown.
pub fn report(r: &Report) -> String {
    let status = r.signal.map_or_else(
        || format!("exit {}", r.exit_code),
        |s| format!("signal {s}"),
    );
    let cpu_u = r
        .usage
        .user_cpu_ns
        .map_or_else(|| "N/A".into(), |v| duration(v.into()));
    let cpu_s = r
        .usage
        .system_cpu_ns
        .map_or_else(|| "N/A".into(), |v| duration(v.into()));
    let avg_cpu = r
        .resources
        .average_cpu_percent
        .map_or_else(|| "N/A".into(), |v| format!("{v:.1}%"));
    let rss = bytes(r.usage.peak_memory_bytes);

    let mut out = String::new();
    out.push_str(&format!("## whatdid report ({status})\n\n"));
    out.push_str("| Metric | Value |\n| --- | ---: |\n");
    out.push_str(&format!("| Wall | {} |\n", duration(r.elapsed_ns)));
    out.push_str(&format!("| User CPU | {cpu_u} |\n"));
    out.push_str(&format!("| System CPU | {cpu_s} |\n"));
    out.push_str(&format!("| Avg CPU | {avg_cpu} |\n"));
    out.push_str(&format!("| Peak RSS | {rss} |\n"));
    if r.resources.io_source.is_some() {
        out.push_str(&format!("| Read | {} |\n", bytes(r.resources.read_bytes)));
        out.push_str(&format!("| Write | {} |\n", bytes(r.resources.write_bytes)));
    }

    if let Some(p) = &r.processes {
        let conc = p
            .peak_concurrent
            .map_or_else(|| "N/A".into(), |v| v.to_string());
        out.push_str(&format!(
            "\n### Processes\n\nObserved **{}** process spans (peak concurrent: **{conc}**, scans: {}).\n",
            p.spans.len(),
            p.scans
        ));
    }

    if let Some(f) = &r.files {
        out.push_str(&format!(
            "\n### Filesystem impact\n\nRoot `{}` ({}): **+{}** added, **~{}** modified, **-{}** deleted, net delta `{}` bytes.\n",
            f.root, f.mode, f.added, f.modified, f.deleted, f.delta_bytes
        ));
    }

    out.trim_end().to_string()
}

/// Render a repeated-run `BenchmarkReport` as GitHub-flavored Markdown.
pub fn benchmark(r: &BenchmarkReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "## whatdid benchmark ({} runs, {} warmup, {} ok, {} fail)\n\n",
        r.runs, r.warmup, r.succeeded, r.failed
    ));
    out.push_str("| Metric | Mean | Median | StdDev | Min | P95 | P99 | Max |\n");
    out.push_str("| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |\n");

    let push_row = |out: &mut String, name: &str, s: &BenchStats, is_bytes: bool| {
        let fmt = |v: f64| {
            if is_bytes {
                bytes(Some(v.round().max(0.0) as u64))
            } else {
                duration(v.round().max(0.0) as u128)
            }
        };
        out.push_str(&format!(
            "| {name} | {} | {} | {} | {} | {} | {} | {} |\n",
            fmt(s.mean),
            fmt(s.median),
            fmt(s.stddev),
            fmt(s.min),
            fmt(s.p95),
            fmt(s.p99),
            fmt(s.max),
        ));
    };

    if let Some(s) = &r.wall_ns {
        push_row(&mut out, "Wall", s, false);
    }
    if let Some(s) = &r.cpu_total_ns {
        push_row(&mut out, "CPU Total", s, false);
    }
    if let Some(s) = &r.peak_memory_bytes {
        push_row(&mut out, "Peak RSS", s, true);
    }
    if let Some(s) = &r.files_delta_bytes {
        push_row(&mut out, "File Delta", s, true);
    }

    if let Some(reg) = &r.regression {
        let verdict = if reg.passed { "PASS" } else { "REGRESSION" };
        let pct = reg
            .percent_change
            .map_or_else(|| "N/A".into(), |p| format!("{p:+.1}%"));
        out.push_str(&format!(
            "\n**Regression check: {verdict}** — baseline `{}` → current `{}` (`{pct}`, limit `+{:.1}%`).\n",
            duration(reg.baseline_median_ns.round().max(0.0) as u128),
            duration(reg.current_median_ns.round().max(0.0) as u128),
            reg.max_regression_percent
        ));
    }

    out.trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatdid_core::{Resources, Usage};

    #[test]
    fn renders_report_and_benchmark_markdown_tables() {
        let r = Report {
            exit_code: 0,
            signal: None,
            elapsed_ns: 42_000_000,
            usage: Usage {
                user_cpu_ns: Some(10_000_000),
                system_cpu_ns: Some(2_000_000),
                peak_memory_bytes: Some(1_048_576),
            },
            resources: Resources::default(),
            files: None,
            processes: None,
        };
        let md = report(&r);
        assert!(md.contains("## whatdid report (exit 0)"));
        assert!(md.contains("| Wall | 42.00 ms |"));

        let b = BenchmarkReport {
            warmup: 1,
            runs: 3,
            succeeded: 3,
            failed: 0,
            wall_ns: BenchStats::from_values([10e6, 20e6, 30e6]),
            cpu_total_ns: None,
            peak_memory_bytes: None,
            files_delta_bytes: None,
            samples: Vec::new(),
            regression: None,
        };
        let bmd = benchmark(&b);
        assert!(bmd.contains("## whatdid benchmark (3 runs, 1 warmup, 3 ok, 0 fail)"));
        assert!(bmd.contains("| Wall |"));
    }
}
