use crate::{bytes, duration, history, text};
use whatdid_core::history::{HistoryRecord, RunComparison, TrendReport};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryTab {
    Runs,
    Detail,
    Compare,
    Trends,
}

impl HistoryTab {
    pub fn next(self) -> Self {
        match self {
            Self::Runs => Self::Detail,
            Self::Detail => Self::Compare,
            Self::Compare => Self::Trends,
            Self::Trends => Self::Runs,
        }
    }

    pub fn from_index(idx: usize) -> Option<Self> {
        match idx {
            0 => Some(Self::Runs),
            1 => Some(Self::Detail),
            2 => Some(Self::Compare),
            3 => Some(Self::Trends),
            _ => None,
        }
    }
}

pub struct HistoryTuiView<'a> {
    pub records: &'a [HistoryRecord],
    pub selected: usize,
    pub scroll: usize,
    pub baseline: Option<usize>,
    pub tab: HistoryTab,
    pub comparison: Option<&'a RunComparison>,
    pub trends: Option<&'a TrendReport>,
    pub ascii: bool,
    pub color: bool,
}

pub fn render_frame(view: &HistoryTuiView<'_>, width: usize, height: usize) -> String {
    let width = width.max(20);
    let height = height.max(6);
    let ascii = view.ascii;
    let color = view.color;
    let sep = if ascii { " | " } else { " · " };

    let mut out = Vec::with_capacity(height);

    // Header / tab bar
    let tabs = [
        (HistoryTab::Runs, "1 Runs"),
        (HistoryTab::Detail, "2 Detail"),
        (HistoryTab::Compare, "3 Compare"),
        (HistoryTab::Trends, "4 Trends"),
    ]
    .into_iter()
    .map(|(tab, label)| {
        if tab == view.tab {
            let active = format!("[{label}]");
            text::style(active, color, 36)
        } else {
            format!(" {label} ")
        }
    })
    .collect::<Vec<_>>()
    .join(" ");
    let title = format!("whatdid history{sep}{} runs", view.records.len());
    out.push(text::style(text::fit(&title, width, ascii), color, 1));
    out.push(tabs);

    let rule = if ascii { "-" } else { "─" }.repeat(width);
    out.push(text::style(rule.clone(), color, 2));

    // Body area reserves 2 lines at bottom for rule + footer hints
    let body_height = height.saturating_sub(5);
    let body = match view.tab {
        HistoryTab::Runs => render_runs(view, width, body_height),
        HistoryTab::Detail => {
            if let Some(rec) = view.records.get(view.selected) {
                history::show(rec, width, ascii, color)
                    .lines()
                    .map(str::to_string)
                    .collect()
            } else {
                vec!["No runs recorded.".into()]
            }
        }
        HistoryTab::Compare => {
            if let Some(cmp) = view.comparison {
                history::compare(cmp, width, ascii, color)
                    .lines()
                    .map(str::to_string)
                    .collect()
            } else {
                vec![
                    "Select a run and press Space to pin a baseline, or record at least 2 runs."
                        .into(),
                ]
            }
        }
        HistoryTab::Trends => {
            if let Some(tr) = view.trends {
                history::trends(tr, width, ascii, color)
                    .lines()
                    .map(str::to_string)
                    .collect()
            } else {
                vec!["No trend data available.".into()]
            }
        }
    };

    for line in body.into_iter().take(body_height) {
        out.push(line);
    }
    while out.len() + 2 < height {
        out.push(String::new());
    }

    out.push(text::style(rule, color, 2));
    let footer = if ascii {
        "1-4/Tab view | j/k/arrows move | Space pin baseline | q quit"
    } else {
        "1-4/Tab view · j/k/↑↓ move · Space pin baseline · q quit"
    };
    out.push(text::style(text::fit(footer, width, ascii), color, 2));

    out.join("\n")
}

fn render_runs(view: &HistoryTuiView<'_>, width: usize, max_lines: usize) -> Vec<String> {
    if view.records.is_empty() {
        return vec!["No recorded runs match the current filter.".into()];
    }
    let mut lines = Vec::new();
    let header = if width >= 76 {
        format!(
            "  {:<5} {:<5} {:<16} {:>10} {:>7} {:>10}",
            "ID", "STAT", "TARGET", "WALL", "CPU", "RSS"
        )
    } else {
        "  ID    STAT  TARGET           WALL".into()
    };
    lines.push(text::style(
        text::fit(&header, width, view.ascii),
        view.color,
        2,
    ));

    let rows_avail = max_lines.saturating_sub(1).max(1);
    let end = (view.scroll + rows_avail).min(view.records.len());
    for (idx, r) in view.records.iter().enumerate().take(end).skip(view.scroll) {
        let is_sel = idx == view.selected;
        let is_base = view.baseline == Some(idx);
        let cursor = match (is_sel, is_base, view.ascii) {
            (true, true, true) => ">*",
            (true, true, false) => "▸*",
            (true, false, true) => "> ",
            (true, false, false) => "▸ ",
            (false, true, _) => " *",
            (false, false, _) => "  ",
        };
        let stat = if let Some(sig) = r.signal {
            format!("s{sig}")
        } else if r.exit_code == 0 {
            "ok".into()
        } else {
            format!("e{}", r.exit_code)
        };
        let target = match (&r.program, &r.tag) {
            (Some(p), Some(t)) => format!("{p} [{t}]"),
            (Some(p), None) => p.clone(),
            (None, Some(t)) => format!("<priv> [{t}]"),
            (None, None) => "<priv>".into(),
        };
        let target = text::safe(&target, view.ascii);
        let target: String = target.chars().take(16).collect();
        let wall = duration(r.elapsed_ns);
        let row = if width >= 76 {
            let cpu = r
                .average_cpu_percent
                .map_or_else(|| "N/A".into(), |v| format!("{v:.1}%"));
            let rss = bytes(r.peak_memory_bytes);
            format!(
                "{cursor}#{:<4} {:<5} {:<16} {:>10} {:>7} {:>10}",
                r.id, stat, target, wall, cpu, rss
            )
        } else {
            format!("{cursor}#{:<4} {:<5} {:<16} {}", r.id, stat, target, wall)
        };
        let fitted = text::fit(&row, width, view.ascii);
        if is_sel && view.color {
            lines.push(format!("\x1b[7m{fitted}\x1b[0m"));
        } else if r.exit_code != 0 && view.color {
            lines.push(text::style(fitted, true, 31));
        } else {
            lines.push(fitted);
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use whatdid_core::history::RunSource;

    fn sample_rec(id: i64, exit_code: i32) -> HistoryRecord {
        HistoryRecord {
            id,
            recorded_at_ms: 1_767_225_600_000 + id * 1000,
            source: RunSource::Command,
            program: Some("cargo".into()),
            tag: Some("ci".into()),
            exit_code,
            signal: None,
            elapsed_ns: id as u128 * 10_000_000,
            user_cpu_ns: Some(2_000_000),
            system_cpu_ns: Some(1_000_000),
            peak_memory_bytes: Some(1_048_576),
            average_cpu_percent: Some(30.0),
            io_source: Some("test".into()),
            read_bytes: Some(0),
            write_bytes: Some(0),
            io_elapsed_ns: Some(10_000_000),
            sample_count: 1,
            files_mode: None,
            files_added: None,
            files_modified: None,
            files_deleted: None,
            files_delta_bytes: None,
            files_scan_errors: None,
            processes_observed: None,
            processes_peak_concurrent: None,
            processes_sampled_cpu_ns: None,
            processes_peak_rss_sum_bytes: None,
        }
    }

    #[test]
    fn renders_all_tabs_and_baseline_marker() {
        let recs = vec![sample_rec(2, 0), sample_rec(1, 1)];
        let view = HistoryTuiView {
            records: &recs,
            selected: 0,
            scroll: 0,
            baseline: Some(1),
            tab: HistoryTab::Runs,
            comparison: None,
            trends: None,
            ascii: true,
            color: false,
        };
        let frame = render_frame(&view, 80, 16);
        assert!(frame.is_ascii());
        assert!(frame.contains("> #2"));
        assert!(frame.contains(" *#1"));
        assert!(frame.contains("1-4/Tab view"));

        assert_eq!(HistoryTab::Runs.next(), HistoryTab::Detail);
        assert_eq!(HistoryTab::Trends.next(), HistoryTab::Runs);
        assert_eq!(HistoryTab::from_index(3), Some(HistoryTab::Trends));
        assert_eq!(HistoryTab::from_index(9), None);
    }
}
