pub mod bench;
pub mod history;
pub mod session;

use serde::Serialize;

#[derive(Default, Debug, Clone, Copy)]
pub struct Counters {
    pub cpu_ns: Option<u64>,
    pub rss_bytes: Option<u64>,
    pub read_bytes: Option<u64>,
    pub write_bytes: Option<u64>,
}

#[derive(Debug, Serialize, Clone, Copy)]
pub struct Sample {
    pub elapsed_ns: u128,
    pub cpu_percent: Option<f64>,
    pub rss_bytes: Option<u64>,
    pub read_bytes: Option<u64>,
    pub write_bytes: Option<u64>,
}

#[derive(Debug, Serialize, Default)]
pub struct Resources {
    pub average_cpu_percent: Option<f64>,
    pub io_source: Option<&'static str>,
    pub read_bytes: Option<u64>,
    pub write_bytes: Option<u64>,
    pub io_elapsed_ns: Option<u128>,
    pub samples: Vec<Sample>,
}

#[derive(Default, Serialize, Debug)]
pub struct Usage {
    pub user_cpu_ns: Option<u64>,
    pub system_cpu_ns: Option<u64>,
    pub peak_memory_bytes: Option<u64>,
}

#[derive(Serialize, Debug)]
pub struct Report {
    pub exit_code: i32,
    pub signal: Option<i32>,
    pub elapsed_ns: u128,
    #[serde(flatten)]
    pub usage: Usage,
    pub resources: Resources,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<FileImpact>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub processes: Option<Timeline>,
}

/// A parent-first scan. The platform birth token is only meaningful on this host.
#[derive(Default)]
pub struct ProcessScan {
    pub readings: Vec<ProcessReading>,
    pub incomplete: bool,
    pub truncated: bool,
}

pub const PROCESS_LIMIT: usize = 4096;

pub struct ProcessReading {
    pub pid: u32,
    pub parent: u32,
    pub birth: u64,
    pub name: String,
    pub counters: Counters,
}

#[derive(Debug, Serialize)]
pub struct ProcessSpan {
    pub id: usize,
    pub parent_id: Option<usize>,
    pub pid: u32,
    pub name: String,
    pub first_seen_ns: u128,
    pub last_seen_ns: u128,
    pub missing_by_ns: Option<u128>,
    pub span_ns: u128,
    pub cpu_ns: Option<u64>,
    pub peak_rss_bytes: Option<u64>,
    pub read_bytes: Option<u64>,
    pub write_bytes: Option<u64>,
}

#[derive(Debug, Serialize, Default)]
pub struct Timeline {
    pub spans: Vec<ProcessSpan>,
    pub scans: usize,
    pub incomplete_scans: usize,
    pub truncated: bool,
    pub peak_concurrent: Option<usize>,
    pub sampled_cpu_ns: Option<u64>,
    pub peak_rss_sum_bytes: Option<u64>,
    pub read_bytes: Option<u64>,
    pub write_bytes: Option<u64>,
    pub longest_child_ids: Vec<usize>,
}

#[derive(Debug, Serialize, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
}

#[derive(Debug, Serialize)]
pub struct FileChange {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path_bytes_hex: Option<String>,
    pub kind: ChangeKind,
    pub before_bytes: Option<u64>,
    pub after_bytes: Option<u64>,
    pub delta_bytes: i128,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub diff_omitted: Option<&'static str>,
}

#[derive(Debug, Serialize, Default)]
pub struct FileImpact {
    pub root: String,
    pub mode: &'static str,
    pub gitignore: bool,
    pub exclusions: usize,
    pub added: usize,
    pub modified: usize,
    pub deleted: usize,
    pub delta_bytes: i128,
    pub scan_errors: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dropped_events: Option<usize>,
    pub changes: Vec<FileChange>,
}

pub const EVENT_LIMIT: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileEventKind {
    Created,
    Modified,
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileEvent {
    pub path_bytes_hex: Option<String>,
    pub elapsed_ns: u128,
    pub path: String,
    pub kind: FileEventKind,
    pub bytes: Option<u64>,
    pub delta_bytes: i128,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveTab {
    Overview,
    Processes,
    Files,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LiveView {
    pub tab: LiveTab,
    pub scroll: usize,
    pub paused: bool,
    pub ascii: bool,
    pub color: bool,
}

impl Default for LiveView {
    fn default() -> Self {
        Self {
            tab: LiveTab::Overview,
            scroll: 0,
            paused: false,
            ascii: false,
            color: true,
        }
    }
}

pub struct LiveSnapshot<'a> {
    pub mode_label: &'a str,
    pub target_label: &'a str,
    pub elapsed_ns: u128,
    pub active: bool,
    pub status_text: &'a str,
    pub resources: &'a Resources,
    pub peak_rss_bytes: Option<u64>,
    pub timeline: Option<&'a Timeline>,
    pub events: &'a [FileEvent],
    pub events_dropped: usize,
    pub event_scan_errors: usize,
    pub file_watch_root: Option<&'a str>,
}
