use std::collections::BTreeMap;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
use whatdid_core::{ChangeKind, FileChange, FileImpact};

fn safe(s: &str, ascii: bool) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_control()
            || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            || (ascii && !c.is_ascii())
        {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

fn fit(s: &str, width: usize, ascii: bool) -> String {
    if s.width() <= width {
        return s.to_owned();
    }
    let suffix = if ascii { "." } else { "…" };
    let mut remaining = width.saturating_sub(1);
    let mut out = String::new();
    for c in s.chars() {
        let size = c.width().unwrap_or(0);
        if size > remaining {
            break;
        }
        remaining -= size;
        out.push(c);
    }
    out.push_str(suffix);
    out
}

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

fn style(text: String, color: bool, code: u8) -> String {
    if color {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text
    }
}

fn row(label: &str, n: i128, width: usize, ascii: bool) -> String {
    let size = delta(n);
    if width < size.len() + 10 {
        return fit(label, width, ascii);
    }
    let room = width - size.len() - 2;
    let name = fit(label, room, ascii);
    format!(
        "{name}{}{size}",
        " ".repeat(room.saturating_sub(name.width()) + 2)
    )
}

pub fn render(files: &FileImpact, width: usize, ascii: bool, color: bool) -> String {
    let width = width.clamp(1, 96);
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
    if header.width() + sep.width() + counts.width() <= width {
        lines.push(style(format!("{header}{sep}{counts}"), color, 1));
    } else {
        lines.push(style(fit(&header, width, ascii), color, 1));
        lines.push(super::wrap(&counts.replace('·', "|"), width));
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
            let name = format!("{icon} {}/ ({} files)", safe(dir, ascii), items.len());
            lines.push(row(
                &name,
                items.iter().map(|c| c.delta_bytes).sum(),
                width,
                ascii,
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
            let label = format!("{mark} {}", safe(&c.path, ascii));
            lines.push(style(row(&label, c.delta_bytes, width, ascii), color, code));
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
