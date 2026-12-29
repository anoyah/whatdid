use serde::Serialize;

/// Per-run aggregate filesystem impact recorded when `--bench` is combined with `--files`.
#[derive(Debug, Clone, Serialize)]
pub struct BenchFilesRun {
    pub added: usize,
    pub modified: usize,
    pub deleted: usize,
    pub delta_bytes: i128,
    pub scan_errors: usize,
}

/// Summary metrics for one measured iteration in a benchmark suite.
#[derive(Debug, Clone, Serialize)]
pub struct BenchRun {
    pub index: usize,
    pub exit_code: i32,
    pub signal: Option<i32>,
    pub elapsed_ns: u128,
    pub user_cpu_ns: Option<u64>,
    pub system_cpu_ns: Option<u64>,
    pub peak_memory_bytes: Option<u64>,
    pub average_cpu_percent: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<BenchFilesRun>,
}

/// Descriptive statistics for one numeric metric across repeated runs.
#[derive(Debug, Clone, Serialize)]
pub struct BenchStats {
    pub count: usize,
    pub min: f64,
    pub mean: f64,
    pub median: f64,
    pub stddev: f64,
    pub p95: f64,
    pub p99: f64,
    pub max: f64,
}

impl BenchStats {
    /// Compute min, mean, median, sample stddev, p95, p99 and max.
    /// Returns `None` if no finite values are provided.
    pub fn from_values(values: impl IntoIterator<Item = f64>) -> Option<Self> {
        let mut xs: Vec<f64> = values.into_iter().filter(|v| v.is_finite()).collect();
        if xs.is_empty() {
            return None;
        }
        xs.sort_by(f64::total_cmp);
        let n = xs.len();
        let min = xs[0];
        let max = xs[n - 1];
        let sum: f64 = xs.iter().sum();
        let mean = sum / n as f64;
        let median = percentile_sorted(&xs, 0.50);
        let p95 = percentile_sorted(&xs, 0.95);
        let p99 = percentile_sorted(&xs, 0.99);
        let stddev = if n < 2 {
            0.0
        } else {
            let var = xs.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1) as f64;
            var.sqrt()
        };
        Some(Self {
            count: n,
            min,
            mean,
            median,
            stddev,
            p95,
            p99,
            max,
        })
    }
}

/// Linear interpolation percentile on a non-empty sorted slice (`p` in `[0.0, 1.0]`).
fn percentile_sorted(sorted: &[f64], p: f64) -> f64 {
    if sorted.len() == 1 {
        return sorted[0];
    }
    let pos = p.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = pos.ceil() as usize;
    if lo == hi {
        sorted[lo]
    } else {
        let frac = pos - lo as f64;
        sorted[lo] + (sorted[hi] - sorted[lo]) * frac
    }
}

/// Comparison of current benchmark median wall time against a baseline JSON report.
#[derive(Debug, Clone, Serialize)]
pub struct RegressionCheck {
    pub baseline_median_ns: f64,
    pub current_median_ns: f64,
    pub delta_ns: f64,
    pub percent_change: Option<f64>,
    pub max_regression_percent: f64,
    pub passed: bool,
}

impl RegressionCheck {
    pub fn evaluate(
        baseline_median_ns: f64,
        current_median_ns: f64,
        max_regression_percent: f64,
    ) -> Self {
        let delta_ns = current_median_ns - baseline_median_ns;
        let percent_change = if baseline_median_ns.abs() > 0.0 {
            Some((delta_ns / baseline_median_ns) * 100.0)
        } else {
            None
        };
        let passed = percent_change.is_none_or(|pct| pct <= max_regression_percent);
        Self {
            baseline_median_ns,
            current_median_ns,
            delta_ns,
            percent_change,
            max_regression_percent,
            passed,
        }
    }
}

/// Aggregated report produced by `whatdid --bench`.
#[derive(Debug, Clone, Serialize)]
pub struct BenchmarkReport {
    pub warmup: usize,
    pub runs: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub wall_ns: Option<BenchStats>,
    pub cpu_total_ns: Option<BenchStats>,
    pub peak_memory_bytes: Option<BenchStats>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files_delta_bytes: Option<BenchStats>,
    pub samples: Vec<BenchRun>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub regression: Option<RegressionCheck>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bench_stats_computes_distribution_accurately() {
        let s = BenchStats::from_values([10.0, 20.0, 30.0, 40.0, 50.0]).unwrap();
        assert_eq!(s.count, 5);
        assert_eq!(s.min, 10.0);
        assert_eq!(s.max, 50.0);
        assert_eq!(s.mean, 30.0);
        assert_eq!(s.median, 30.0);
        assert!((s.stddev - 15.8113883).abs() < 1e-5);
        assert!((s.p95 - 48.0).abs() < 1e-6);
        assert!((s.p99 - 49.6).abs() < 1e-6);
    }

    #[test]
    fn bench_stats_handles_single_and_empty() {
        assert!(BenchStats::from_values([]).is_none());
        let single = BenchStats::from_values([42.0, f64::NAN]).unwrap();
        assert_eq!(single.count, 1);
        assert_eq!(single.stddev, 0.0);
        assert_eq!(single.p95, 42.0);
        assert_eq!(single.p99, 42.0);
    }

    #[test]
    fn regression_check_enforces_threshold() {
        let pass = RegressionCheck::evaluate(100.0, 108.0, 10.0);
        assert!(pass.passed);
        assert!((pass.percent_change.unwrap() - 8.0).abs() < 1e-6);

        let fail = RegressionCheck::evaluate(100.0, 115.0, 10.0);
        assert!(!fail.passed);
        assert!((fail.percent_change.unwrap() - 15.0).abs() < 1e-6);
    }
}
