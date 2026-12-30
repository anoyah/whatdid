use super::text::{fit, safe, style};
use std::collections::BTreeMap;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
use whatdid_core::{ChangeKind, FileChange, FileImpact};

fn delta(n: i128) -> String {
    if n == 0 {
        return "0 B".into();
    }
    let sign = if n < 0 { "-" } else { "+" };
    let size = n.unsigned_abs();
    match u64::try_from(size) {
        Ok(n) => format!("{sign}{}", super::bytes(Some(n))),
        Err(_) => format!("{n:+} B"),
    }
}

// Keep the basename or extension visible when a shared directory prefix is long.
fn path_label(path: &str, width: usize, ascii: bool) -> String {
    if path.width() <= width || width < 5 {
        return fit(path, width, ascii);
    }
    let marker = if ascii { "..." } else { "…" };
    let budget = width - marker.width();
    let mut remaining =
        budget.min((budget * 2 / 3).max(path.rsplit('/').next().unwrap_or("").width()));
    let mut start = path.len();
    for (index, ch) in path.char_indices().rev() {
        let Some(left) = remaining.checked_sub(ch.width().unwrap_or(0)) else {
            break;
        };
        remaining = left;
        start = index;
    }
    // Prefer whole directory components on either side of the omission.
    if let Some(offset) = path[start..].find('/') {
        start += offset;
    }
    let tail = &path[start..];
    let mut head = String::new();
    let mut room = budget.saturating_sub(tail.width());
    for ch in path[..start].chars() {
        let Some(left) = room.checked_sub(ch.width().unwrap_or(0)) else {
            break;
        };
        room = left;
        head.push(ch);
    }
    if tail.starts_with('/')
        && let Some(end) = head.rfind('/')
    {
        head.truncate(end + 1);
    }
    fit(&format!("{head}{marker}{tail}"), width, ascii)
}

fn row(
    mark: &str,
    label: &str,
    n: i128,
    width: usize,
    ascii: bool,
    color: bool,
    code: u8,
) -> String {
    let size = delta(n);
    if width < 4 {
        return fit(&format!("{mark} {label}"), width, ascii);
    }
    let show_size = width >= size.len() + 8;
    let room = width - 2 - if show_size { size.len() + 2 } else { 0 };
    let name = path_label(label, room, ascii);
    let mark = style(mark.into(), color, code);
    if !show_size {
        return format!("{mark} {name}");
    }
    let gap = " ".repeat(room.saturating_sub(name.width()) + 2);
    let size = style(size, color, code);
    format!("{mark} {name}{gap}{size}")
}

pub fn render(files: &FileImpact, width: usize, ascii: bool, color: bool) -> String {
    let width = width.clamp(1, 100);
    let sep = if ascii { " | " } else { "  ·  " };
    let header = format!("Files  {}", safe(&files.root, ascii));
    let counts = format!(
        "+{}  ~{}  -{}{}{}",
        files.added,
        files.modified,
        files.deleted,
        sep,
        delta(files.delta_bytes)
    );
    let mut lines = Vec::new();
    let detailed = format!(
        "+{} added  ~{} modified  -{} deleted{sep}net {}",
        files.added,
        files.modified,
        files.deleted,
        delta(files.delta_bytes)
    );
    if header.width() + sep.width() + detailed.width() <= width {
        lines.push(style(format!("{header}{sep}{detailed}"), color, 1));
    } else if header.width() + sep.width() + counts.width() <= width {
        lines.push(style(format!("{header}{sep}{counts}"), color, 1));
    } else {
        let header = if width >= 12 {
            format!(
                "Files  {}",
                path_label(&safe(&files.root, ascii), width - 7, ascii)
            )
        } else {
            fit(&header, width, ascii)
        };
        lines.push(style(header, color, 1));
        lines.push(super::wrap(&counts.replace('·', "|"), width));
    }
    if let Some(n @ 1..) = files.dropped_events {
        lines.push(style(
            super::wrap(&format!("{n} earlier events omitted"), width),
            color,
            33,
        ));
    }
    if files.scan_errors > 0 {
        lines.push(style(
            super::wrap(
                &format!("Partial scan ({} issues)", files.scan_errors),
                width,
            ),
            color,
            33,
        ));
    }
    let mut groups: BTreeMap<&str, Vec<&FileChange>> = BTreeMap::new();
    for change in &files.changes {
        let key = change.path.split_once('/').map_or("", |(dir, _)| dir);
        groups.entry(key).or_default().push(change);
    }
    let mut rows = 0;
    let mut hidden = 0;
    let mut patch_lines = 60;
    let mut clipped = false;
    for (dir, items) in groups {
        if !dir.is_empty() && items.len() > 5 {
            if rows >= 12 {
                hidden += items.len();
                continue;
            }
            let icon = if ascii { ">" } else { "▸" };
            let name = format!("{}/ ({} files)", safe(dir, ascii), items.len());
            lines.push(row(
                icon,
                &name,
                items.iter().map(|c| c.delta_bytes).sum(),
                width,
                ascii,
                color,
                36,
            ));
            rows += 1;
            continue;
        }
        for c in items {
            if rows >= 12 {
                hidden += 1;
                continue;
            }
            let (mark, code) = match c.kind {
                ChangeKind::Added => ("+", 32),
                ChangeKind::Modified => ("~", 33),
                ChangeKind::Deleted => ("-", 31),
            };
            lines.push(row(
                mark,
                &safe(&c.path, ascii),
                c.delta_bytes,
                width,
                ascii,
                color,
                code,
            ));
            rows += 1;
            if let Some(reason) = c.diff_omitted {
                lines.push(fit(&format!("  [diff skipped: {reason}]"), width, ascii));
            }
            if let Some(diff) = &c.diff {
                for line in diff.lines() {
                    if patch_lines == 0 {
                        clipped = true;
                        break;
                    }
                    let raw = format!("  {}", safe(line, ascii));
                    clipped |= raw.width() > width;
                    let code = match line.as_bytes().first() {
                        Some(b'+') => 32,
                        Some(b'-') => 31,
                        Some(b'@') => 36,
                        _ => 39,
                    };
                    lines.push(style(fit(&raw, width, ascii), color, code));
                    patch_lines -= 1;
                }
            }
        }
    }
    if hidden > 0 {
        lines.push(fit(&format!("+ {hidden} more files"), width, ascii));
    }
    if clipped {
        lines.push(fit("Diff clipped (see --json)", width, ascii));
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> FileImpact {
        FileImpact {
            root: ".".into(),
            modified: 1,
            delta_bytes: 1,
            changes: vec![FileChange {
                path: "note".into(),
                path_bytes_hex: None,
                kind: ChangeKind::Modified,
                before_bytes: Some(1),
                after_bytes: Some(2),
                delta_bytes: 1,
                before_hash: None,
                after_hash: None,
                diff: Some("-a\n+ab\n".into()),
                diff_omitted: None,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn terminal_snapshot() {
        assert_eq!(
            render(&example(), 32, true, false),
            "Files  . | +0  ~1  -0 | +1 B\n~ note                      +1 B\n  -a\n  +ab"
        );
    }

    #[test]
    fn long_paths_keep_the_filename_and_delta() {
        let mut f = example();
        f.changes[0].path = "src/really-long-directory-name/nested/report.json".into();
        let text = render(&f, 40, false, false);
        let line = text.lines().nth(1).unwrap();
        assert!(line.starts_with("~ src/…/nested/report.json"), "{line}");
        assert!(line.ends_with("+1 B"));
        assert_eq!(line.width(), 40);
        let wide = render(&f, 80, true, false);
        assert!(wide.contains("+0 added  ~1 modified  -0 deleted | net +1 B"));
        assert!(render(&f, 32, true, false).contains("report.json"));
    }

    #[test]
    fn widths_and_escaped_content() {
        let mut f = example();
        f.root = "路径\n".into();
        f.changes[0].path = "🚀/文件\x1b[31m".into();
        f.changes[0].diff = Some("+\x1b]52;test\x07\r\t\u{202e}测试".into());
        f.scan_errors = 1;
        for width in 1..=120 {
            for ascii in [true, false] {
                let rendered = render(&f, width, ascii, false);
                assert!(!ascii || rendered.is_ascii());
                assert!(!rendered.contains(['\x1b', '\x07', '\u{202e}']));
                assert!(
                    rendered.lines().all(|l| l.width() <= width),
                    "{width}: {rendered}"
                );
            }
        }
    }
}
