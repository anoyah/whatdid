use super::{
    bytes, duration, metrics,
    text::{fit, safe, style},
};
use unicode_width::UnicodeWidthStr;
use whatdid_core::{ProcessSpan, Timeline};

fn band(p: &ProcessSpan, elapsed: u128, n: usize, ascii: bool) -> String {
    let total = elapsed.max(1);
    let left = (p.first_seen_ns * n as u128 / total) as usize;
    let right = ((p.first_seen_ns + p.span_ns) * n as u128).div_ceil(total) as usize;
    let (on, off) = if ascii { ('#', '.') } else { ('━', '·') };
    (0..n)
        .map(|i| {
            if i >= left.min(n - 1) && i < right.max(left.min(n - 1) + 1) {
                on
            } else {
                off
            }
        })
        .collect()
}

fn timing(p: &ProcessSpan) -> String {
    let mark = if p.parent_id.is_some() { "~" } else { "" };
    format!("{mark}{}", duration(p.span_ns))
}

pub fn render(t: &Timeline, elapsed: u128, width: usize, ascii: bool, color: bool) -> String {
    let width = width.clamp(1, 100);
    let mut lines = vec![];
    let peak = t
        .peak_concurrent
        .map_or_else(|| "N/A".into(), |n| n.to_string());
    let count = t.spans.len();
    let mut title = format!("Processes  {count} observed  /  {peak} concurrent (sampled)");
    if title.len() > width {
        title = format!("Processes  {count} seen  /  sampled peak {peak}");
    }
    lines.push(style(super::wrap(&title, width), color, 1));
    if t.truncated || t.incomplete_scans > 0 || t.scans == 0 {
        let msg = if t.truncated {
            "Process limit reached"
        } else if t.scans == 0 {
            "No process samples"
        } else {
            "Partial process observations"
        };
        lines.push(style(super::wrap(msg, width), color, 33));
    }
    let mut fields = vec![
        (
            "Tree CPU",
            t.sampled_cpu_ns
                .map_or_else(|| "N/A".into(), |ns| duration(ns.into())),
        ),
        ("Peak RSS", bytes(t.peak_rss_sum_bytes)),
    ];
    if t.read_bytes.is_some() || t.write_bytes.is_some() {
        fields.push(("Read", bytes(t.read_bytes)));
        fields.push(("Write", bytes(t.write_bytes)));
    }
    let totals = metrics(&fields, width, ascii);
    if fields.len() == 4 && totals.lines().count() > 2 {
        lines.push(metrics(&fields[..2], width, ascii));
        lines.push(metrics(&fields[2..], width, ascii));
    } else {
        lines.push(totals);
    }
    if t.spans.is_empty() {
        return lines.join("\n");
    }

    let mut children = vec![vec![]; t.spans.len()];
    for p in &t.spans {
        if let Some(id) = p.parent_id {
            children[id].push(p.id);
        }
    }
    let time_width = t.spans.iter().map(|p| timing(p).len()).max().unwrap_or(0);
    let room = width.saturating_sub(time_width + 2);
    let graph = if room >= 26 {
        (room / 2).min(room - 16).min(48)
    } else {
        0
    };
    let label_width = room - graph;
    if graph > 0 {
        let end = duration(elapsed);
        let axis = if graph >= end.len() + 3 {
            format!("0{:>right$}", end, right = graph - 1)
        } else {
            format!("{:<graph$}", "Timeline")
        };
        lines.push(style(
            format!(
                "{:<label_width$} {axis} {:>time_width$}",
                "Process [PID]", "Span"
            ),
            color,
            2,
        ));
    }
    let mut pending = vec![(0, String::new(), true)];
    let mut shown = 0;
    while let Some((id, prefix, last)) = pending.pop() {
        if shown == 14 {
            break;
        }
        let p = &t.spans[id];
        let arm = match (id, ascii, last) {
            (0, _, _) => "",
            (_, true, true) => "`- ",
            (_, true, false) => "|- ",
            (_, false, true) => "└─ ",
            (_, false, false) => "├─ ",
        };
        let name = safe(&p.name, ascii);
        let label = format!("{prefix}{arm}{name} [{}]", p.pid);
        let time = timing(p);
        let line = if room < 8 {
            format!(
                "{}\n{}",
                fit(&label, width, ascii),
                fit(&time, width, ascii)
            )
        } else {
            let pid = format!(" [{}]", p.pid);
            let label = if label.width() > label_width && label_width >= pid.len() + 2 {
                format!(
                    "{}{pid}",
                    fit(
                        &format!("{prefix}{arm}{name}"),
                        label_width - pid.len(),
                        ascii
                    )
                )
            } else {
                fit(&label, label_width, ascii)
            };
            let space = " ".repeat(label_width.saturating_sub(label.width()) + 1);
            let bar = if graph > 0 {
                style(
                    band(p, elapsed, graph, ascii),
                    color,
                    if id == 0 { 36 } else { 34 },
                )
            } else {
                String::new()
            };
            format!("{label}{space}{bar} {time:>time_width$}")
        };
        lines.push(line);
        shown += 1;
        let indent = if id == 0 {
            ""
        } else if last {
            "   "
        } else if ascii {
            "|  "
        } else {
            "│  "
        };
        for (index, child) in children[id].iter().enumerate().rev() {
            pending.push((
                *child,
                format!("{prefix}{indent}"),
                index + 1 == children[id].len(),
            ));
        }
    }
    if shown < t.spans.len() {
        lines.push(super::wrap(
            &format!("{} more in JSON", t.spans.len() - shown),
            width,
        ));
    }
    if !t.longest_child_ids.is_empty() {
        let longest = t
            .longest_child_ids
            .iter()
            .map(|&id| {
                let p = &t.spans[id];
                format!("{} [{}] {}", safe(&p.name, ascii), p.pid, timing(p))
            })
            .collect::<Vec<_>>();
        let ranking = format!("Longest  {}", longest.join("  /  "));
        if ranking.width() <= width {
            lines.push(style(ranking, color, 36));
        } else {
            lines.push(fit("Longest children", width, ascii));
            for (i, item) in longest.iter().enumerate() {
                lines.push(fit(&format!("{}. {item}", i + 1), width, ascii));
            }
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> Timeline {
        let spans = (0..=2)
            .map(|id| ProcessSpan {
                id,
                parent_id: (id != 0).then_some(0),
                pid: 10 + id as u32,
                name: format!("p{id}"),
                first_seen_ns: id as u128 * 1_000_000,
                last_seen_ns: 4_000_000,
                missing_by_ns: None,
                span_ns: (4 - id) as u128 * 1_000_000,
                cpu_ns: None,
                peak_rss_bytes: None,
                read_bytes: None,
                write_bytes: None,
            })
            .collect();
        Timeline {
            spans,
            scans: 4,
            peak_concurrent: Some(3),
            longest_child_ids: vec![1, 2],
            ..Default::default()
        }
    }
    #[test]
    fn overlap_snapshot() {
        let t = sample();
        let bars = t
            .spans
            .iter()
            .map(|p| band(p, 4_000_000, 8, false))
            .collect::<Vec<_>>();
        assert_eq!(bars, ["━━━━━━━━", "··━━━━━━", "····━━━━"]);
        let text = render(&t, 4_000_000, 64, true, false);
        let axis = text
            .lines()
            .find(|l| l.starts_with("Process [PID]"))
            .unwrap();
        assert!(axis.contains("4.00 ms") && axis.ends_with("Span"));
        assert_eq!(axis.len(), 64);
        assert!(
            text.contains("|- p1 [11]") && text.contains("`- p2 [12]"),
            "{text}"
        );
        assert!(text.contains("Longest  p1 [11] ~3.00 ms  /  p2 [12] ~2.00 ms"));
        let rows: Vec<_> = text.lines().filter(|line| line.contains('#')).collect();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|line| line.len() == 64));
        assert!(rows[1].find('#') < rows[2].find('#'));
    }
    #[test]
    fn compact_rows_keep_distinct_pids() {
        let mut t = sample();
        for span in &mut t.spans {
            span.name = "long-running-worker".into();
        }
        let text = render(&t, 4_000_000, 40, true, false);
        for pid in [10, 11, 12] {
            assert!(
                text.lines()
                    .any(|l| l.contains('#') && l.contains(&format!("[{pid}]")))
            );
        }
        assert!(render(&Timeline::default(), 0, 40, true, false).contains("No process samples"));
    }

    #[test]
    fn narrow_and_untrusted_names() {
        let mut t = sample();
        t.spans[1].name = "任务\x1b[31m\nname".into();
        t.incomplete_scans = 1;
        for width in 1..=112 {
            for ascii in [true, false] {
                let text = render(&t, 4_000_000, width, ascii, false);
                assert!(!text.contains('\x1b'));
                assert!(!ascii || text.is_ascii());
                assert!(text.lines().all(|l| l.width() <= width), "{width}: {text}");
            }
        }
    }
}
