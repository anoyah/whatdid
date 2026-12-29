use std::io::{self, IsTerminal, Write};
use std::time::Duration;
use whatdid_core::history::{HistoryRecord, TrendReport};
use whatdid_history::HistoryStore;
use whatdid_platform::{Key, RawTerminal};
use whatdid_report::history_tui::{HistoryTab, HistoryTuiView, render_frame};

struct AltScreen;

impl AltScreen {
    fn enter() -> io::Result<Self> {
        let mut out = io::stderr();
        out.write_all(b"\x1b[?1049h\x1b[?25l\x1b[2J\x1b[H")?;
        out.flush()?;
        Ok(Self)
    }
}

impl Drop for AltScreen {
    fn drop(&mut self) {
        let mut out = io::stderr();
        let _ = out.write_all(b"\x1b[?25h\x1b[?1049l");
        let _ = out.flush();
    }
}

/// Launch the interactive history browser on a controlling terminal.
/// Falls back to standard non-interactive output if stderr is not a TTY.
pub fn run(
    records: &[HistoryRecord],
    trends: Option<&TrendReport>,
    ascii: bool,
    color: bool,
) -> i32 {
    if !io::stderr().is_terminal() {
        let width = whatdid_platform::width().unwrap_or(100);
        let _ = writeln!(
            io::stdout(),
            "{}",
            whatdid_report::history::list(records, width, ascii, false)
        );
        return 0;
    }

    let raw = match RawTerminal::enter() {
        Ok(r) => r,
        Err(e) => {
            let _ = writeln!(io::stderr(), "whatdid: cannot enter terminal raw mode: {e}");
            return 125;
        }
    };
    let Some(term) = raw else {
        let width = whatdid_platform::width().unwrap_or(100);
        let _ = writeln!(
            io::stdout(),
            "{}",
            whatdid_report::history::list(records, width, ascii, false)
        );
        return 0;
    };

    let _screen = match AltScreen::enter() {
        Ok(s) => s,
        Err(e) => {
            let _ = writeln!(io::stderr(), "whatdid: cannot open alternate screen: {e}");
            return 125;
        }
    };

    let mut tab = HistoryTab::Runs;
    let mut selected: usize = 0;
    let mut scroll: usize = 0;
    let mut baseline: Option<usize> = (records.len() >= 2).then_some(1);

    loop {
        let (width, height) = whatdid_platform::terminal_size().unwrap_or((80, 24));
        let body_rows = height.saturating_sub(6).max(1);
        if selected < scroll {
            scroll = selected;
        } else if selected >= scroll + body_rows {
            scroll = selected + 1 - body_rows;
        }

        let comparison = match (baseline, records.get(selected)) {
            (Some(b_idx), Some(target)) if b_idx != selected => records
                .get(b_idx)
                .map(|base| HistoryStore::compare_records(base.clone(), target.clone())),
            _ => None,
        };

        let frame = render_frame(
            &HistoryTuiView {
                records,
                selected,
                scroll,
                baseline,
                tab,
                comparison: comparison.as_ref(),
                trends,
                ascii,
                color,
            },
            width,
            height,
        );
        {
            let mut err = io::stderr();
            if err.write_all(b"\x1b[H\x1b[2J").is_ok() {
                let _ = err.write_all(frame.as_bytes());
                let _ = err.flush();
            }
        }

        match term.poll_key(Duration::from_millis(120)) {
            Some(Key::Quit | Key::Interrupt) => break,
            Some(Key::NextTab) => tab = tab.next(),
            Some(Key::Tab(idx)) => {
                if let Some(t) = HistoryTab::from_index(idx) {
                    tab = t;
                }
            }
            Some(Key::Up) => {
                selected = selected.saturating_sub(1);
            }
            Some(Key::Down) => {
                if !records.is_empty() {
                    selected = (selected + 1).min(records.len() - 1);
                }
            }
            Some(Key::Pause) if !records.is_empty() => {
                baseline = if baseline == Some(selected) {
                    None
                } else {
                    Some(selected)
                };
            }
            _ => {}
        }
    }
    0
}
