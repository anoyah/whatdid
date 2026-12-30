use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, Row, params_from_iter};
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use whatdid_core::Report;
use whatdid_core::history::{
    HistoryQuery, HistoryRecord, HistoryStats, MetricDelta, PruneResult, RecordOptions,
    RetentionPolicy, RunComparison, RunSource, SeriesStats, StatusFilter, TrendPoint, TrendReport,
};

mod development;
mod tracking;
pub const SCHEMA_VERSION: u32 = 2;
const MAX_LABEL_CHARS: usize = 128;

#[derive(Debug, thiserror::Error)]
pub enum HistoryError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("run #{0} not found")]
    NotFound(i64),
    #[error("invalid query: {0}")]
    InvalidQuery(String),
    #[error("corrupt history field '{field}': {value}")]
    CorruptField { field: &'static str, value: String },
}

pub type Result<T> = std::result::Result<T, HistoryError>;

/// Reference to a recorded run in a `--compare` specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunRef {
    Id(i64),
    Latest,
    Previous,
}

/// SQLite-backed local history store.
pub struct HistoryStore {
    conn: Connection,
    path: Option<PathBuf>,
}

/// Return the default platform-specific SQLite database path.
pub fn default_db_path() -> Option<PathBuf> {
    if let Some(override_path) = std::env::var_os("WHATDID_HISTORY_DB")
        && !override_path.is_empty()
    {
        return Some(PathBuf::from(override_path));
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("whatdid")
                .join("history.db"),
        )
    }
    #[cfg(target_os = "windows")]
    {
        let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA"))?;
        Some(PathBuf::from(base).join("whatdid").join("history.db"))
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME")
            && !xdg.is_empty()
        {
            return Some(PathBuf::from(xdg).join("whatdid").join("history.db"));
        }
        let home = std::env::var_os("HOME")?;
        Some(
            PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("whatdid")
                .join("history.db"),
        )
    }
}

pub fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis().min(i64::MAX as u128) as i64)
        .unwrap_or(0)
}

/// Extract a sanitized executable basename only. Never retains directories or arguments.
pub fn sanitize_program(raw: &OsStr) -> Option<String> {
    let text = raw.to_string_lossy();
    let base = text.rsplit(['/', '\\']).next().unwrap_or(text.as_ref());
    sanitize_label(base)
}

/// Sanitize a user-supplied tag by removing control characters and bounding length.
pub fn sanitize_tag(raw: &str) -> Option<String> {
    sanitize_label(raw)
}

fn sanitize_label(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let clean: String = trimmed
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_LABEL_CHARS)
        .collect();
    let clean = clean.trim().to_string();
    if clean.is_empty() { None } else { Some(clean) }
}

/// Parse a relative duration (`30s`, `15m`, `24h`, `7d`, `2w`), date (`YYYY-MM-DD`),
/// or Unix epoch seconds into a UTC millisecond timestamp.
pub fn parse_since(spec: &str, reference_ms: i64) -> Result<i64> {
    let s = spec.trim();
    if s.is_empty() {
        return Err(HistoryError::InvalidQuery(
            "--since value cannot be empty".into(),
        ));
    }
    if let Some((num, unit)) = split_duration(s) {
        let count: i64 = num
            .parse()
            .map_err(|_| HistoryError::InvalidQuery(format!("invalid duration '{s}'")))?;
        if count < 0 {
            return Err(HistoryError::InvalidQuery(format!(
                "duration must be non-negative: '{s}'"
            )));
        }
        let mult_ms: i64 = match unit {
            "s" => 1_000,
            "m" => 60_000,
            "h" => 3_600_000,
            "d" => 86_400_000,
            "w" => 604_800_000,
            _ => {
                return Err(HistoryError::InvalidQuery(format!(
                    "unsupported duration unit '{unit}' in '{s}' (use s, m, h, d, w)"
                )));
            }
        };
        let delta = count
            .checked_mul(mult_ms)
            .ok_or_else(|| HistoryError::InvalidQuery(format!("duration too large: '{s}'")))?;
        return Ok(reference_ms.saturating_sub(delta));
    }
    if let Some(ms) = parse_iso_date_utc(s) {
        return Ok(ms);
    }
    if let Ok(secs) = s.parse::<i64>() {
        if secs < 0 {
            return Err(HistoryError::InvalidQuery(format!(
                "timestamp must be non-negative: '{s}'"
            )));
        }
        return secs
            .checked_mul(1_000)
            .ok_or_else(|| HistoryError::InvalidQuery(format!("timestamp too large: '{s}'")));
    }
    Err(HistoryError::InvalidQuery(format!(
        "invalid --since '{s}' (use e.g. 30m, 24h, 7d, 2026-12-01, or unix seconds)"
    )))
}

fn split_duration(s: &str) -> Option<(&str, &str)> {
    let idx = s.find(|c: char| !c.is_ascii_digit())?;
    if idx == 0 {
        return None;
    }
    let (num, unit) = s.split_at(idx);
    if unit.len() == 1 && unit.bytes().all(|b| b.is_ascii_alphabetic()) {
        Some((num, unit))
    } else {
        None
    }
}

/// Parse `YYYY-MM-DD` as 00:00:00 UTC using Howard Hinnant's civil-from-days formula.
fn parse_iso_date_utc(s: &str) -> Option<i64> {
    let bytes = s.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i64 = s[0..4].parse().ok()?;
    let month: u32 = s[5..7].parse().ok()?;
    let day: u32 = s[8..10].parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let max_day = match month {
        2 => {
            if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if day > max_day {
        return None;
    }
    let days = days_from_civil(year, month, day);
    days.checked_mul(86_400_000)
}

fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400) as u64;
    let m = month as u64;
    let d = day as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

/// Parse a `--compare` specification such as `12..15`, `prev..latest`, or `12`.
pub fn parse_compare_spec(spec: &str) -> Result<(RunRef, RunRef)> {
    let s = spec.trim();
    if let Some((a, b)) = s.split_once("..") {
        let left = parse_run_ref(a)?;
        let right = parse_run_ref(b)?;
        Ok((left, right))
    } else {
        let left = parse_run_ref(s)?;
        Ok((left, RunRef::Latest))
    }
}

fn parse_run_ref(raw: &str) -> Result<RunRef> {
    let s = raw.trim();
    if s.eq_ignore_ascii_case("latest") || s.eq_ignore_ascii_case("last") {
        return Ok(RunRef::Latest);
    }
    if s.eq_ignore_ascii_case("prev") || s.eq_ignore_ascii_case("previous") {
        return Ok(RunRef::Previous);
    }
    let stripped = s.strip_prefix('#').unwrap_or(s);
    let id: i64 = stripped
        .parse()
        .map_err(|_| HistoryError::InvalidQuery(format!("invalid run reference '{s}'")))?;
    if id <= 0 {
        return Err(HistoryError::InvalidQuery(format!(
            "run id must be positive: '{s}'"
        )));
    }
    Ok(RunRef::Id(id))
}

impl HistoryStore {
    /// Open (or create with owner-only permissions) the SQLite database at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && !parent.exists()
        {
            fs::create_dir_all(parent)?;
            restrict_dir_permissions(parent);
        }
        let existed = path.exists();
        let conn = Connection::open(&path)?;
        if !existed {
            restrict_file_permissions(&path);
        }
        let store = Self {
            conn,
            path: Some(path),
        };
        store.configure_and_migrate()?;
        Ok(store)
    }

    /// Open an isolated in-memory database (useful for tests).
    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        let store = Self { conn, path: None };
        store.configure_and_migrate()?;
        Ok(store)
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    fn configure_and_migrate(&self) -> Result<()> {
        self.conn.busy_timeout(std::time::Duration::from_secs(5))?;
        if self.path.is_some() {
            let _ = self.conn.pragma_update(None, "journal_mode", "WAL");
        }
        self.conn.pragma_update(None, "secure_delete", "ON")?;
        let current_version: u32 = self
            .conn
            .pragma_query_value(None, "user_version", |row| row.get(0))?;
        if current_version < SCHEMA_VERSION {
            self.conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS runs (
                    id                      INTEGER PRIMARY KEY AUTOINCREMENT,
                    recorded_at_ms          INTEGER NOT NULL,
                    source                  TEXT    NOT NULL,
                    program                 TEXT,
                    tag                     TEXT,
                    exit_code               INTEGER NOT NULL,
                    signal                  INTEGER,
                    elapsed_ns              TEXT    NOT NULL,
                    user_cpu_ns             INTEGER,
                    system_cpu_ns           INTEGER,
                    peak_memory_bytes       INTEGER,
                    average_cpu_percent     REAL,
                    io_source               TEXT,
                    read_bytes              INTEGER,
                    write_bytes             INTEGER,
                    io_elapsed_ns           TEXT,
                    sample_count            INTEGER NOT NULL DEFAULT 0,
                    files_mode              TEXT,
                    files_added             INTEGER,
                    files_modified          INTEGER,
                    files_deleted           INTEGER,
                    files_delta_bytes       TEXT,
                    files_scan_errors       INTEGER,
                    processes_observed      INTEGER,
                    processes_peak_conc     INTEGER,
                    processes_sampled_cpu   INTEGER,
                    processes_peak_rss_sum  INTEGER
                );
                CREATE INDEX IF NOT EXISTS idx_runs_recorded_at ON runs(recorded_at_ms DESC, id DESC);
                CREATE INDEX IF NOT EXISTS idx_runs_program     ON runs(program, recorded_at_ms DESC, id DESC);
                CREATE INDEX IF NOT EXISTS idx_runs_tag         ON runs(tag, recorded_at_ms DESC, id DESC);
                CREATE INDEX IF NOT EXISTS idx_runs_exit_code   ON runs(exit_code);",
            )?;
            self.conn.execute_batch(tracking::SCHEMA)?;
            self.conn
                .pragma_update(None, "user_version", SCHEMA_VERSION)?;
        }
        Ok(())
    }

    /// Persist one run's summary metrics and return its assigned row ID.
    pub fn record(&self, report: &Report, opts: &RecordOptions) -> Result<i64> {
        let recorded_at_ms = opts.recorded_at_ms.unwrap_or_else(now_ms);
        let source = opts.source.unwrap_or(RunSource::Command).as_str();
        let program = if opts.private {
            None
        } else {
            opts.program
                .as_deref()
                .and_then(|s| sanitize_program(OsStr::new(s)))
        };
        let tag = opts.tag.as_deref().and_then(sanitize_tag);

        let files = report.files.as_ref();
        let processes = report.processes.as_ref();

        let params: Vec<Value> = vec![
            Value::Integer(recorded_at_ms),
            Value::Text(source.to_string()),
            opt_text(program),
            opt_text(tag),
            Value::Integer(i64::from(report.exit_code)),
            opt_i32(report.signal),
            Value::Text(report.elapsed_ns.to_string()),
            opt_u64(report.usage.user_cpu_ns),
            opt_u64(report.usage.system_cpu_ns),
            opt_u64(report.usage.peak_memory_bytes),
            opt_f64(report.resources.average_cpu_percent),
            opt_text(report.resources.io_source.map(str::to_string)),
            opt_u64(report.resources.read_bytes),
            opt_u64(report.resources.write_bytes),
            opt_text(report.resources.io_elapsed_ns.map(|v| v.to_string())),
            Value::Integer(report.resources.samples.len() as i64),
            opt_text(files.map(|f| f.mode.to_string())),
            opt_usize(files.map(|f| f.added)),
            opt_usize(files.map(|f| f.modified)),
            opt_usize(files.map(|f| f.deleted)),
            opt_text(files.map(|f| f.delta_bytes.to_string())),
            opt_usize(files.map(|f| f.scan_errors)),
            opt_usize(processes.map(|p| p.spans.len())),
            opt_usize(processes.and_then(|p| p.peak_concurrent)),
            opt_u64(processes.and_then(|p| p.sampled_cpu_ns)),
            opt_u64(processes.and_then(|p| p.peak_rss_sum_bytes)),
        ];

        self.conn.execute(
            "INSERT INTO runs (
                recorded_at_ms, source, program, tag, exit_code, signal,
                elapsed_ns, user_cpu_ns, system_cpu_ns, peak_memory_bytes,
                average_cpu_percent, io_source, read_bytes, write_bytes, io_elapsed_ns,
                sample_count,
                files_mode, files_added, files_modified, files_deleted, files_delta_bytes, files_scan_errors,
                processes_observed, processes_peak_conc, processes_sampled_cpu, processes_peak_rss_sum
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6,
                ?7, ?8, ?9, ?10,
                ?11, ?12, ?13, ?14, ?15,
                ?16,
                ?17, ?18, ?19, ?20, ?21, ?22,
                ?23, ?24, ?25, ?26
            )",
            params_from_iter(params),
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    /// Fetch a single record by primary key ID.
    pub fn get(&self, id: i64) -> Result<Option<HistoryRecord>> {
        self.conn
            .query_row(
                &format!("SELECT {SELECT_COLUMNS} FROM runs WHERE id = ?1"),
                [id],
                row_to_record,
            )
            .optional()?
            .transpose()
    }

    /// Resolve a `RunRef` against the optional query filters.
    pub fn resolve_ref(&self, r: RunRef, query: &HistoryQuery) -> Result<HistoryRecord> {
        match r {
            RunRef::Id(id) => self.get(id)?.ok_or(HistoryError::NotFound(id)),
            RunRef::Latest => {
                let mut q = query.clone();
                q.limit = Some(1);
                self.query(&q)?.into_iter().next().ok_or_else(|| {
                    HistoryError::InvalidQuery("no matching latest run found".into())
                })
            }
            RunRef::Previous => {
                let mut q = query.clone();
                q.limit = Some(2);
                let mut rows = self.query(&q)?;
                if rows.len() < 2 {
                    return Err(HistoryError::InvalidQuery(
                        "need at least two matching runs to resolve 'prev'".into(),
                    ));
                }
                Ok(rows.remove(1))
            }
        }
    }

    /// Query matching runs ordered newest first.
    pub fn query(&self, query: &HistoryQuery) -> Result<Vec<HistoryRecord>> {
        let (where_sql, mut params) = build_where(query);
        let mut sql = format!(
            "SELECT {SELECT_COLUMNS} FROM runs{where_sql} ORDER BY recorded_at_ms DESC, id DESC"
        );
        if let Some(limit) = query.limit {
            params.push(Value::Integer(limit.min(i64::MAX as usize) as i64));
            sql.push_str(&format!(" LIMIT ?{}", params.len()));
        }
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params_from_iter(params), row_to_record)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row??);
        }
        Ok(out)
    }

    /// Compare two recorded runs (`target - baseline`).
    pub fn compare(&self, baseline_id: i64, target_id: i64) -> Result<RunComparison> {
        let baseline = self
            .get(baseline_id)?
            .ok_or(HistoryError::NotFound(baseline_id))?;
        let target = self
            .get(target_id)?
            .ok_or(HistoryError::NotFound(target_id))?;
        Ok(Self::compare_records(baseline, target))
    }

    /// Compute structured metric deltas between two records.
    pub fn compare_records(baseline: HistoryRecord, target: HistoryRecord) -> RunComparison {
        let total_cpu = |r: &HistoryRecord| -> Option<f64> {
            match (r.user_cpu_ns, r.system_cpu_ns) {
                (Some(u), Some(s)) => Some((u as f64) + (s as f64)),
                (Some(u), None) => Some(u as f64),
                (None, Some(s)) => Some(s as f64),
                (None, None) => None,
            }
        };
        let metrics = vec![
            MetricDelta::from_options(
                "wall_ns",
                "ns",
                Some(baseline.elapsed_ns as f64),
                Some(target.elapsed_ns as f64),
            ),
            MetricDelta::from_options(
                "cpu_total_ns",
                "ns",
                total_cpu(&baseline),
                total_cpu(&target),
            ),
            MetricDelta::from_options(
                "user_cpu_ns",
                "ns",
                baseline.user_cpu_ns.map(|v| v as f64),
                target.user_cpu_ns.map(|v| v as f64),
            ),
            MetricDelta::from_options(
                "system_cpu_ns",
                "ns",
                baseline.system_cpu_ns.map(|v| v as f64),
                target.system_cpu_ns.map(|v| v as f64),
            ),
            MetricDelta::from_options(
                "average_cpu_percent",
                "%",
                baseline.average_cpu_percent,
                target.average_cpu_percent,
            ),
            MetricDelta::from_options(
                "peak_memory_bytes",
                "bytes",
                baseline.peak_memory_bytes.map(|v| v as f64),
                target.peak_memory_bytes.map(|v| v as f64),
            ),
            MetricDelta::from_options(
                "read_bytes",
                "bytes",
                baseline.read_bytes.map(|v| v as f64),
                target.read_bytes.map(|v| v as f64),
            ),
            MetricDelta::from_options(
                "write_bytes",
                "bytes",
                baseline.write_bytes.map(|v| v as f64),
                target.write_bytes.map(|v| v as f64),
            ),
            MetricDelta::from_options(
                "files_delta_bytes",
                "bytes",
                baseline.files_delta_bytes.map(|v| v as f64),
                target.files_delta_bytes.map(|v| v as f64),
            ),
            MetricDelta::from_options(
                "processes_observed",
                "count",
                baseline.processes_observed.map(|v| v as f64),
                target.processes_observed.map(|v| v as f64),
            ),
        ];
        RunComparison {
            baseline,
            target,
            metrics,
        }
    }

    /// Compute chronological trend statistics across matching runs (oldest to newest).
    pub fn trends(&self, query: &HistoryQuery) -> Result<TrendReport> {
        let mut records = self.query(query)?;
        records.reverse();
        let succeeded = records.iter().filter(|r| r.exit_code == 0).count();
        let failed = records.len().saturating_sub(succeeded);

        let wall: Vec<Option<f64>> = records.iter().map(|r| Some(r.elapsed_ns as f64)).collect();
        let cpu: Vec<Option<f64>> = records.iter().map(|r| r.average_cpu_percent).collect();
        let rss: Vec<Option<f64>> = records
            .iter()
            .map(|r| r.peak_memory_bytes.map(|v| v as f64))
            .collect();
        let read: Vec<Option<f64>> = records
            .iter()
            .map(|r| r.read_bytes.map(|v| v as f64))
            .collect();
        let write: Vec<Option<f64>> = records
            .iter()
            .map(|r| r.write_bytes.map(|v| v as f64))
            .collect();

        let series = vec![
            compute_series("wall_ns", "ns", &wall),
            compute_series("average_cpu_percent", "%", &cpu),
            compute_series("peak_memory_bytes", "bytes", &rss),
            compute_series("read_bytes", "bytes", &read),
            compute_series("write_bytes", "bytes", &write),
        ];

        let points = records
            .into_iter()
            .map(|r| TrendPoint {
                id: r.id,
                recorded_at_ms: r.recorded_at_ms,
                exit_code: r.exit_code,
                elapsed_ns: r.elapsed_ns,
                average_cpu_percent: r.average_cpu_percent,
                peak_memory_bytes: r.peak_memory_bytes,
                read_bytes: r.read_bytes,
                write_bytes: r.write_bytes,
            })
            .collect();

        Ok(TrendReport {
            program: query.program.clone(),
            tag: query.tag.clone(),
            runs: succeeded + failed,
            succeeded,
            failed,
            series,
            points,
        })
    }

    /// Return database size, row counts, and time span statistics.
    pub fn stats(&self) -> Result<HistoryStats> {
        let (total_runs, oldest, newest, distinct_programs, distinct_tags): (
            i64,
            Option<i64>,
            Option<i64>,
            i64,
            i64,
        ) = self.conn.query_row(
            "SELECT
                COUNT(*),
                MIN(recorded_at_ms),
                MAX(recorded_at_ms),
                COUNT(DISTINCT program),
                COUNT(DISTINCT tag)
             FROM runs",
            [],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            },
        )?;
        let size_bytes = self
            .path
            .as_deref()
            .and_then(|p| fs::metadata(p).ok().map(|m| m.len()));
        let path_str = self
            .path
            .as_deref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|| ":memory:".into());
        Ok(HistoryStats {
            path: path_str,
            size_bytes,
            total_runs: total_runs.max(0) as usize,
            oldest_recorded_at_ms: oldest,
            newest_recorded_at_ms: newest,
            distinct_programs: distinct_programs.max(0) as usize,
            distinct_tags: distinct_tags.max(0) as usize,
            schema_version: self
                .conn
                .pragma_query_value(None, "user_version", |row| row.get(0))?,
        })
    }

    /// Delete records matching the retention policy (age and/or keep-last count).
    pub fn prune(&self, policy: &RetentionPolicy) -> Result<PruneResult> {
        if policy.keep_days.is_none() && policy.keep_last.is_none() {
            return Err(HistoryError::InvalidQuery(
                "specify --keep-days and/or --keep-last for --prune".into(),
            ));
        }
        let scope = HistoryQuery {
            program: policy.program.clone(),
            tag: policy.tag.clone(),
            ..HistoryQuery::default()
        };
        let (where_sql, scope_params) = build_where(&scope);
        let mut deleted: usize = 0;

        if let Some(days) = policy.keep_days {
            let cutoff_ms = now_ms()
                .saturating_sub(days.min((i64::MAX / 86_400_000) as u64) as i64 * 86_400_000);
            let mut params = scope_params.clone();
            params.push(Value::Integer(cutoff_ms));
            let sql = if where_sql.is_empty() {
                format!("DELETE FROM runs WHERE recorded_at_ms < ?{}", params.len())
            } else {
                format!(
                    "DELETE FROM runs{where_sql} AND recorded_at_ms < ?{}",
                    params.len()
                )
            };
            deleted += self.conn.execute(&sql, params_from_iter(params))?;
        }

        if let Some(keep_last) = policy.keep_last {
            let mut params = scope_params;
            params.push(Value::Integer(keep_last.min(i64::MAX as usize) as i64));
            let limit_idx = params.len();
            let sub_sql = format!(
                "SELECT id FROM runs{where_sql} ORDER BY recorded_at_ms DESC, id DESC LIMIT ?{limit_idx}"
            );
            let sql = if where_sql.is_empty() {
                format!("DELETE FROM runs WHERE id NOT IN ({sub_sql})")
            } else {
                format!("DELETE FROM runs{where_sql} AND id NOT IN ({sub_sql})")
            };
            deleted += self.conn.execute(&sql, params_from_iter(params))?;
        }

        let vacuumed = if deleted > 0 && self.path.is_some() {
            self.conn.execute_batch("VACUUM;").is_ok()
        } else {
            false
        };
        let remaining: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM runs", [], |row| row.get(0))?;
        Ok(PruneResult {
            deleted,
            remaining: remaining.max(0) as usize,
            vacuumed,
        })
    }

    /// Delete one recorded run by ID. Returns true if a row was removed.
    pub fn delete(&self, id: i64) -> Result<bool> {
        let changed = self.conn.execute("DELETE FROM runs WHERE id = ?1", [id])?;
        Ok(changed > 0)
    }

    /// Delete all recorded runs and reclaim space.
    pub fn clear(&self) -> Result<PruneResult> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("DELETE FROM tool_events", [])?;
        let deleted = tx.execute("DELETE FROM runs", [])?;
        tx.commit()?;
        let vacuumed = if self.path.is_some() {
            self.conn.execute_batch("VACUUM;").is_ok()
        } else {
            false
        };
        Ok(PruneResult {
            deleted,
            remaining: 0,
            vacuumed,
        })
    }
}

const SELECT_COLUMNS: &str = "
    id, recorded_at_ms, source, program, tag, exit_code, signal,
    elapsed_ns, user_cpu_ns, system_cpu_ns, peak_memory_bytes,
    average_cpu_percent, io_source, read_bytes, write_bytes, io_elapsed_ns,
    sample_count,
    files_mode, files_added, files_modified, files_deleted, files_delta_bytes, files_scan_errors,
    processes_observed, processes_peak_conc, processes_sampled_cpu, processes_peak_rss_sum
";

fn build_where(query: &HistoryQuery) -> (String, Vec<Value>) {
    let mut clauses = Vec::new();
    let mut params = Vec::new();
    if let Some(program) = &query.program {
        params.push(Value::Text(program.clone()));
        clauses.push(format!("program = ?{}", params.len()));
    }
    if let Some(tag) = &query.tag {
        params.push(Value::Text(tag.clone()));
        clauses.push(format!("tag = ?{}", params.len()));
    }
    if let Some(status) = query.status {
        match status {
            StatusFilter::Ok => clauses.push("exit_code = 0".into()),
            StatusFilter::Fail => clauses.push("exit_code != 0".into()),
        }
    }
    if let Some(since_ms) = query.since_ms {
        params.push(Value::Integer(since_ms));
        clauses.push(format!("recorded_at_ms >= ?{}", params.len()));
    }
    if clauses.is_empty() {
        (String::new(), params)
    } else {
        (format!(" WHERE {}", clauses.join(" AND ")), params)
    }
}

fn row_to_record(row: &Row<'_>) -> rusqlite::Result<Result<HistoryRecord>> {
    let parse_inner = || -> Result<HistoryRecord> {
        let source_str: String = row.get(2)?;
        let source = match source_str.as_str() {
            "command" => RunSource::Command,
            "watch" => RunSource::Watch,
            other => {
                return Err(HistoryError::CorruptField {
                    field: "source",
                    value: other.to_string(),
                });
            }
        };
        let elapsed_str: String = row.get(7)?;
        let elapsed_ns = elapsed_str
            .parse::<u128>()
            .map_err(|_| HistoryError::CorruptField {
                field: "elapsed_ns",
                value: elapsed_str,
            })?;
        let io_elapsed_ns = match row.get::<_, Option<String>>(15)? {
            Some(s) => Some(s.parse::<u128>().map_err(|_| HistoryError::CorruptField {
                field: "io_elapsed_ns",
                value: s,
            })?),
            None => None,
        };
        let files_delta_bytes = match row.get::<_, Option<String>>(21)? {
            Some(s) => Some(s.parse::<i128>().map_err(|_| HistoryError::CorruptField {
                field: "files_delta_bytes",
                value: s,
            })?),
            None => None,
        };
        Ok(HistoryRecord {
            id: row.get(0)?,
            recorded_at_ms: row.get(1)?,
            source,
            program: row.get(3)?,
            tag: row.get(4)?,
            exit_code: row.get::<_, i64>(5)? as i32,
            signal: row.get::<_, Option<i64>>(6)?.map(|v| v as i32),
            elapsed_ns,
            user_cpu_ns: row.get::<_, Option<i64>>(8)?.map(|v| v.max(0) as u64),
            system_cpu_ns: row.get::<_, Option<i64>>(9)?.map(|v| v.max(0) as u64),
            peak_memory_bytes: row.get::<_, Option<i64>>(10)?.map(|v| v.max(0) as u64),
            average_cpu_percent: row.get(11)?,
            io_source: row.get(12)?,
            read_bytes: row.get::<_, Option<i64>>(13)?.map(|v| v.max(0) as u64),
            write_bytes: row.get::<_, Option<i64>>(14)?.map(|v| v.max(0) as u64),
            io_elapsed_ns,
            sample_count: row.get::<_, i64>(16)?.max(0) as usize,
            files_mode: row.get(17)?,
            files_added: row.get::<_, Option<i64>>(18)?.map(|v| v.max(0) as usize),
            files_modified: row.get::<_, Option<i64>>(19)?.map(|v| v.max(0) as usize),
            files_deleted: row.get::<_, Option<i64>>(20)?.map(|v| v.max(0) as usize),
            files_delta_bytes,
            files_scan_errors: row.get::<_, Option<i64>>(22)?.map(|v| v.max(0) as usize),
            processes_observed: row.get::<_, Option<i64>>(23)?.map(|v| v.max(0) as usize),
            processes_peak_concurrent: row.get::<_, Option<i64>>(24)?.map(|v| v.max(0) as usize),
            processes_sampled_cpu_ns: row.get::<_, Option<i64>>(25)?.map(|v| v.max(0) as u64),
            processes_peak_rss_sum_bytes: row.get::<_, Option<i64>>(26)?.map(|v| v.max(0) as u64),
        })
    };
    Ok(parse_inner())
}

fn compute_series(name: &'static str, unit: &'static str, values: &[Option<f64>]) -> SeriesStats {
    let mut present: Vec<f64> = values
        .iter()
        .flatten()
        .copied()
        .filter(|v| v.is_finite())
        .collect();
    let count = present.len();
    let missing = values.len().saturating_sub(count);
    let first = values.iter().flatten().copied().find(|v| v.is_finite());
    let latest = values
        .iter()
        .rev()
        .flatten()
        .copied()
        .find(|v| v.is_finite());
    let delta_percent = match (first, latest) {
        (Some(f), Some(l)) if f.abs() > 0.0 => Some(((l - f) / f) * 100.0),
        _ => None,
    };
    if present.is_empty() {
        return SeriesStats {
            name,
            unit,
            count: 0,
            missing,
            min: None,
            median: None,
            mean: None,
            max: None,
            first: None,
            latest: None,
            delta_percent: None,
        };
    }
    present.sort_by(f64::total_cmp);
    let min = Some(present[0]);
    let max = Some(present[present.len() - 1]);
    let mean = Some(present.iter().sum::<f64>() / present.len() as f64);
    let mid = present.len() / 2;
    let median = Some(if present.len() % 2 == 1 {
        present[mid]
    } else {
        (present[mid - 1] + present[mid]) / 2.0
    });
    SeriesStats {
        name,
        unit,
        count,
        missing,
        min,
        median,
        mean,
        max,
        first,
        latest,
        delta_percent,
    }
}

fn opt_text(v: Option<String>) -> Value {
    v.map_or(Value::Null, Value::Text)
}

fn opt_i32(v: Option<i32>) -> Value {
    v.map_or(Value::Null, |n| Value::Integer(i64::from(n)))
}

fn opt_u64(v: Option<u64>) -> Value {
    v.map_or(Value::Null, |n| {
        Value::Integer(n.min(i64::MAX as u64) as i64)
    })
}

fn opt_usize(v: Option<usize>) -> Value {
    v.map_or(Value::Null, |n| {
        Value::Integer(n.min(i64::MAX as usize) as i64)
    })
}

fn opt_f64(v: Option<f64>) -> Value {
    match v {
        Some(f) if f.is_finite() => Value::Real(f),
        _ => Value::Null,
    }
}

#[cfg(unix)]
fn restrict_file_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_file_permissions(_path: &Path) {}

#[cfg(unix)]
fn restrict_dir_permissions(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
}

#[cfg(not(unix))]
fn restrict_dir_permissions(_path: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;
    use whatdid_core::{FileImpact, Resources, Timeline, Usage};

    fn sample_report(
        elapsed_ns: u128,
        exit_code: i32,
        rss: Option<u64>,
        cpu: Option<f64>,
    ) -> Report {
        Report {
            exit_code,
            signal: None,
            elapsed_ns,
            usage: Usage {
                user_cpu_ns: Some(1_000_000),
                system_cpu_ns: Some(500_000),
                peak_memory_bytes: rss,
            },
            resources: Resources {
                average_cpu_percent: cpu,
                io_source: Some("test"),
                read_bytes: Some(1024),
                write_bytes: Some(4096),
                io_elapsed_ns: Some(elapsed_ns),
                samples: Vec::new(),
            },
            files: Some(FileImpact {
                root: "/secret/project/path".into(),
                mode: "diff",
                gitignore: true,
                exclusions: 0,
                added: 2,
                modified: 1,
                deleted: 0,
                delta_bytes: 128,
                scan_errors: 0,
                dropped_events: None,
                changes: Vec::new(),
            }),
            processes: Some(Timeline {
                spans: Vec::new(),
                scans: 3,
                incomplete_scans: 0,
                truncated: false,
                peak_concurrent: Some(2),
                sampled_cpu_ns: Some(900_000),
                peak_rss_sum_bytes: Some(2048),
                read_bytes: None,
                write_bytes: None,
                longest_child_ids: Vec::new(),
            }),
        }
    }

    #[test]
    fn record_query_and_privacy_isolation() {
        let store = HistoryStore::open_in_memory().unwrap();
        let report = sample_report(100_000_000, 0, Some(2_097_152), Some(50.0));
        let id = store
            .record(
                &report,
                &RecordOptions {
                    program: Some("/usr/local/bin/cargo".into()),
                    tag: Some("build\n\x1b[31m".into()),
                    recorded_at_ms: Some(1_700_000_000_000),
                    ..Default::default()
                },
            )
            .unwrap();
        let rec = store.get(id).unwrap().unwrap();
        assert_eq!(
            rec.program.as_deref(),
            Some("/usr/local/bin/cargo".rsplit('/').next().unwrap())
        );
        // tag strips control chars
        assert_eq!(rec.tag.as_deref(), Some("build[31m"));
        assert_eq!(rec.files_added, Some(2));
        assert_eq!(rec.files_delta_bytes, Some(128));
        assert_eq!(rec.processes_peak_concurrent, Some(2));

        // Private mode omits program basename entirely
        let priv_id = store
            .record(
                &report,
                &RecordOptions {
                    program: Some("secret-tool".into()),
                    private: true,
                    recorded_at_ms: Some(1_700_000_001_000),
                    ..Default::default()
                },
            )
            .unwrap();
        assert_eq!(store.get(priv_id).unwrap().unwrap().program, None);

        // Verify raw SQLite bytes never contain the secret file root path
        let raw_root_count: i64 = store
            .conn
            .query_row(
                "SELECT COUNT(*) FROM runs WHERE files_mode LIKE '%secret%' OR tag LIKE '%secret%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(raw_root_count, 0);
    }

    #[test]
    fn sanitize_program_strips_paths_and_controls() {
        assert_eq!(
            sanitize_program(OsStr::new("/usr/bin/cargo")).as_deref(),
            Some("cargo")
        );
        assert_eq!(
            sanitize_program(OsStr::new("C:\\Program Files\\Tool\\app.exe")).as_deref(),
            Some("app.exe")
        );
        assert_eq!(sanitize_program(OsStr::new("  \n\t ")), None);
    }

    #[test]
    fn compare_handles_deltas_and_missing_metrics() {
        let store = HistoryStore::open_in_memory().unwrap();
        let a = store
            .record(
                &sample_report(100_000_000, 0, Some(1000), None),
                &RecordOptions {
                    program: Some("cargo".into()),
                    recorded_at_ms: Some(1000),
                    ..Default::default()
                },
            )
            .unwrap();
        let b = store
            .record(
                &sample_report(150_000_000, 1, Some(2000), Some(80.0)),
                &RecordOptions {
                    program: Some("cargo".into()),
                    recorded_at_ms: Some(2000),
                    ..Default::default()
                },
            )
            .unwrap();
        let cmp = store.compare(a, b).unwrap();
        let wall = cmp.metrics.iter().find(|m| m.name == "wall_ns").unwrap();
        assert_eq!(wall.delta, Some(50_000_000.0));
        assert!((wall.percent_change.unwrap() - 50.0).abs() < 1e-6);

        let cpu = cmp
            .metrics
            .iter()
            .find(|m| m.name == "average_cpu_percent")
            .unwrap();
        assert_eq!(cpu.baseline, None);
        assert_eq!(cpu.delta, None);
        assert_eq!(cpu.percent_change, None);
    }

    #[test]
    fn trends_computes_stats_chronologically() {
        let store = HistoryStore::open_in_memory().unwrap();
        for (i, ms) in [100u128, 200, 300, 400].iter().enumerate() {
            store
                .record(
                    &sample_report(
                        *ms * 1_000_000,
                        if i == 2 { 1 } else { 0 },
                        Some((i as u64 + 1) * 1024),
                        Some(20.0 * (i + 1) as f64),
                    ),
                    &RecordOptions {
                        program: Some("cargo".into()),
                        tag: Some("ci".into()),
                        recorded_at_ms: Some(10_000 + i as i64 * 1_000),
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        let trends = store
            .trends(&HistoryQuery {
                program: Some("cargo".into()),
                tag: Some("ci".into()),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(trends.runs, 4);
        assert_eq!(trends.succeeded, 3);
        assert_eq!(trends.failed, 1);
        let wall = trends.series.iter().find(|s| s.name == "wall_ns").unwrap();
        assert_eq!(wall.min, Some(100_000_000.0));
        assert_eq!(wall.median, Some(250_000_000.0));
        assert_eq!(wall.mean, Some(250_000_000.0));
        assert_eq!(wall.max, Some(400_000_000.0));
        assert!((wall.delta_percent.unwrap() - 300.0).abs() < 1e-6);
    }

    #[test]
    fn retention_prune_and_clear() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("nested").join("history.db");
        let store = HistoryStore::open(&db_path).unwrap();
        let now = now_ms();
        let day = 86_400_000i64;
        for age_days in [40, 20, 5, 1] {
            store
                .record(
                    &sample_report(10_000_000, 0, Some(1024), Some(10.0)),
                    &RecordOptions {
                        program: Some("git".into()),
                        recorded_at_ms: Some(now - age_days * day),
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        let pruned_age = store
            .prune(&RetentionPolicy {
                keep_days: Some(30),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(pruned_age.deleted, 1);
        assert_eq!(pruned_age.remaining, 3);

        let pruned_count = store
            .prune(&RetentionPolicy {
                keep_last: Some(2),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(pruned_count.deleted, 1);
        assert_eq!(pruned_count.remaining, 2);

        let stats = store.stats().unwrap();
        assert_eq!(stats.total_runs, 2);
        assert_eq!(stats.schema_version, SCHEMA_VERSION);
        assert!(stats.size_bytes.unwrap_or(0) > 0);

        let cleared = store.clear().unwrap();
        assert_eq!(cleared.deleted, 2);
        assert_eq!(cleared.remaining, 0);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&db_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    #[test]
    fn parse_since_and_compare_specs() {
        let ref_ms = 1_700_000_000_000i64;
        assert_eq!(parse_since("30s", ref_ms).unwrap(), ref_ms - 30_000);
        assert_eq!(parse_since("2h", ref_ms).unwrap(), ref_ms - 7_200_000);
        assert_eq!(parse_since("7d", ref_ms).unwrap(), ref_ms - 7 * 86_400_000);
        assert_eq!(
            parse_since("2026-01-01", ref_ms).unwrap(),
            1_767_225_600_000
        );
        assert!(parse_since("bad", ref_ms).is_err());
        assert!(parse_since("2026-02-30", ref_ms).is_err());

        assert_eq!(
            parse_compare_spec("10..15").unwrap(),
            (RunRef::Id(10), RunRef::Id(15))
        );
        assert_eq!(
            parse_compare_spec("prev..latest").unwrap(),
            (RunRef::Previous, RunRef::Latest)
        );
        assert_eq!(
            parse_compare_spec("#42").unwrap(),
            (RunRef::Id(42), RunRef::Latest)
        );
        assert!(parse_compare_spec("0..1").is_err());
    }

    #[test]
    fn query_filters_by_status_program_tag_and_since() {
        let store = HistoryStore::open_in_memory().unwrap();
        store
            .record(
                &sample_report(10_000_000, 0, Some(100), Some(10.0)),
                &RecordOptions {
                    program: Some("cargo".into()),
                    tag: Some("alpha".into()),
                    recorded_at_ms: Some(1_000),
                    ..Default::default()
                },
            )
            .unwrap();
        store
            .record(
                &sample_report(20_000_000, 2, Some(200), Some(20.0)),
                &RecordOptions {
                    program: Some("cargo".into()),
                    tag: Some("beta".into()),
                    recorded_at_ms: Some(2_000),
                    ..Default::default()
                },
            )
            .unwrap();
        store
            .record(
                &sample_report(30_000_000, 0, Some(300), Some(30.0)),
                &RecordOptions {
                    program: Some("npm".into()),
                    tag: Some("alpha".into()),
                    recorded_at_ms: Some(3_000),
                    ..Default::default()
                },
            )
            .unwrap();

        let only_fail = store
            .query(&HistoryQuery {
                status: Some(StatusFilter::Fail),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(only_fail.len(), 1);
        assert_eq!(only_fail[0].exit_code, 2);

        let since = store
            .query(&HistoryQuery {
                since_ms: Some(2_500),
                ..Default::default()
            })
            .unwrap();
        assert_eq!(since.len(), 1);
        assert_eq!(since[0].program.as_deref(), Some("npm"));

        assert!(store.delete(only_fail[0].id).unwrap());
        assert!(!store.delete(only_fail[0].id).unwrap());
    }
}
