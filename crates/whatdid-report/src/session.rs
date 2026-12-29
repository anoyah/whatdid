use crate::text;
use whatdid_core::session::{GitFileStatus, SessionSummary};

pub fn json(summary: &SessionSummary) -> serde_json::Result<String> {
    serde_json::to_string(summary)
}

pub fn render(s: &SessionSummary, width: usize, ascii: bool, color: bool) -> String {
    let width = width.max(1);
    let sep = if ascii { " | " } else { " · " };
    let mut lines = Vec::new();

    let head = format!(
        "Session{sep}{} file{}{sep}+{} -{}",
        s.files_changed,
        if s.files_changed == 1 { "" } else { "s" },
        s.lines_added,
        s.lines_removed,
    );
    lines.push(text::style(text::fit(&head, width, ascii), color, 1));

    if let Some(g) = &s.git {
        let branch = g.branch.as_deref().unwrap_or("detached");
        let sha = g.head_short.as_deref().unwrap_or("unborn");
        let state = if g.dirty { "dirty" } else { "clean" };
        let git_line = format!(
            "Git  {} ({sha}){sep}{state}{sep}staged {}  unstaged {}  untracked {}{}",
            text::safe(branch, ascii),
            g.staged_count,
            g.unstaged_count,
            g.untracked_count,
            if g.conflict_count > 0 {
                format!("  conflicts {}", g.conflict_count)
            } else {
                String::new()
            }
        );
        lines.push(text::style(
            text::fit(&git_line, width, ascii),
            color,
            if g.dirty { 33 } else { 32 },
        ));
    }

    if !s.languages.is_empty() {
        lines.push(text::style(text::fit("Languages", width, ascii), color, 2));
        let max_churn = s
            .languages
            .iter()
            .map(|l| (l.lines_added + l.lines_removed).max(1))
            .max()
            .unwrap_or(1);
        let bar_max = width.saturating_sub(42).clamp(6, 20);
        let fill_ch = if ascii { '#' } else { '█' };
        let empty_ch = if ascii { '.' } else { '░' };
        for lang in s.languages.iter().take(10) {
            let churn = (lang.lines_added + lang.lines_removed).max(1);
            let filled = ((churn as f64 / max_churn as f64) * bar_max as f64)
                .round()
                .clamp(1.0, bar_max as f64) as usize;
            let bar: String = std::iter::repeat_n(fill_ch, filled)
                .chain(std::iter::repeat_n(
                    empty_ch,
                    bar_max.saturating_sub(filled),
                ))
                .collect();
            let row = if width >= 62 {
                format!(
                    "  {:<12}  {}  {:>2}f  +{:<5} -{:<5}",
                    lang.language, bar, lang.files, lang.lines_added, lang.lines_removed
                )
            } else {
                format!(
                    "  {:<11} {:>2}f +{}/-{}",
                    lang.language, lang.files, lang.lines_added, lang.lines_removed
                )
            };
            lines.push(text::fit(&row, width, ascii));
        }
    }

    if !s.files.is_empty() {
        lines.push(text::style(text::fit("Files", width, ascii), color, 2));
        let max_rows = 16usize;
        for (idx, f) in s.files.iter().take(max_rows).enumerate() {
            let tag = s
                .git
                .as_ref()
                .and_then(|g| g.files.get(idx))
                .map(|gf| match gf.status {
                    GitFileStatus::Added => "A",
                    GitFileStatus::Modified => "M",
                    GitFileStatus::Deleted => "D",
                    GitFileStatus::Renamed => "R",
                    GitFileStatus::Untracked => "?",
                    GitFileStatus::Conflict => "!",
                    GitFileStatus::Other => "~",
                })
                .unwrap_or("*");
            let stat = if f.binary {
                "binary".into()
            } else {
                match (f.lines_added, f.lines_removed) {
                    (Some(a), Some(r)) => format!("+{a} -{r}"),
                    _ => "N/A".into(),
                }
            };
            let max_path = width.saturating_sub(18).max(12);
            let path = truncate_left(&text::safe(&f.path, ascii), max_path, ascii);
            let row = format!(
                "  {tag} {:<width_p$}  {:>11}",
                path,
                stat,
                width_p = max_path
            );
            lines.push(text::fit(&row, width, ascii));
        }
        if s.files.len() > max_rows {
            lines.push(text::style(
                text::fit(
                    &format!(
                        "  ... and {} more files (use --json for full list)",
                        s.files.len() - max_rows
                    ),
                    width,
                    ascii,
                ),
                color,
                2,
            ));
        }
    }

    if let Some(note) = &s.note {
        lines.push(text::style(text::fit(note, width, ascii), color, 2));
    }
    lines.join("\n")
}

fn truncate_left(s: &str, max_chars: usize, ascii: bool) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        return s.to_string();
    }
    let prefix = if ascii { "~" } else { "…" };
    let keep = max_chars.saturating_sub(1);
    let tail: String = s.chars().skip(count.saturating_sub(keep)).collect();
    format!("{prefix}{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatdid_core::session::{FileLineChange, GitAnalysis, GitFileStat, LanguageStat};

    fn sample() -> SessionSummary {
        SessionSummary {
            root: "/repo".into(),
            source: "git",
            files_changed: 2,
            lines_added: 12,
            lines_removed: 3,
            languages: vec![
                LanguageStat {
                    language: "Rust",
                    files: 1,
                    lines_added: 10,
                    lines_removed: 3,
                },
                LanguageStat {
                    language: "Markdown",
                    files: 1,
                    lines_added: 2,
                    lines_removed: 0,
                },
            ],
            files: vec![
                FileLineChange {
                    path: "crates/a/src/lib.rs".into(),
                    language: "Rust",
                    lines_added: Some(10),
                    lines_removed: Some(3),
                    binary: false,
                    source: "git",
                },
                FileLineChange {
                    path: "README.md".into(),
                    language: "Markdown",
                    lines_added: Some(2),
                    lines_removed: Some(0),
                    binary: false,
                    source: "git",
                },
            ],
            git: Some(GitAnalysis {
                root: "/repo".into(),
                branch: Some("main".into()),
                head_short: Some("abc1234".into()),
                dirty: true,
                staged_count: 1,
                unstaged_count: 1,
                untracked_count: 0,
                conflict_count: 0,
                files: vec![
                    GitFileStat {
                        path: "crates/a/src/lib.rs".into(),
                        status: GitFileStatus::Modified,
                        staged: true,
                        unstaged: false,
                        lines_added: Some(10),
                        lines_removed: Some(3),
                        binary: false,
                        language: "Rust",
                    },
                    GitFileStat {
                        path: "README.md".into(),
                        status: GitFileStatus::Modified,
                        staged: false,
                        unstaged: true,
                        lines_added: Some(2),
                        lines_removed: Some(0),
                        binary: false,
                        language: "Markdown",
                    },
                ],
                truncated: false,
            }),
            note: None,
        }
    }

    #[test]
    fn renders_wide_and_narrow_without_overflow() {
        let s = sample();
        let wide = render(&s, 80, true, false);
        assert!(wide.is_ascii());
        assert!(wide.contains("Session | 2 files | +12 -3"));
        assert!(wide.contains("Git  main (abc1234)"));
        assert!(wide.contains("Rust"));
        for w in [16, 32, 60, 80, 120] {
            let out = render(&s, w, true, false);
            assert!(
                out.lines().all(|l| l.chars().count() <= w),
                "width {w}: {out}"
            );
        }
    }

    #[test]
    fn json_serialization_includes_core_fields() {
        let out = json(&sample()).unwrap();
        assert!(out.contains("\"lines_added\":12"));
        assert!(out.contains("\"language\":\"Rust\""));
        assert!(out.contains("\"branch\":\"main\""));
    }
}
