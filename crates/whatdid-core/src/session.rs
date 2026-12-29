use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GitFileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
    Untracked,
    Conflict,
    Other,
}

#[derive(Debug, Clone, Serialize)]
pub struct GitFileStat {
    pub path: String,
    pub status: GitFileStatus,
    pub staged: bool,
    pub unstaged: bool,
    pub lines_added: Option<usize>,
    pub lines_removed: Option<usize>,
    pub binary: bool,
    pub language: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct GitAnalysis {
    pub root: String,
    pub branch: Option<String>,
    pub head_short: Option<String>,
    pub dirty: bool,
    pub staged_count: usize,
    pub unstaged_count: usize,
    pub untracked_count: usize,
    pub conflict_count: usize,
    pub files: Vec<GitFileStat>,
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LanguageStat {
    pub language: &'static str,
    pub files: usize,
    pub lines_added: usize,
    pub lines_removed: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileLineChange {
    pub path: String,
    pub language: &'static str,
    pub lines_added: Option<usize>,
    pub lines_removed: Option<usize>,
    pub binary: bool,
    pub source: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionSummary {
    pub root: String,
    pub source: &'static str,
    pub files_changed: usize,
    pub lines_added: usize,
    pub lines_removed: usize,
    pub languages: Vec<LanguageStat>,
    pub files: Vec<FileLineChange>,
    pub git: Option<GitAnalysis>,
    pub note: Option<String>,
}
