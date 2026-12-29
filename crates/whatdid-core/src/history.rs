use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RunSource {
    Command,
    Watch,
}

impl RunSource {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Watch => "watch",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusFilter {
    Ok,
    Fail,
}

/// Summary metrics persisted for one run.
///
/// By design this never includes command arguments, environment variables,
/// working directory paths, file paths, hashes or text diffs.
#[derive(Debug, Clone, Serialize)]
pub struct HistoryRecord {
    pub id: i64,
    pub recorded_at_ms: i64,
    pub source: RunSource,
    pub program: Option<String>,
    pub tag: Option<String>,
    pub exit_code: i32,
    pub signal: Option<i32>,
    pub elapsed_ns: u128,
    pub user_cpu_ns: Option<u64>,
    pub system_cpu_ns: Option<u64>,
    pub peak_memory_bytes: Option<u64>,
    pub average_cpu_percent: Option<f64>,
    pub io_source: Option<String>,
    pub read_bytes: Option<u64>,
    pub write_bytes: Option<u64>,
    pub io_elapsed_ns: Option<u128>,
    pub sample_count: usize,
    pub files_mode: Option<String>,
    pub files_added: Option<usize>,
    pub files_modified: Option<usize>,
    pub files_deleted: Option<usize>,
    pub files_delta_bytes: Option<i128>,
    pub files_scan_errors: Option<usize>,
    pub processes_observed: Option<usize>,
    pub processes_peak_concurrent: Option<usize>,
    pub processes_sampled_cpu_ns: Option<u64>,
    pub processes_peak_rss_sum_bytes: Option<u64>,
}

/// Optional metadata supplied when recording a run.
#[derive(Debug, Clone, Default)]
pub struct RecordOptions {
    pub source: Option<RunSource>,
    pub program: Option<String>,
    pub tag: Option<String>,
    pub private: bool,
    pub recorded_at_ms: Option<i64>,
}

/// Portable filter criteria for history queries, trends and pruning.
#[derive(Debug, Clone, Default)]
pub struct HistoryQuery {
    pub program: Option<String>,
    pub tag: Option<String>,
    pub status: Option<StatusFilter>,
    pub since_ms: Option<i64>,
    pub limit: Option<usize>,
}

/// Comparison result for one numeric metric (`target - baseline`).
#[derive(Debug, Clone, Serialize)]
pub struct MetricDelta {
    pub name: &'static str,
    pub unit: &'static str,
    pub baseline: Option<f64>,
    pub target: Option<f64>,
    pub delta: Option<f64>,
    pub percent_change: Option<f64>,
}

impl MetricDelta {
    pub fn from_options(
        name: &'static str,
        unit: &'static str,
        baseline: Option<f64>,
        target: Option<f64>,
    ) -> Self {
        let (delta, percent_change) = match (baseline, target) {
            (Some(b), Some(t)) if b.is_finite() && t.is_finite() => {
                let d = t - b;
                let pct = if b.abs() > 0.0 {
                    Some((d / b) * 100.0)
                } else {
                    None
                };
                (Some(d), pct)
            }
            _ => (None, None),
        };
        Self {
            name,
            unit,
            baseline,
            target,
            delta,
            percent_change,
        }
    }
}

/// Side-by-side comparison between two recorded runs.
#[derive(Debug, Clone, Serialize)]
pub struct RunComparison {
    pub baseline: HistoryRecord,
    pub target: HistoryRecord,
    pub metrics: Vec<MetricDelta>,
}

/// Aggregate distribution over a series of numeric observations.
#[derive(Debug, Clone, Serialize)]
pub struct SeriesStats {
    pub name: &'static str,
    pub unit: &'static str,
    pub count: usize,
    pub missing: usize,
    pub min: Option<f64>,
    pub median: Option<f64>,
    pub mean: Option<f64>,
    pub max: Option<f64>,
    pub first: Option<f64>,
    pub latest: Option<f64>,
    pub delta_percent: Option<f64>,
}

/// One chronological observation in a trend report.
#[derive(Debug, Clone, Serialize)]
pub struct TrendPoint {
    pub id: i64,
    pub recorded_at_ms: i64,
    pub exit_code: i32,
    pub elapsed_ns: u128,
    pub average_cpu_percent: Option<f64>,
    pub peak_memory_bytes: Option<u64>,
    pub read_bytes: Option<u64>,
    pub write_bytes: Option<u64>,
}

/// Trend summary across matching runs ordered oldest to newest.
#[derive(Debug, Clone, Serialize)]
pub struct TrendReport {
    pub program: Option<String>,
    pub tag: Option<String>,
    pub runs: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub series: Vec<SeriesStats>,
    pub points: Vec<TrendPoint>,
}

/// Database metadata and storage overview.
#[derive(Debug, Clone, Serialize)]
pub struct HistoryStats {
    pub path: String,
    pub size_bytes: Option<u64>,
    pub total_runs: usize,
    pub oldest_recorded_at_ms: Option<i64>,
    pub newest_recorded_at_ms: Option<i64>,
    pub distinct_programs: usize,
    pub distinct_tags: usize,
    pub schema_version: u32,
}

/// Retention criteria for pruning history records.
#[derive(Debug, Clone, Default)]
pub struct RetentionPolicy {
    pub keep_days: Option<u64>,
    pub keep_last: Option<usize>,
    pub program: Option<String>,
    pub tag: Option<String>,
}

/// Result of a retention prune or clear operation.
#[derive(Debug, Clone, Serialize)]
pub struct PruneResult {
    pub deleted: usize,
    pub remaining: usize,
    pub vacuumed: bool,
}
