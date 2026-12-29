pub mod git;
pub mod language;

use std::collections::BTreeMap;
use std::path::Path;
use whatdid_core::FileImpact;
use whatdid_core::session::{FileLineChange, LanguageStat, SessionSummary};

#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    #[error("git is not available in PATH")]
    GitUnavailable,
    #[error("not inside a git repository")]
    NotGitRepo,
    #[error("git failed: {0}")]
    GitFailed(String),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

/// Build an AI-ready session summary from a directory's read-only Git state.
pub fn summarize_git(root: &Path) -> Result<SessionSummary, SessionError> {
    let git = git::analyze(root)?;
    let mut lines_added = 0usize;
    let mut lines_removed = 0usize;
    let mut files = Vec::with_capacity(git.files.len());

    for f in &git.files {
        if let Some(a) = f.lines_added {
            lines_added += a;
        }
        if let Some(r) = f.lines_removed {
            lines_removed += r;
        }
        files.push(FileLineChange {
            path: f.path.clone(),
            language: f.language,
            lines_added: f.lines_added,
            lines_removed: f.lines_removed,
            binary: f.binary,
            source: "git",
        });
    }

    let languages = build_language_breakdown(&files);
    let note = if git.truncated {
        Some(format!(
            "Truncated to the first {} changed files.",
            git::MAX_GIT_FILES
        ))
    } else if !git.dirty {
        Some("Working tree is clean.".into())
    } else {
        None
    };

    Ok(SessionSummary {
        root: git.root.clone(),
        source: "git",
        files_changed: files.len(),
        lines_added,
        lines_removed,
        languages,
        files,
        git: Some(git),
        note,
    })
}

/// Build a session summary from a command's `FileImpact` snapshot.
/// Line counts are populated when unified diff text is available (`--diff`).
pub fn summarize_file_impact(impact: &FileImpact) -> SessionSummary {
    let mut lines_added = 0usize;
    let mut lines_removed = 0usize;
    let mut has_diff_counts = false;
    let mut files = Vec::with_capacity(impact.changes.len());

    for change in &impact.changes {
        let lang = language::detect(&change.path);
        let (added, removed, binary) = if let Some(diff) = &change.diff {
            has_diff_counts = true;
            let (a, r) = count_unified_diff_lines(diff);
            (Some(a), Some(r), false)
        } else {
            let is_bin = change
                .diff_omitted
                .is_some_and(|reason| reason.contains("binary") || reason.contains("utf"));
            (None, None, is_bin)
        };
        if let Some(a) = added {
            lines_added += a;
        }
        if let Some(r) = removed {
            lines_removed += r;
        }
        files.push(FileLineChange {
            path: change.path.clone(),
            language: lang,
            lines_added: added,
            lines_removed: removed,
            binary,
            source: impact.mode,
        });
    }

    let languages = build_language_breakdown(&files);
    let note = if !has_diff_counts && !files.is_empty() {
        Some("Line counts require --diff mode; metadata/hash modes report file counts only.".into())
    } else {
        None
    };

    SessionSummary {
        root: impact.root.clone(),
        source: "snapshot",
        files_changed: files.len(),
        lines_added,
        lines_removed,
        languages,
        files,
        git: None,
        note,
    }
}

/// Count added and removed content lines inside a unified diff string.
pub fn count_unified_diff_lines(diff: &str) -> (usize, usize) {
    let mut added = 0usize;
    let mut removed = 0usize;
    for line in diff.lines() {
        if line.starts_with("+++ ") || line.starts_with("--- ") || line.starts_with("@@") {
            continue;
        }
        if line.starts_with('+') {
            added += 1;
        } else if line.starts_with('-') {
            removed += 1;
        }
    }
    (added, removed)
}

/// Aggregate file and line deltas by language, sorted by churn descending then name.
pub fn build_language_breakdown(files: &[FileLineChange]) -> Vec<LanguageStat> {
    let mut by_lang: BTreeMap<&'static str, (usize, usize, usize)> = BTreeMap::new();
    for f in files {
        let entry = by_lang.entry(f.language).or_insert((0, 0, 0));
        entry.0 += 1;
        entry.1 += f.lines_added.unwrap_or(0);
        entry.2 += f.lines_removed.unwrap_or(0);
    }
    let mut stats: Vec<LanguageStat> = by_lang
        .into_iter()
        .map(
            |(language, (files, lines_added, lines_removed))| LanguageStat {
                language,
                files,
                lines_added,
                lines_removed,
            },
        )
        .collect();
    stats.sort_by(|a, b| {
        let churn_a = a.lines_added + a.lines_removed;
        let churn_b = b.lines_added + b.lines_removed;
        churn_b
            .cmp(&churn_a)
            .then_with(|| b.files.cmp(&a.files))
            .then_with(|| a.language.cmp(b.language))
    });
    stats
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::process::Command;
    use whatdid_core::{ChangeKind, FileChange};

    #[test]
    fn language_detection_covers_common_files() {
        assert_eq!(language::detect("crates/foo/src/lib.rs"), "Rust");
        assert_eq!(language::detect("web/App.tsx"), "TSX");
        assert_eq!(language::detect("Dockerfile"), "Docker");
        assert_eq!(language::detect("Makefile"), "Make");
        assert_eq!(language::detect("docs/README.md"), "Markdown");
        assert_eq!(language::detect("unknown.xyz"), "Other");
    }

    #[test]
    fn unified_diff_line_counter_ignores_headers() {
        let diff = "--- a/foo.rs\n+++ b/foo.rs\n@@ -1,3 +1,4 @@\n ctx\n-old\n+new1\n+new2\n";
        assert_eq!(count_unified_diff_lines(diff), (2, 1));
    }

    #[test]
    fn snapshot_summary_aggregates_languages() {
        let impact = FileImpact {
            root: ".".into(),
            mode: "diff",
            gitignore: true,
            exclusions: 0,
            added: 1,
            modified: 1,
            deleted: 0,
            delta_bytes: 20,
            scan_errors: 0,
            dropped_events: None,
            changes: vec![
                FileChange {
                    path: "src/main.rs".into(),
                    path_bytes_hex: None,
                    kind: ChangeKind::Modified,
                    before_bytes: Some(10),
                    after_bytes: Some(20),
                    delta_bytes: 10,
                    before_hash: None,
                    after_hash: None,
                    diff: Some("@@ -1 +1,2 @@\n-old\n+new\n+more\n".into()),
                    diff_omitted: None,
                },
                FileChange {
                    path: "README.md".into(),
                    path_bytes_hex: None,
                    kind: ChangeKind::Added,
                    before_bytes: None,
                    after_bytes: Some(10),
                    delta_bytes: 10,
                    before_hash: None,
                    after_hash: None,
                    diff: Some("@@ -0,0 +1,2 @@\n+# Hi\n+Body\n".into()),
                    diff_omitted: None,
                },
            ],
        };
        let summary = summarize_file_impact(&impact);
        assert_eq!(summary.files_changed, 2);
        assert_eq!(summary.lines_added, 4);
        assert_eq!(summary.lines_removed, 1);
        assert_eq!(summary.languages.len(), 2);
        assert_eq!(summary.languages[0].language, "Rust");
    }

    #[test]
    fn git_summary_reports_branch_status_and_line_changes() {
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let git_ok = |args: &[&str]| {
            let status = Command::new("git")
                .arg("-C")
                .arg(root)
                .args(args)
                .status()
                .unwrap();
            assert!(status.success(), "git {args:?} failed");
        };
        git_ok(&["init", "-b", "main"]);
        git_ok(&["config", "user.email", "test@example.com"]);
        git_ok(&["config", "user.name", "Test"]);
        fs::write(root.join("lib.rs"), "fn a() {}\nfn b() {}\n").unwrap();
        git_ok(&["add", "lib.rs"]);
        git_ok(&["commit", "-m", "init"]);

        // Modify tracked file and add an untracked file
        fs::write(root.join("lib.rs"), "fn a() {}\nfn c() {}\nfn d() {}\n").unwrap();
        fs::write(root.join("notes.md"), "# Notes\nLine 2\n").unwrap();

        let summary = summarize_git(root).unwrap();
        let g = summary.git.as_ref().unwrap();
        assert_eq!(g.branch.as_deref(), Some("main"));
        assert!(g.head_short.is_some());
        assert!(g.dirty);
        assert_eq!(g.unstaged_count, 1);
        assert_eq!(g.untracked_count, 1);
        assert_eq!(summary.files_changed, 2);
        assert_eq!(summary.lines_added, 4);
        assert_eq!(summary.lines_removed, 1);
        assert_eq!(summary.languages[0].language, "Rust");
        assert_eq!(summary.languages[1].language, "Markdown");
    }

    #[test]
    fn non_git_dir_returns_not_git_repo() {
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            summarize_git(dir.path()),
            Err(SessionError::NotGitRepo)
        ));
    }
}
