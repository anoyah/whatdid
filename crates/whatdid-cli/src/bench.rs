use serde_json::Value;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::Path;
use whatdid_core::bench::{BenchFilesRun, BenchRun, BenchStats, BenchmarkReport, RegressionCheck};
use whatdid_fs::{Mode, Observation};

pub struct BenchFilesConfig<'a> {
    pub root: &'a Path,
    pub exclude: &'a [String],
    pub gitignore: bool,
}

pub struct BenchConfig<'a> {
    pub runs: usize,
    pub warmup: usize,
    pub low_overhead: bool,
    pub baseline: Option<&'a Path>,
    pub max_regression_percent: f64,
    pub files: Option<BenchFilesConfig<'a>>,
}

fn check_interrupt() -> Result<(), String> {
    if whatdid_platform::interrupt_exit_code().is_some() {
        return Err("benchmark interrupted".into());
    }
    Ok(())
}

/// Run warmup iterations followed by measured iterations and compute summary statistics.
pub fn execute(
    program: &OsString,
    args: &[OsString],
    cfg: &BenchConfig<'_>,
) -> Result<BenchmarkReport, String> {
    if cfg.runs == 0 {
        return Err("--runs must be at least 1".into());
    }
    if !cfg.max_regression_percent.is_finite() || cfg.max_regression_percent < 0.0 {
        return Err("--max-regression must be a non-negative number".into());
    }

    let baseline_median_ns = match cfg.baseline {
        Some(path) => Some(load_baseline_median_ns(path)?),
        None => None,
    };

    for _ in 0..cfg.warmup {
        check_interrupt()?;
        let _ = whatdid_runner::run(program, args, true, cfg.low_overhead, false)
            .map_err(|e| format!("warmup failed: {e}"))?;
    }

    let mut samples = Vec::new();
    let mut succeeded = 0usize;
    let mut failed = 0usize;

    for idx in 1..=cfg.runs {
        check_interrupt()?;
        let observation = match &cfg.files {
            Some(fc) => Some(
                Observation::begin(fc.root, fc.exclude, fc.gitignore, Mode::Metadata)
                    .map_err(|e| format!("cannot observe files before run #{idx}: {e}"))?,
            ),
            None => None,
        };
        check_interrupt()?;
        let r = whatdid_runner::run(program, args, true, cfg.low_overhead, false)
            .map_err(|e| format!("benchmark run #{idx} failed: {e}"))?;
        check_interrupt()?;
        let files = observation.map(|scan| {
            let impact = scan.finish(|| whatdid_platform::interrupt_exit_code().is_some());
            BenchFilesRun {
                added: impact.added,
                modified: impact.modified,
                deleted: impact.deleted,
                delta_bytes: impact.delta_bytes,
                scan_errors: impact.scan_errors,
            }
        });
        check_interrupt()?;
        if r.exit_code == 0 {
            succeeded += 1;
        } else {
            failed += 1;
        }
        samples.push(BenchRun {
            index: idx,
            exit_code: r.exit_code,
            signal: r.signal,
            elapsed_ns: r.elapsed_ns,
            user_cpu_ns: r.usage.user_cpu_ns,
            system_cpu_ns: r.usage.system_cpu_ns,
            peak_memory_bytes: r.usage.peak_memory_bytes,
            average_cpu_percent: r.resources.average_cpu_percent,
            files,
        });
    }

    let wall_ns = BenchStats::from_values(samples.iter().map(|s| s.elapsed_ns as f64));
    let cpu_total_ns = BenchStats::from_values(samples.iter().filter_map(|s| {
        match (s.user_cpu_ns, s.system_cpu_ns) {
            (Some(u), Some(sys)) => Some(u as f64 + sys as f64),
            (Some(u), None) => Some(u as f64),
            (None, Some(sys)) => Some(sys as f64),
            (None, None) => None,
        }
    }));
    let peak_memory_bytes = BenchStats::from_values(
        samples
            .iter()
            .filter_map(|s| s.peak_memory_bytes.map(|v| v as f64)),
    );
    let files_delta_bytes = if cfg.files.is_some() {
        BenchStats::from_values(
            samples
                .iter()
                .filter_map(|s| s.files.as_ref().map(|f| f.delta_bytes as f64)),
        )
    } else {
        None
    };

    let regression = match (baseline_median_ns, &wall_ns) {
        (Some(base), Some(curr)) => Some(RegressionCheck::evaluate(
            base,
            curr.median,
            cfg.max_regression_percent,
        )),
        _ => None,
    };

    Ok(BenchmarkReport {
        warmup: cfg.warmup,
        runs: cfg.runs,
        succeeded,
        failed,
        wall_ns,
        cpu_total_ns,
        peak_memory_bytes,
        files_delta_bytes,
        samples,
        regression,
    })
}

fn load_baseline_median_ns(path: &Path) -> Result<f64, String> {
    let raw = fs::read_to_string(path).map_err(|e| {
        if e.kind() == io::ErrorKind::NotFound {
            format!("baseline file not found: {}", path.display())
        } else {
            format!("cannot read baseline {}: {e}", path.display())
        }
    })?;
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("invalid baseline JSON in {}: {e}", path.display()))?;

    // Accept either a BenchmarkReport (`wall_ns.median`) or a single Report (`elapsed_ns`).
    if let Some(m) = val
        .get("wall_ns")
        .and_then(|w| w.get("median"))
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
    {
        return Ok(m);
    }
    if let Some(e) = val
        .get("elapsed_ns")
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
    {
        return Ok(e);
    }
    Err(format!(
        "baseline JSON in {} must contain wall_ns.median or elapsed_ns",
        path.display()
    ))
}
