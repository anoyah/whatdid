use crate::{SessionError, language};
use std::collections::BTreeMap;
use std::io;
use std::path::Path;
use std::process::Command;
use whatdid_core::session::{GitAnalysis, GitFileStat, GitFileStatus};

pub const MAX_GIT_FILES: usize = 1024;

/// Inspect a Git repository read-only without mutating the index or invoking a shell.
pub fn analyze(root: &Path) -> Result<GitAnalysis, SessionError> {
    let repo_root = run_git(root, &["rev-parse", "--show-toplevel"])?;
    let repo_root = repo_root.trim().to_string();
    if repo_root.is_empty() {
        return Err(SessionError::NotGitRepo);
    }

    let branch = run_git(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let head_short = run_git(root, &["rev-parse", "--short", "HEAD"])
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let status_raw = run_git_bytes(
        root,
        &[
            "--no-optional-locks",
            "status",
            "--porcelain=v1",
            "-z",
            "-uall",
        ],
    )?;

    let staged_stats = parse_numstat(
        &run_git_bytes(
            root,
            &["--no-optional-locks", "diff", "--cached", "--numstat", "-z"],
        )
        .unwrap_or_default(),
    );
    let unstaged_stats = parse_numstat(
        &run_git_bytes(root, &["--no-optional-locks", "diff", "--numstat", "-z"])
            .unwrap_or_default(),
    );

    let entries = parse_porcelain_z(&status_raw);
    let mut staged_count = 0usize;
    let mut unstaged_count = 0usize;
    let mut untracked_count = 0usize;
    let mut conflict_count = 0usize;
    let mut truncated = false;
    let mut files = Vec::new();

    for entry in entries {
        if entry.staged {
            staged_count += 1;
        }
        if entry.unstaged {
            unstaged_count += 1;
        }
        if entry.status == GitFileStatus::Untracked {
            untracked_count += 1;
        }
        if entry.status == GitFileStatus::Conflict {
            conflict_count += 1;
        }

        if files.len() >= MAX_GIT_FILES {
            truncated = true;
            continue;
        }

        let mut added = 0usize;
        let mut removed = 0usize;
        let mut has_numstat = false;
        let mut binary = false;

        for map in [&staged_stats, &unstaged_stats] {
            if let Some(ns) = map.get(&entry.path) {
                has_numstat = true;
                if ns.binary {
                    binary = true;
                } else {
                    added += ns.added;
                    removed += ns.removed;
                }
            }
        }

        let (lines_added, lines_removed) = if binary {
            (None, None)
        } else if has_numstat {
            (Some(added), Some(removed))
        } else if entry.status == GitFileStatus::Untracked {
            // Bounded line count for small untracked text files inside the repo root.
            let full = Path::new(&repo_root).join(&entry.path);
            count_untracked_lines(&full)
        } else {
            (None, None)
        };

        files.push(GitFileStat {
            language: language::detect(&entry.path),
            path: entry.path,
            status: entry.status,
            staged: entry.staged,
            unstaged: entry.unstaged,
            lines_added,
            lines_removed,
            binary,
        });
    }

    let dirty = staged_count > 0 || unstaged_count > 0 || untracked_count > 0 || conflict_count > 0;
    Ok(GitAnalysis {
        root: repo_root,
        branch,
        head_short,
        dirty,
        staged_count,
        unstaged_count,
        untracked_count,
        conflict_count,
        files,
        truncated,
    })
}

fn run_git(root: &Path, args: &[&str]) -> Result<String, SessionError> {
    let bytes = run_git_bytes(root, args)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn run_git_bytes(root: &Path, args: &[&str]) -> Result<Vec<u8>, SessionError> {
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .env("LC_ALL", "C")
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .map_err(|e| {
            if e.kind() == io::ErrorKind::NotFound {
                SessionError::GitUnavailable
            } else {
                SessionError::Io(e)
            }
        })?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        if stderr.contains("not a git repository") {
            return Err(SessionError::NotGitRepo);
        }
        return Err(SessionError::GitFailed(stderr));
    }
    Ok(out.stdout)
}

#[derive(Default)]
struct NumStat {
    added: usize,
    removed: usize,
    binary: bool,
}

fn parse_numstat(raw: &[u8]) -> BTreeMap<String, NumStat> {
    let mut map = BTreeMap::new();
    let mut iter = raw.split(|b| *b == 0).filter(|s| !s.is_empty());
    while let Some(part) = iter.next() {
        let text = String::from_utf8_lossy(part);
        let mut fields = text.splitn(3, '\t');
        let (Some(a), Some(d), Some(path_field)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let path = if path_field.is_empty() {
            // In `-z` rename entries: "A\tD\t\0old\0new\0"
            let _old = iter.next();
            match iter.next() {
                Some(new_path) => String::from_utf8_lossy(new_path).into_owned(),
                None => continue,
            }
        } else {
            path_field.to_string()
        };
        let ns = if a == "-" || d == "-" {
            NumStat {
                binary: true,
                ..NumStat::default()
            }
        } else {
            NumStat {
                added: a.parse().unwrap_or(0),
                removed: d.parse().unwrap_or(0),
                binary: false,
            }
        };
        map.insert(path, ns);
    }
    map
}

struct PorcelainEntry {
    path: String,
    status: GitFileStatus,
    staged: bool,
    unstaged: bool,
}

fn parse_porcelain_z(raw: &[u8]) -> Vec<PorcelainEntry> {
    let mut out = Vec::new();
    let mut iter = raw.split(|b| *b == 0).filter(|s| !s.is_empty());
    while let Some(part) = iter.next() {
        if part.len() < 4 || part[2] != b' ' {
            continue;
        }
        let x = part[0] as char;
        let y = part[1] as char;
        let mut path = String::from_utf8_lossy(&part[3..]).into_owned();
        if matches!(x, 'R' | 'C') || matches!(y, 'R' | 'C') {
            // In porcelain v1 -z, R/C puts the new path first and the old path next.
            let _orig = iter.next();
        }
        path = path.trim().to_string();
        if path.is_empty() {
            continue;
        }
        let (status, staged, unstaged) = classify_xy(x, y);
        out.push(PorcelainEntry {
            path,
            status,
            staged,
            unstaged,
        });
    }
    out
}

fn classify_xy(x: char, y: char) -> (GitFileStatus, bool, bool) {
    if x == '?' && y == '?' {
        return (GitFileStatus::Untracked, false, false);
    }
    if x == 'U' || y == 'U' || (x == 'A' && y == 'A') || (x == 'D' && y == 'D') {
        return (GitFileStatus::Conflict, true, true);
    }
    let staged = !matches!(x, ' ' | '?');
    let unstaged = !matches!(y, ' ' | '?');
    let status = match (x, y) {
        ('A', _) | (_, 'A') => GitFileStatus::Added,
        ('D', _) | (_, 'D') => GitFileStatus::Deleted,
        ('R', _) | (_, 'R') => GitFileStatus::Renamed,
        ('M', _) | (_, 'M') => GitFileStatus::Modified,
        _ => GitFileStatus::Other,
    };
    (status, staged, unstaged)
}

fn count_untracked_lines(path: &Path) -> (Option<usize>, Option<usize>) {
    const MAX_BYTES: u64 = 128 * 1024;
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return (None, None);
    };
    if !meta.file_type().is_file() || meta.len() > MAX_BYTES {
        return (None, None);
    }
    let Ok(bytes) = std::fs::read(path) else {
        return (None, None);
    };
    if bytes.contains(&0) {
        return (None, None);
    }
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return (None, None);
    };
    (Some(text.lines().count()), Some(0))
}
