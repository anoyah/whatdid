//! Live terminal UI frame renderer consuming portable `LiveSnapshot` data.
#[cfg(test)]
mod tests;

use super::{
    bytes, duration, rates, sparkline,
    text::{fit, safe},
};
use unicode_width::UnicodeWidthStr;
use whatdid_core::{
    FileEvent, FileEventKind, LiveSnapshot, LiveTab, LiveView, ProcessSpan, Timeline,
};

fn styled_if(text: String, color: bool, code: &str) -> String {
    if color {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text
    }
}

fn rule(width: usize, ascii: bool, color: bool) -> String {
    let ch = if ascii { '-' } else { '─' };
    styled_if(ch.to_string().repeat(width), color, "90")
}

fn signed_bytes(delta: i128) -> String {
    let sign = if delta > 0 {
        "+"
    } else if delta < 0 {
        "-"
    } else {
        ""
    };
    let mag = delta.unsigned_abs();
    if mag < 1024 {
        format!("{sign}{mag} B")
    } else if mag < 1024 * 1024 {
        format!("{sign}{:.1} KiB", mag as f64 / 1024.0)
    } else {
        format!("{sign}{:.2} MiB", mag as f64 / 1_048_576.0)
    }
}

fn format_rate(bps: Option<f64>) -> String {
    let Some(v) = bps else { return "N/A".into() };
    if v < 1024.0 {
        format!("{v:.0} B/s")
    } else if v < 1_048_576.0 {
        format!("{:.1} KiB/s", v / 1024.0)
    } else {
        format!("{:.2} MiB/s", v / 1_048_576.0)
    }
}

fn pad_fit(text: &str, width: usize, ascii: bool) -> String {
    let fitted = fit(text, width, ascii);
    let pad = width.saturating_sub(fitted.width());
    format!("{fitted}{}", " ".repeat(pad))
}

fn render_header(snap: &LiveSnapshot<'_>, view: &LiveView, width: usize) -> Vec<String> {
    let badge = if view.paused {
        if view.ascii { "PAUSED" } else { "‖ PAUSED" }
    } else if snap.active {
        if view.ascii { "LIVE" } else { "● LIVE" }
    } else if view.ascii {
        "DONE"
    } else {
        "✓ DONE"
    };
    let badge_code = if view.paused {
        "1;33"
    } else if snap.active {
        "1;32"
    } else {
        "1;36"
    };
    let target = safe(snap.target_label, view.ascii);
    let mode = safe(snap.mode_label, view.ascii);
    let status = safe(snap.status_text, view.ascii);
    let elapsed = duration(snap.elapsed_ns);
    let left_plain = format!("{badge}  whatdid [{mode}]  {target}");
    let right_plain = format!("{status}  {elapsed}");
    let sep = if view.ascii { " | " } else { " · " };
    let header = if left_plain.width() + right_plain.width() + 2 <= width {
        let gap = width - left_plain.width() - right_plain.width();
        format!(
            "{}  {}{}{}",
            styled_if(badge.to_owned(), view.color, badge_code),
            styled_if(
                fit(
                    &format!("whatdid [{mode}]  {target}"),
                    width.saturating_sub(badge.width() + 2),
                    view.ascii
                ),
                view.color,
                "1"
            ),
            " ".repeat(gap),
            styled_if(right_plain, view.color, "36")
        )
    } else {
        let compact = fit(&format!("{badge} {target} {elapsed}"), width, view.ascii);
        styled_if(compact, view.color, badge_code)
    };

    let tabs = [
        (LiveTab::Overview, "1 Overview"),
        (LiveTab::Processes, "2 Processes"),
        (LiveTab::Files, "3 Files"),
    ];
    let mut tab_plain = String::new();
    let mut tab_styled = String::new();
    for (idx, (tab, label)) in tabs.iter().enumerate() {
        if idx > 0 {
            tab_plain.push_str(sep);
            tab_styled.push_str(&styled_if(sep.to_owned(), view.color, "90"));
        }
        let item = if *tab == view.tab {
            format!("[{label}]")
        } else {
            format!(" {label} ")
        };
        tab_plain.push_str(&item);
        if *tab == view.tab {
            tab_styled.push_str(&styled_if(item, view.color, "1;36"));
        } else {
            tab_styled.push_str(&styled_if(item, view.color, "90"));
        }
    }
    let hints = if view.ascii {
        "Space pause | j/k scroll | q detach"
    } else {
        "Space pause · j/k scroll · q detach"
    };
    let tab_line = if tab_plain.width() + hints.width() + 2 <= width {
        let gap = width - tab_plain.width() - hints.width();
        format!(
            "{tab_styled}{}{}",
            " ".repeat(gap),
            styled_if(hints.to_owned(), view.color, "90")
        )
    } else if tab_plain.width() <= width {
        tab_styled
    } else {
        let short = match view.tab {
            LiveTab::Overview => "[1] 2 3",
            LiveTab::Processes => "1 [2] 3",
            LiveTab::Files => "1 2 [3]",
        };
        styled_if(fit(short, width, view.ascii), view.color, "1;36")
    };
    vec![header, tab_line, rule(width, view.ascii, view.color)]
}

fn render_kpi_strip(snap: &LiveSnapshot<'_>, width: usize, ascii: bool, color: bool) -> String {
    let latest = snap.resources.samples.last();
    let cur_cpu = latest
        .and_then(|s| s.cpu_percent)
        .or(snap.resources.average_cpu_percent)
        .map_or_else(|| "N/A".into(), |v| format!("{v:.1}%"));
    let cur_rss = latest
        .and_then(|s| s.rss_bytes)
        .or(snap.peak_rss_bytes)
        .map_or_else(|| "N/A".into(), |v| bytes(Some(v)));
    let proc_count = snap
        .timeline
        .map_or_else(|| "—".into(), |t| t.spans.len().to_string());
    let proc_count = if ascii && proc_count == "—" {
        "-".into()
    } else {
        proc_count
    };
    let event_count = snap.events.len() + snap.events_dropped;
    let sep = if ascii { " | " } else { "  ·  " };
    let mut items = vec![
        format!("CPU {cur_cpu}"),
        format!("RSS {cur_rss}"),
        format!("Peak {}", bytes(snap.peak_rss_bytes)),
    ];
    if snap.resources.io_source.is_some() {
        items.push(format!("R {}", bytes(snap.resources.read_bytes)));
        items.push(format!("W {}", bytes(snap.resources.write_bytes)));
    }
    if snap.timeline.is_some() {
        items.push(format!("Procs {proc_count}"));
    }
    if snap.file_watch_root.is_some() || event_count > 0 {
        items.push(format!("Events {event_count}"));
    }
    let joined = items.join(sep);
    styled_if(fit(&joined, width, ascii), color, "1")
}

struct ChartSpec<'a> {
    label: &'a str,
    values: &'a [Option<f64>],
    floor: f64,
    color_code: &'a str,
}

fn render_chart_row(
    spec: ChartSpec<'_>,
    unit_fmt: impl Fn(Option<f64>) -> String,
    width: usize,
    view: &LiveView,
) -> String {
    let ChartSpec {
        label,
        values,
        floor,
        color_code,
    } = spec;
    let ascii = view.ascii;
    let color = view.color;
    let latest = values.iter().rev().flatten().copied().next();
    let peak = values.iter().flatten().copied().fold(floor, f64::max);
    let val_str = unit_fmt(latest);
    let peak_str = format!("max {}", unit_fmt(Some(peak)));
    let prefix = format!("{label:<8}");
    if width < 22 {
        return fit(&format!("{prefix}{val_str}"), width, ascii);
    }
    let val_col = format!(" {val_str:>12}");
    let peak_col = format!("{peak_str:<17}");
    let show_peak = width >= 64;
    let suffix_plain = if show_peak {
        format!("{val_col}  {peak_col}")
    } else {
        val_col.clone()
    };
    let chart_cols = width.saturating_sub(prefix.width() + suffix_plain.width());
    if chart_cols < 4 || values.is_empty() {
        return fit(&format!("{prefix}{val_str}  {peak_str}"), width, ascii);
    }
    let fill = if ascii { '.' } else { '·' };
    let bars = if values.iter().flatten().count() == 0 {
        styled_if(fill.to_string().repeat(chart_cols), color, "90")
    } else {
        let s = sparkline(values, chart_cols, ascii, floor);
        let pad = chart_cols.saturating_sub(s.width());
        if pad > 0 {
            format!(
                "{}{}",
                styled_if(s, color, color_code),
                styled_if(fill.to_string().repeat(pad), color, "90")
            )
        } else {
            styled_if(s, color, color_code)
        }
    };
    let suffix = if show_peak {
        format!(
            "{}  {}",
            styled_if(val_col, color, color_code),
            styled_if(peak_col, color, "90")
        )
    } else {
        styled_if(val_col, color, color_code)
    };
    format!("{}{bars}{suffix}", styled_if(prefix, color, "1"))
}

fn tree_order(t: &Timeline) -> Vec<(usize, String, bool)> {
    let mut children = vec![vec![]; t.spans.len()];
    for p in &t.spans {
        if let Some(id) = p.parent_id
            && id < children.len()
        {
            children[id].push(p.id);
        }
    }
    let mut out = Vec::with_capacity(t.spans.len());
    let mut stack = vec![(0usize, String::new(), true)];
    while let Some((id, prefix, last)) = stack.pop() {
        if id >= t.spans.len() {
            continue;
        }
        out.push((id, prefix.clone(), last));
        let indent = if id == 0 {
            ""
        } else if last {
            "   "
        } else {
            "│  "
        };
        for (idx, &child) in children[id].iter().enumerate().rev() {
            stack.push((
                child,
                format!("{prefix}{indent}"),
                idx + 1 == children[id].len(),
            ));
        }
    }
    out
}

fn process_bar(p: &ProcessSpan, elapsed: u128, n: usize, ascii: bool) -> String {
    if n == 0 {
        return String::new();
    }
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

fn render_event_row(event: &FileEvent, width: usize, ascii: bool, color: bool) -> String {
    let (tag, code) = match event.kind {
        FileEventKind::Created => ("+ NEW", "32"),
        FileEventKind::Modified => ("~ MOD", "33"),
        FileEventKind::Deleted => ("- DEL", "31"),
    };
    let time = duration(event.elapsed_ns);
    let delta = signed_bytes(event.delta_bytes);
    let path = safe(&event.path, ascii);
    if width < 36 {
        return format!(
            "{} {}",
            styled_if(tag.to_owned(), color, code),
            fit(&path, width.saturating_sub(tag.width() + 1), ascii)
        );
    }
    let meta = format!("{time:>10}  {delta:>9}");
    let path_room = width.saturating_sub(tag.width() + meta.width() + 4);
    format!(
        "{}  {}  {}",
        styled_if(tag.to_owned(), color, code),
        pad_fit(&path, path_room, ascii),
        styled_if(meta, color, "90")
    )
}

fn render_overview(
    snap: &LiveSnapshot<'_>,
    view: &LiveView,
    width: usize,
    body_rows: usize,
) -> Vec<String> {
    let mut lines = Vec::new();
    lines.push(render_kpi_strip(snap, width, view.ascii, view.color));
    lines.push(rule(width, view.ascii, view.color));

    let samples = &snap.resources.samples;
    let cpu_vals: Vec<Option<f64>> = samples.iter().map(|s| s.cpu_percent).collect();
    let rss_vals: Vec<Option<f64>> = samples
        .iter()
        .map(|s| s.rss_bytes.map(|v| v as f64))
        .collect();
    let read_vals = rates(samples, true);
    let write_vals = rates(samples, false);

    lines.push(render_chart_row(
        ChartSpec {
            label: "CPU",
            values: &cpu_vals,
            floor: 100.0,
            color_code: "36",
        },
        |v| v.map_or_else(|| "N/A".into(), |x| format!("{x:.1}%")),
        width,
        view,
    ));
    lines.push(render_chart_row(
        ChartSpec {
            label: "RSS",
            values: &rss_vals,
            floor: 1024.0 * 1024.0,
            color_code: "34",
        },
        |v| v.map_or_else(|| "N/A".into(), |x| bytes(Some(x.max(0.0) as u64))),
        width,
        view,
    ));
    if snap.resources.io_source.is_some() && lines.len() < body_rows {
        lines.push(render_chart_row(
            ChartSpec {
                label: "Read/s",
                values: &read_vals,
                floor: 0.0,
                color_code: "32",
            },
            format_rate,
            width,
            view,
        ));
    }
    if snap.resources.io_source.is_some() && lines.len() < body_rows {
        lines.push(render_chart_row(
            ChartSpec {
                label: "Write/s",
                values: &write_vals,
                floor: 0.0,
                color_code: "33",
            },
            format_rate,
            width,
            view,
        ));
    }

    if let Some(source) = snap.resources.io_source
        && lines.len() + 1 < body_rows
    {
        let meta = format!(
            "{} samples  ·  source {source}  ·  window {}",
            samples.len(),
            duration(snap.elapsed_ns)
        );
        let meta = if view.ascii {
            meta.replace('·', "|")
        } else {
            meta
        };
        lines.push(styled_if(fit(&meta, width, view.ascii), view.color, "90"));
    }

    let remaining = body_rows.saturating_sub(lines.len());
    if remaining >= 3 {
        lines.push(rule(width, view.ascii, view.color));
        let inner = remaining - 1;
        if let Some(tree) = snap.timeline {
            let show_events = !snap.events.is_empty() || snap.file_watch_root.is_some();
            let proc_rows = if show_events {
                inner.div_ceil(2)
            } else {
                inner
            };
            lines.push(styled_if(
                fit(
                    &format!(
                        "Processes ({} observed, peak {} concurrent)",
                        tree.spans.len(),
                        tree.peak_concurrent
                            .map_or_else(|| "N/A".into(), |n| n.to_string())
                    ),
                    width,
                    view.ascii,
                ),
                view.color,
                "1",
            ));
            let rows: Vec<_> = tree_order(tree)
                .into_iter()
                .take(proc_rows.saturating_sub(1))
                .collect();
            let dur_width = rows
                .iter()
                .map(|(id, _, _)| duration(tree.spans[*id].span_ns).width())
                .max()
                .unwrap_or(0);
            let bar_avail = width.saturating_sub(dur_width + 2);
            let bar_room = if bar_avail >= 26 {
                (bar_avail / 2).min(bar_avail - 16).min(48)
            } else {
                0
            };
            let label_room = width.saturating_sub(bar_room + dur_width + 2);
            for (id, prefix, last) in rows {
                let p = &tree.spans[id];
                let arm = match (id, view.ascii, last) {
                    (0, _, _) => "",
                    (_, true, true) => "`- ",
                    (_, true, false) => "|- ",
                    (_, false, true) => "└─ ",
                    (_, false, false) => "├─ ",
                };
                let prefix = if view.ascii {
                    prefix.replace('│', "|")
                } else {
                    prefix
                };
                let label = format!("{prefix}{arm}{} [{}]", safe(&p.name, view.ascii), p.pid);
                let dur = format!("{:>dur_width$}", duration(p.span_ns));
                let bar = if bar_room > 0 {
                    styled_if(
                        process_bar(p, snap.elapsed_ns, bar_room, view.ascii),
                        view.color,
                        if id == 0 { "36" } else { "34" },
                    )
                } else {
                    String::new()
                };
                let line = if bar_room > 0 {
                    format!(
                        "{} {bar} {}",
                        pad_fit(&label, label_room, view.ascii),
                        styled_if(dur, view.color, "90")
                    )
                } else {
                    format!("{} {}", pad_fit(&label, label_room, view.ascii), dur)
                };
                lines.push(line);
            }
        }
        let left_for_events = body_rows.saturating_sub(lines.len());
        if left_for_events >= 2 && (!snap.events.is_empty() || snap.file_watch_root.is_some()) {
            let root = snap.file_watch_root.unwrap_or(".");
            lines.push(styled_if(
                fit(
                    &format!(
                        "File events ({} recent, root {})",
                        snap.events.len(),
                        safe(root, view.ascii)
                    ),
                    width,
                    view.ascii,
                ),
                view.color,
                "1",
            ));
            if snap.events.is_empty() {
                lines.push(styled_if(
                    fit("  Waiting for file changes...", width, view.ascii),
                    view.color,
                    "90",
                ));
            } else {
                for event in snap.events.iter().rev().take(left_for_events - 1) {
                    lines.push(render_event_row(event, width, view.ascii, view.color));
                }
            }
        }
    }
    lines
}

fn render_processes(
    snap: &LiveSnapshot<'_>,
    view: &LiveView,
    width: usize,
    body_rows: usize,
) -> Vec<String> {
    let mut lines = Vec::new();
    let Some(tree) = snap.timeline else {
        lines.push(styled_if(
            fit(
                "Process tree tracking is disabled for this session.",
                width,
                view.ascii,
            ),
            view.color,
            "90",
        ));
        lines.push(fit(
            "Run with --processes, --all, or --watch --pid PID.",
            width,
            view.ascii,
        ));
        return lines;
    };
    let head = format!(
        "Processes  {} observed  |  {} peak concurrent  |  {} scans",
        tree.spans.len(),
        tree.peak_concurrent
            .map_or_else(|| "N/A".into(), |n| n.to_string()),
        tree.scans
    );
    let head = if view.ascii {
        head
    } else {
        head.replace('|', "·")
    };
    lines.push(styled_if(fit(&head, width, view.ascii), view.color, "1"));
    if tree.truncated || tree.incomplete_scans > 0 {
        let warn = if tree.truncated {
            "Warning: process retention limit reached"
        } else {
            "Warning: partial process observations recorded"
        };
        lines.push(styled_if(fit(warn, width, view.ascii), view.color, "33"));
    }
    lines.push(rule(width, view.ascii, view.color));

    let ordered = tree_order(tree);
    let avail = body_rows.saturating_sub(lines.len());
    let start = view.scroll.min(ordered.len().saturating_sub(1));
    for (id, prefix, last) in ordered.into_iter().skip(start).take(avail) {
        let p = &tree.spans[id];
        let arm = match (id, view.ascii, last) {
            (0, _, _) => "",
            (_, true, true) => "`- ",
            (_, true, false) => "|- ",
            (_, false, true) => "└─ ",
            (_, false, false) => "├─ ",
        };
        let prefix = if view.ascii {
            prefix.replace('│', "|")
        } else {
            prefix
        };
        let label = format!("{prefix}{arm}{} [{}]", safe(&p.name, view.ascii), p.pid);
        let dur = duration(p.span_ns);
        let rss = p
            .peak_rss_bytes
            .map_or_else(|| "N/A".into(), |v| bytes(Some(v)));
        let meta = if width >= 72 {
            format!("{rss:>9}  {dur:>9}")
        } else {
            format!("{dur:>9}")
        };
        let bar_avail = width.saturating_sub(meta.width() + 2);
        let bar_room = if width >= 60 && bar_avail >= 26 {
            (bar_avail / 2).min(bar_avail - 16).min(48)
        } else {
            0
        };
        let label_room = width.saturating_sub(bar_room + meta.width() + 2);
        if bar_room > 0 {
            let bar = styled_if(
                process_bar(p, snap.elapsed_ns, bar_room, view.ascii),
                view.color,
                if id == 0 { "36" } else { "34" },
            );
            lines.push(format!(
                "{} {bar} {}",
                pad_fit(&label, label_room, view.ascii),
                styled_if(meta, view.color, "90")
            ));
        } else {
            lines.push(format!(
                "{} {}",
                pad_fit(&label, label_room, view.ascii),
                styled_if(meta, view.color, "90")
            ));
        }
    }
    lines
}

fn render_files(
    snap: &LiveSnapshot<'_>,
    view: &LiveView,
    width: usize,
    body_rows: usize,
) -> Vec<String> {
    let mut lines = Vec::new();
    let Some(root) = snap.file_watch_root else {
        lines.push(styled_if(
            fit(
                "File event watching is disabled for this session.",
                width,
                view.ascii,
            ),
            view.color,
            "90",
        ));
        lines.push(fit(
            "Run with --files, --all, or --watch --root DIR.",
            width,
            view.ascii,
        ));
        return lines;
    };
    let head = format!(
        "File events  {} retained  |  {} dropped  |  root {}",
        snap.events.len(),
        snap.events_dropped,
        safe(root, view.ascii)
    );
    let head = if view.ascii {
        head
    } else {
        head.replace('|', "·")
    };
    lines.push(styled_if(fit(&head, width, view.ascii), view.color, "1"));
    if snap.event_scan_errors > 0 {
        lines.push(styled_if(
            fit(
                &format!(
                    "Warning: {} scan errors encountered",
                    snap.event_scan_errors
                ),
                width,
                view.ascii,
            ),
            view.color,
            "33",
        ));
    }
    lines.push(rule(width, view.ascii, view.color));
    let avail = body_rows.saturating_sub(lines.len());
    if snap.events.is_empty() {
        lines.push(styled_if(
            fit("Waiting for file changes...", width, view.ascii),
            view.color,
            "90",
        ));
        return lines;
    }
    let start = view.scroll.min(snap.events.len().saturating_sub(1));
    for event in snap.events.iter().rev().skip(start).take(avail) {
        lines.push(render_event_row(event, width, view.ascii, view.color));
    }
    lines
}

pub fn render_frame(
    snap: &LiveSnapshot<'_>,
    view: &LiveView,
    width: usize,
    height: usize,
) -> String {
    let width = width.max(1);
    let height = height.max(4);
    let mut lines = render_header(snap, view, width);
    let body_rows = height.saturating_sub(lines.len());
    let body = match view.tab {
        LiveTab::Overview => render_overview(snap, view, width, body_rows),
        LiveTab::Processes => render_processes(snap, view, width, body_rows),
        LiveTab::Files => render_files(snap, view, width, body_rows),
    };
    lines.extend(body);
    lines.truncate(height);
    lines.join("\n")
}
