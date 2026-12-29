use std::ffi::OsStr;
#[cfg(feature = "history")]
use std::io::{self, Write};
#[cfg(not(feature = "history"))]
use std::io::{self, Write};
use std::path::Path;
#[cfg(feature = "history")]
use std::path::PathBuf;
use whatdid_core::Report;
#[cfg(feature = "history")]
use whatdid_core::history::{HistoryQuery, RecordOptions, RetentionPolicy};
use whatdid_core::history::{RunSource, StatusFilter};
#[cfg(feature = "history")]
use whatdid_history::{
    HistoryStore, default_db_path, now_ms, parse_compare_spec, parse_since, sanitize_program,
};

#[cfg_attr(not(feature = "history"), allow(dead_code))]
pub struct HistoryCliOptions<'a> {
    pub db: Option<&'a Path>,
    pub list: bool,
    pub tui: bool,
    pub show: Option<i64>,
    pub compare: Option<&'a str>,
    pub trends: bool,
    pub stats: bool,
    pub prune: bool,
    pub delete: Option<i64>,
    pub clear: bool,
    pub yes: bool,
    pub program: Option<&'a str>,
    pub tag: Option<&'a str>,
    pub status: Option<StatusFilter>,
    pub since: Option<&'a str>,
    pub limit: Option<usize>,
    pub keep_days: Option<u64>,
    pub keep_last: Option<usize>,
    pub json: bool,
    pub ascii: bool,
}

impl HistoryCliOptions<'_> {
    pub fn any_action(&self) -> bool {
        self.list
            || self.show.is_some()
            || self.compare.is_some()
            || self.trends
            || self.stats
            || self.prune
            || self.delete.is_some()
            || self.clear
    }
}

#[cfg(feature = "history")]
pub fn resolve_db_path(explicit: Option<&Path>) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        return Ok(p.to_path_buf());
    }
    default_db_path().ok_or_else(|| {
        "cannot determine default history database path; pass --history-db PATH or set WHATDID_HISTORY_DB".into()
    })
}

#[cfg_attr(not(feature = "history"), allow(dead_code))]
pub struct RecordRequest<'a> {
    pub explicit_db: Option<&'a Path>,
    pub source: RunSource,
    pub program_argv0: Option<&'a OsStr>,
    pub tag: Option<&'a str>,
    pub private: bool,
    pub keep_days: Option<u64>,
    pub keep_last: Option<usize>,
}

#[cfg(feature = "history")]
pub fn record_run(report: &Report, req: &RecordRequest<'_>) -> Result<i64, String> {
    let path = resolve_db_path(req.explicit_db)?;
    let store = HistoryStore::open(&path).map_err(|e| e.to_string())?;
    let opts = RecordOptions {
        source: Some(req.source),
        program: if req.private {
            None
        } else {
            req.program_argv0.and_then(sanitize_program)
        },
        tag: req.tag.map(str::to_string),
        private: req.private,
        recorded_at_ms: None,
    };
    let id = store.record(report, &opts).map_err(|e| e.to_string())?;
    if req.keep_days.is_some() || req.keep_last.is_some() {
        let _ = store.prune(&RetentionPolicy {
            keep_days: req.keep_days,
            keep_last: req.keep_last,
            program: None,
            tag: None,
        });
    }
    Ok(id)
}

#[cfg(not(feature = "history"))]
pub fn record_run(_report: &Report, _req: &RecordRequest<'_>) -> Result<i64, String> {
    Err("built without the 'history' feature (rebuild with default features to enable SQLite history)".into())
}

#[cfg(not(feature = "history"))]
pub fn run_action(_opts: HistoryCliOptions<'_>, _width: usize, _ascii: bool, _color: bool) -> i32 {
    let _ = writeln!(
        io::stderr(),
        "whatdid: built without the 'history' feature (rebuild with default features to enable SQLite history)"
    );
    2
}

#[cfg(feature = "history")]
pub fn run_action(opts: HistoryCliOptions<'_>, width: usize, ascii: bool, color: bool) -> i32 {
    let path = match resolve_db_path(opts.db) {
        Ok(p) => p,
        Err(e) => {
            let _ = writeln!(io::stderr(), "whatdid: {e}");
            return 2;
        }
    };
    let store = match HistoryStore::open(&path) {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(io::stderr(), "whatdid: cannot open history database: {e}");
            return 125;
        }
    };

    let build_query = |default_limit: usize| -> Result<HistoryQuery, String> {
        let since_ms = match opts.since {
            Some(spec) => Some(parse_since(spec, now_ms()).map_err(|e| e.to_string())?),
            None => None,
        };
        Ok(HistoryQuery {
            program: opts.program.map(str::to_string),
            tag: opts.tag.map(str::to_string),
            status: opts.status,
            since_ms,
            limit: Some(opts.limit.unwrap_or(default_limit)),
        })
    };

    let emit = |json_val: Result<String, String>, text: String| -> i32 {
        let out = if opts.json {
            match json_val {
                Ok(s) => writeln!(io::stdout(), "{s}"),
                Err(e) => {
                    let _ = writeln!(io::stderr(), "whatdid: cannot serialize JSON: {e}");
                    return 125;
                }
            }
        } else {
            writeln!(io::stdout(), "{text}")
        };
        if let Err(e) = out {
            let _ = writeln!(io::stderr(), "whatdid: cannot write output: {e}");
            return 125;
        }
        0
    };

    if opts.clear {
        if !opts.yes {
            let _ = writeln!(
                io::stderr(),
                "whatdid: --clear-history removes all recorded runs; pass --yes to confirm"
            );
            return 2;
        }
        return match store.clear() {
            Ok(res) => emit(
                whatdid_report::history::json_prune(&res).map_err(|e| e.to_string()),
                whatdid_report::history::prune(&res, "Cleared", width, ascii, color),
            ),
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: cannot clear history: {e}");
                125
            }
        };
    }

    if let Some(id) = opts.delete {
        return match store.delete(id) {
            Ok(true) => emit(
                whatdid_report::history::json_deleted(id).map_err(|e| e.to_string()),
                format!("Deleted run #{id}"),
            ),
            Ok(false) => {
                let _ = writeln!(io::stderr(), "whatdid: run #{id} not found");
                2
            }
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: cannot delete run #{id}: {e}");
                125
            }
        };
    }

    if opts.prune {
        let policy = RetentionPolicy {
            keep_days: opts.keep_days,
            keep_last: opts.keep_last,
            program: opts.program.map(str::to_string),
            tag: opts.tag.map(str::to_string),
        };
        return match store.prune(&policy) {
            Ok(res) => emit(
                whatdid_report::history::json_prune(&res).map_err(|e| e.to_string()),
                whatdid_report::history::prune(&res, "Pruned", width, ascii, color),
            ),
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: {e}");
                2
            }
        };
    }

    if opts.stats {
        return match store.stats() {
            Ok(s) => emit(
                whatdid_report::history::json_stats(&s).map_err(|e| e.to_string()),
                whatdid_report::history::stats(&s, width, ascii, color),
            ),
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: cannot read history stats: {e}");
                125
            }
        };
    }

    if let Some(id) = opts.show {
        return match store.get(id) {
            Ok(Some(rec)) => emit(
                whatdid_report::history::json_show(&rec).map_err(|e| e.to_string()),
                whatdid_report::history::show(&rec, width, ascii, color),
            ),
            Ok(None) => {
                let _ = writeln!(io::stderr(), "whatdid: run #{id} not found");
                2
            }
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: cannot load run #{id}: {e}");
                125
            }
        };
    }

    if let Some(spec) = opts.compare {
        let query = match build_query(2) {
            Ok(q) => q,
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: {e}");
                return 2;
            }
        };
        let (left_ref, right_ref) = match parse_compare_spec(spec) {
            Ok(pair) => pair,
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: {e}");
                return 2;
            }
        };
        let left = match store.resolve_ref(left_ref, &query) {
            Ok(r) => r,
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: {e}");
                return 2;
            }
        };
        let right = match store.resolve_ref(right_ref, &query) {
            Ok(r) => r,
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: {e}");
                return 2;
            }
        };
        let cmp = HistoryStore::compare_records(left, right);
        return emit(
            whatdid_report::history::json_compare(&cmp).map_err(|e| e.to_string()),
            whatdid_report::history::compare(&cmp, width, ascii, color),
        );
    }

    if opts.trends {
        let query = match build_query(50) {
            Ok(q) => q,
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: {e}");
                return 2;
            }
        };
        return match store.trends(&query) {
            Ok(t) => emit(
                whatdid_report::history::json_trends(&t).map_err(|e| e.to_string()),
                whatdid_report::history::trends(&t, width, ascii, color),
            ),
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: cannot compute trends: {e}");
                125
            }
        };
    }

    let query = match build_query(if opts.tui { 200 } else { 20 }) {
        Ok(q) => q,
        Err(e) => {
            let _ = writeln!(io::stderr(), "whatdid: {e}");
            return 2;
        }
    };
    if opts.tui {
        return match store.query(&query) {
            Ok(rows) => {
                let trends = store.trends(&query).ok();
                crate::history_tui::run(&rows, trends.as_ref(), opts.ascii || ascii, color)
            }
            Err(e) => {
                let _ = writeln!(io::stderr(), "whatdid: cannot query history: {e}");
                125
            }
        };
    }
    match store.query(&query) {
        Ok(rows) => emit(
            whatdid_report::history::json_list(&rows).map_err(|e| e.to_string()),
            whatdid_report::history::list(&rows, width, opts.ascii || ascii, color),
        ),
        Err(e) => {
            let _ = writeln!(io::stderr(), "whatdid: cannot query history: {e}");
            125
        }
    }
}
