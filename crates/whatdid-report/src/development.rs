//! Human and Markdown projections of the same task observations as JSON.
use crate::{bytes, duration};
use serde_json::{Value, json};
use std::fmt::Write;
use whatdid_core::history::{DevelopmentReport, GitCounts, RtkProject};

/// Keep aggregate observations and counter coverage without expanding pair details.
pub fn compact(r: &DevelopmentReport) -> Value {
    let m = &r.resources;
    let mut result = json!({
        "failed_runs":m.failed,"skipped_pairs":r.skipped_pairs,
        "calls":r.commands.as_ref().map(|c|json!({"failed":c.failed,"unknown":c.calls-c.known_exits,"total":c.calls})),
        "runs":m.runs,"wall_ns":m.elapsed_ns,"cpu_ns":m.cpu_ns,"peak_bytes":m.peak_memory_bytes,
        "pairs":r.compared,"slower":r.slower,"faster":r.faster,
        "git_count_delta":r.checkpoint_count_delta,
    });
    if m.cpu_runs != m.runs || m.memory_runs != m.runs {
        result["coverage"] = json!({"cpu_runs":m.cpu_runs,"memory_runs":m.memory_runs});
    }
    if let Some(project) = &r.rtk_project {
        result["rtk_project"] = match project {
            RtkProject::Available(g) => {
                json!({"commands":g.total_commands,"saved_tokens":g.total_saved,"savings_pct":g.avg_savings_pct})
            }
            other => json!(other),
        };
    }
    result
}

fn label(value: &str) -> String {
    value
        .chars()
        .take(128)
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-' | '_' | ':') {
                c
            } else {
                '?'
            }
        })
        .collect()
}

fn counts(g: Option<&GitCounts>) -> String {
    let Some(g) = g else {
        return "unavailable".into();
    };
    let mut line = format!(
        "{} file{}, +{} -{}",
        g.files_changed,
        if g.files_changed == 1 { "" } else { "s" },
        g.lines_added,
        g.lines_removed
    );
    if g.unknown_line_counts > 0 {
        let _ = write!(
            line,
            ", files with unknown line counts {}",
            g.unknown_line_counts
        );
    }
    if g.git.as_ref().is_some_and(|git| git.truncated) {
        line.push_str(", truncated");
    }
    line
}

fn amount(value: Option<u128>) -> String {
    match value {
        Some(n) if n > u128::from(u64::MAX) => format!("{n} B"),
        _ => bytes(value.map(|n| n as u64)),
    }
}

pub fn render(r: &DevelopmentReport, markdown: bool) -> String {
    let title = if markdown { "# " } else { "" };
    let section = if markdown { "## " } else { "" };
    let scope = match &r.session {
        Some(s) => format!("Session {}", label(s)),
        None => format!("Baseline #{}", r.baseline_id.unwrap_or_default()),
    };
    let mut out = format!("{title}AI development report\n\n{scope}\n\n{section}Code changes\n\n");
    if let Some(first) = &r.first_checkpoint {
        writeln!(
            out,
            "- Before run #{}  {}",
            first.run_id,
            counts(first.counts.as_ref())
        )
        .unwrap();
        if let Some(last) = &r.last_checkpoint
            && first.run_id != last.run_id
        {
            writeln!(
                out,
                "- Before run #{}  {}",
                last.run_id,
                counts(last.counts.as_ref())
            )
            .unwrap();
        }
    } else {
        out.push_str("- No saved Git checkpoints\n");
    }
    if let Some(d) = &r.checkpoint_count_delta {
        writeln!(
            out,
            "- Change in snapshot counts  files {:+}, additions {:+}, deletions {:+}",
            d.files_changed, d.lines_added, d.lines_removed
        )
        .unwrap();
    }
    writeln!(out,"- Current working tree  {}\n\nGit counts include unrelated edits and exclude committed changes.",counts(r.current_worktree.as_ref())).unwrap();
    writeln!(out, "\n{section}Command activity\n").unwrap();
    if let Some(c) = &r.commands {
        writeln!(
            out,
            "- {}  calls {}, paired {}, failed {}, unknown exits {}",
            label(&c.client),
            c.calls,
            c.paired,
            c.failed,
            c.calls - c.known_exits
        )
        .unwrap();
        if !r.top_programs.is_empty() {
            let names = r
                .top_programs
                .iter()
                .map(|(p, n)| format!("{} ({n})", label(p)))
                .collect::<Vec<_>>()
                .join(", ");
            writeln!(out, "- Top programs  {names}").unwrap();
        }
    } else {
        out.push_str("- No hook data in this selection\n");
    }
    let m = &r.resources;
    writeln!(out, "\n{section}Measured resources\n").unwrap();
    if m.runs == 0 {
        out.push_str("No measured runs. Hook intervals cannot supply resource counters.\n");
    } else {
        writeln!(
            out,
            "- Runs {}, failed {}, summed wall time {}",
            m.runs,
            m.failed,
            m.elapsed_ns.map(duration).unwrap_or_else(|| "N/A".into())
        )
        .unwrap();
        for (name, value, n) in [
            (
                "CPU time",
                m.cpu_ns.map(duration).unwrap_or_else(|| "N/A".into()),
                m.cpu_runs,
            ),
            ("Peak memory", bytes(m.peak_memory_bytes), m.memory_runs),
            ("Read", amount(m.read_bytes), m.read_runs),
            ("Written", amount(m.write_bytes), m.write_runs),
        ] {
            writeln!(out, "- {name}  {value} ({n}/{} runs)", m.runs).unwrap();
        }
    }
    writeln!(out, "\n{section}Performance changes\n").unwrap();
    writeln!(
        out,
        "Successful pairs {}, shorter {}, longer {}, unchanged {}, skipped {}.",
        r.compared,
        r.faster,
        r.slower,
        r.compared - r.faster - r.slower,
        r.skipped_pairs
    )
    .unwrap();
    if !r.recent_pairs.is_empty() {
        out.push_str(
            "\nRecent comparisons, newest first. Single runs cannot establish causation.\n\n",
        );
        if markdown {
            out.push_str("| Runs | Program | Before | After | Wall change | CPU change | Peak change |\n| --- | --- | ---: | ---: | ---: | ---: | ---: |\n");
        }
        for pair in &r.recent_pairs {
            let metric = |name: &str| pair.metrics.iter().find(|m| m.name == name);
            let change = |name: &str| {
                metric(name)
                    .and_then(|m| m.percent_change)
                    .map_or_else(|| "N/A".into(), |v| format!("{v:+.1}%"))
            };
            let Some(wall) = metric("wall_ns") else {
                continue;
            };
            let time = |n: Option<f64>| n.map_or_else(|| "N/A".into(), |v| duration(v as u128));
            let ids = format!("#{} -> #{}", pair.baseline_id, pair.run_id);
            let program = label(pair.program.as_deref().unwrap_or("unknown"));
            let (before, after) = (time(wall.baseline), time(wall.target));
            let (wall, cpu, peak) = (
                change("wall_ns"),
                change("cpu_total_ns"),
                change("peak_memory_bytes"),
            );
            if markdown {
                writeln!(
                    out,
                    "| {ids} | {program} | {before} | {after} | {wall} | {cpu} | {peak} |"
                )
                .unwrap();
            } else {
                writeln!(
                    out,
                    "{ids}  {program}  {before} -> {after}  wall {wall}  CPU {cpu}  memory {peak}"
                )
                .unwrap();
            }
        }
    }
    if let Some(project) = &r.rtk_project {
        writeln!(out, "\n{section}RTK project totals (all sessions)\n").unwrap();
        match project {
            RtkProject::Available(g) => {
                writeln!(out,"- Commands {}\n- Estimated tokens saved {} ({:.1}%)\n- Input tokens {}, output tokens {}",g.total_commands,g.total_saved,g.avg_savings_pct,g.total_input,g.total_output).unwrap();
                if let Some(n) = g.oversized_excluded
                    && n > 0
                {
                    writeln!(out, "- Oversized entries excluded {n}").unwrap();
                }
            }
            RtkProject::NotFound => out.push_str("RTK not found on PATH.\n"),
            RtkProject::Unavailable => out.push_str("RTK project statistics unavailable.\n"),
        }
    }
    out
}

#[test]
fn empty_measurements_are_explicit() {
    let text = render(&DevelopmentReport::default(), false);
    assert!(text.contains("No measured runs"));
    assert!(text.contains("Current working tree  unavailable"));
    assert!(!text.contains("0 B"));
}
