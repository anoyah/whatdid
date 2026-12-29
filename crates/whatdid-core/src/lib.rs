use serde::Serialize;

#[derive(Default, Debug, Clone, Copy)]
pub struct Counters {
    pub cpu_ns: Option<u64>,
    pub rss_bytes: Option<u64>,
    pub read_bytes: Option<u64>,
    pub write_bytes: Option<u64>,
}

#[derive(Debug, Serialize)]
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
    pub changes: Vec<FileChange>,
}
