//! Opt-in comparisons of regular files within one observation root.
mod events;
mod metadata;
mod snapshot;
#[cfg(test)]
mod tests;
pub use events::{EventLog, EventStream, event_interval};
use ignore::gitignore::GitignoreBuilder;
use snapshot::{Entry, Scope, Snapshot};
use std::{io, path::Path, time::Duration};
use whatdid_core::{ChangeKind, FileChange, FileImpact};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Metadata,
    Hash,
    Diff,
}

pub struct Observation {
    scope: Scope,
    before: Baseline,
    report: FileImpact,
}

enum Baseline {
    Metadata(metadata::Index),
    Content(Snapshot),
}

impl Scope {
    fn new(root: &Path, exclusions: &[String], gitignore: bool, mode: Mode) -> io::Result<Self> {
        let root = root.canonicalize()?;
        if !root.is_dir() {
            return Err(io::Error::other("observation root must be a directory"));
        }
        let mut builder = GitignoreBuilder::new(&root);
        for pattern in exclusions {
            if pattern.trim().is_empty() || pattern.starts_with(['#', '!']) {
                return Err(io::Error::other("expected a non-empty exclusion glob"));
            }
            builder.add_line(None, pattern).map_err(io::Error::other)?;
        }
        Ok(Self {
            root,
            exclude: builder.build().map_err(io::Error::other)?,
            gitignore,
            mode,
        })
    }
}

impl Observation {
    pub fn begin(
        root: &Path,
        exclusions: &[String],
        gitignore: bool,
        mode: Mode,
    ) -> io::Result<Self> {
        let label = display(root);
        let scope = Scope::new(root, exclusions, gitignore, mode)?;
        let before = match mode {
            Mode::Metadata => Baseline::Metadata(metadata::Index::capture(&scope)),
            Mode::Hash | Mode::Diff => Baseline::Content(scope.scan(|| false)),
        };
        let report = FileImpact {
            root: label,
            gitignore,
            exclusions: exclusions.len(),
            mode: match mode {
                Mode::Metadata => "metadata",
                Mode::Hash => "hash",
                Mode::Diff => "diff",
            },
            ..Default::default()
        };
        Ok(Self {
            scope,
            before,
            report,
        })
    }

    pub fn finish(self, cancelled: fn() -> bool) -> FileImpact {
        let Self {
            scope,
            before,
            mut report,
        } = self;
        let before = match before {
            Baseline::Metadata(index) => return index.compare(&scope, report, cancelled),
            Baseline::Content(snapshot) => snapshot,
        };
        let mut after = scope.scan(cancelled);
        report.scan_errors = before.errors + after.errors;
        if cancelled() {
            report.scan_errors += 1;
            return report;
        }
        let mut budget = 1024 * 1024;
        for (path, old) in before.entries {
            if cancelled() {
                report.scan_errors += 1;
                return report;
            }
            let new = after.entries.remove(&path);
            let path = Path::new(&path);
            if new.is_none() && path.ancestors().any(|p| after.skipped.contains(p)) {
                continue;
            }
            if let Some(n) = &new
                && old.size == n.size
                && old.hash == n.hash
            {
                continue;
            }
            record(&mut report, path, Some(old), new, &mut budget);
        }
        for (path, new) in after.entries {
            if cancelled() {
                report.scan_errors += 1;
                return report;
            }
            let path = Path::new(&path);
            if path.ancestors().any(|p| before.skipped.contains(p)) {
                continue;
            }
            record(&mut report, path, None, Some(new), &mut budget);
        }
        report.changes.sort_unstable_by(|a, b| a.path.cmp(&b.path));
        report
    }
}

fn display(path: &Path) -> String {
    let s = path.to_string_lossy();
    if cfg!(windows) {
        s.replace('\\', "/")
    } else {
        s.into_owned()
    }
}

fn path_hex(path: &Path) -> Option<String> {
    path.to_str().is_none().then(|| {
        use std::fmt::Write;
        let bytes = path.as_os_str().as_encoded_bytes();
        let mut hex = String::with_capacity(bytes.len() * 2);
        for byte in bytes {
            write!(hex, "{byte:02x}").expect("writing to a String cannot fail");
        }
        hex
    })
}

fn record(
    report: &mut FileImpact,
    path: &Path,
    old: Option<Entry>,
    new: Option<Entry>,
    budget: &mut usize,
) {
    let mut change = file_change(
        report,
        path,
        old.as_ref().map(|e| e.size),
        new.as_ref().map(|e| e.size),
    );
    change.before_hash = old.as_ref().and_then(|e| e.hash.map(|h| h.to_string()));
    change.after_hash = new.as_ref().and_then(|e| e.hash.map(|h| h.to_string()));
    if report.mode == "diff" {
        match patch(old.as_ref(), new.as_ref(), budget) {
            Ok(text) => change.diff = Some(text),
            Err(reason) => change.diff_omitted = Some(reason),
        }
    }
    report.changes.push(change);
}

fn file_change(
    report: &mut FileImpact,
    path: &Path,
    before_bytes: Option<u64>,
    after_bytes: Option<u64>,
) -> FileChange {
    let kind = if before_bytes.is_none() {
        report.added += 1;
        ChangeKind::Added
    } else if after_bytes.is_none() {
        report.deleted += 1;
        ChangeKind::Deleted
    } else {
        report.modified += 1;
        ChangeKind::Modified
    };
    let delta_bytes = i128::from(after_bytes.unwrap_or(0)) - i128::from(before_bytes.unwrap_or(0));
    report.delta_bytes += delta_bytes;
    FileChange {
        path: display(path),
        path_bytes_hex: path_hex(path),
        kind,
        before_bytes,
        after_bytes,
        delta_bytes,
        before_hash: None,
        after_hash: None,
        diff: None,
        diff_omitted: None,
    }
}

fn patch(
    old: Option<&Entry>,
    new: Option<&Entry>,
    budget: &mut usize,
) -> Result<String, &'static str> {
    fn text(entry: Option<&Entry>) -> Result<&str, &'static str> {
        match entry {
            None => Ok(""),
            Some(e) => e.text.as_deref().map_err(|e| *e),
        }
    }
    if *budget == 0 {
        return Err("patch_limit");
    }
    let diff = similar::TextDiff::configure()
        .timeout(Duration::from_millis(30))
        .diff_lines(text(old)?, text(new)?);
    let patch = diff.unified_diff().context_radius(2).to_string();
    if patch.len() > *budget {
        return Err("patch_limit");
    }
    *budget -= patch.len();
    Ok(patch)
}
