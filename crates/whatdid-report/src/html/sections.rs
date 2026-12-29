use super::{bytes, duration, escape, time};
use std::io::{self, Write};
use whatdid_core::{ChangeKind, FileImpact, Timeline};

pub(super) fn processes(out: &mut dyn Write, t: &Timeline, elapsed: u128) -> io::Result<()> {
    let concurrency = t
        .peak_concurrent
        .map_or_else(|| "N/A".into(), |n| n.to_string());
    write!(
        out,
        r#"<section id="processes"><h2>Execution timeline <span>{} observed</span></h2>
    <p class="stats"><span>Peak concurrency {concurrency}</span><span>Tree CPU {}</span><span>Peak RSS sum {}</span><span>Read {}</span><span>Write {}</span></p>"#,
        t.spans.len(),
        time(t.sampled_cpu_ns),
        bytes(t.peak_rss_sum_bytes),
        bytes(t.read_bytes),
        bytes(t.write_bytes)
    )?;
    if t.truncated || t.incomplete_scans > 0 || t.scans == 0 {
        write!(
            out,
            r#"<p class="warning">Limited observation · {} scans · {} incomplete{}</p>"#,
            t.scans,
            t.incomplete_scans,
            if t.truncated {
                " · Process limit reached"
            } else {
                ""
            }
        )?;
    }
    write!(
        out,
        r#"<div class="timeline"><div class="ruler"><span>Process / PID</span><div><span>0 s</span><span>{}</span></div><span>Span</span></div>"#,
        duration(elapsed)
    )?;
    let mut children = vec![Vec::new(); t.spans.len()];
    let mut stack = Vec::new();
    for (index, p) in t.spans.iter().enumerate() {
        if p.id != index || p.parent_id.is_some_and(|id| id >= index) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "invalid process tree",
            ));
        }
        if let Some(parent) = p.parent_id {
            children[parent].push(index);
        } else {
            stack.push((p.id, 0usize));
        }
    }
    while let Some((id, depth)) = stack.pop() {
        let p = &t.spans[id];
        let name = escape(&p.name);
        let pos = |n: u128| (100. * n as f64 / elapsed.max(1) as f64).clamp(0., 100.);
        let start = pos(p.first_seen_ns);
        let len = pos(p.span_ns).min(100. - start);
        let branch = match p.parent_id {
            None => "",
            Some(parent) if children[parent].last() == Some(&id) => "└ ",
            _ => "├ ",
        };
        let mark = if depth == 0 { "" } else { "~" };
        let rank = t.longest_child_ids.iter().position(|&i| i == id);
        write!(
            out,
            r#"<details><summary><span class="process" style="padding-left:{}px">{branch}<bdi>{name}</bdi> <small>{}</small></span>
        <span class="lane"><i style="left:{start:.5}%;width:{len:.5}%"></i></span><span>{mark}{}</span></summary>
        <div class="info"><bdi>{name}</bdi> · PID {}"#,
            depth.min(6) * 10,
            p.pid,
            duration(p.span_ns),
            p.pid
        )?;
        if let Some(parent) = p.parent_id {
            write!(out, " · Parent PID {}", t.spans[parent].pid)?;
        }
        if let Some(i) = rank {
            write!(out, " · Longest child rank {}", i + 1)?;
        }
        write!(
            out,
            "<br>First seen {} · Last seen {}",
            duration(p.first_seen_ns),
            duration(p.last_seen_ns)
        )?;
        if let Some(at) = p.missing_by_ns {
            write!(out, " · Missing by {}", duration(at))?;
        }
        write!(
            out,
            "<br>CPU {} · Peak RSS {} · Read {} · Write {}</div></details>",
            time(p.cpu_ns),
            bytes(p.peak_rss_bytes),
            bytes(p.read_bytes),
            bytes(p.write_bytes)
        )?;
        stack.extend(children[id].iter().rev().map(|&child| (child, depth + 1)));
    }
    write!(
        out,
        "</div><p>~ Estimated from observations. Short processes may be missed. A disappearance does not prove exit. Shared memory may be counted more than once.</p></section>"
    )
}

fn size(n: Option<u64>) -> String {
    n.map_or_else(|| "absent".into(), |n| format!("{n} B"))
}

pub(super) fn files(out: &mut dyn Write, files: &FileImpact) -> io::Result<()> {
    write!(
        out,
        r#"<section id="files"><h2>Filesystem impact <span>{:+} B net</span></h2>
    <p>Root <code>{}</code> · {} mode · {} exclusions · .gitignore {}</p>"#,
        files.delta_bytes,
        escape(&files.root),
        escape(files.mode),
        files.exclusions,
        if files.gitignore { "on" } else { "off" }
    )?;
    if let Some(n @ 1..) = files.dropped_events {
        write!(out, r#"<p class="warning">{n} earlier events omitted</p>"#)?;
    }
    if files.scan_errors > 0 {
        write!(
            out,
            r#"<p class="warning">Partial file scan · {} issues</p>"#,
            files.scan_errors
        )?;
    }
    if files.changes.is_empty() {
        write!(
            out,
            r#"<p class="empty">No changes observed in the compared files.</p>"#
        )?;
    } else {
        write!(out, r#"<fieldset><legend>Filter changes</legend>"#)?;
        for (key, label, count) in [
            ("all", "All", files.changes.len()),
            ("added", "Added", files.added),
            ("modified", "Modified", files.modified),
            ("deleted", "Deleted", files.deleted),
        ] {
            let state = if key == "all" {
                "checked"
            } else if count == 0 {
                "disabled"
            } else {
                ""
            };
            write!(
                out,
                r#"<input type="radio" name="filter" id="show-{key}" {state}><label for="show-{key}">{label} {count}</label>"#
            )?;
        }
        write!(out, r#"<div class="changes">"#)?;
        for c in &files.changes {
            let (kind, label) = match c.kind {
                ChangeKind::Added => ("added", "+ Added"),
                ChangeKind::Modified => ("modified", "~ Modified"),
                ChangeKind::Deleted => ("deleted", "− Deleted"),
            };
            write!(
                out,
                r#"<details class="{kind}"><summary><span>{label}</span><bdi>{}</bdi><span>{:+} B</span></summary><div class="info">{} → {}"#,
                escape(&c.path),
                c.delta_bytes,
                size(c.before_bytes),
                size(c.after_bytes)
            )?;
            for (label, value) in [
                ("Path bytes", c.path_bytes_hex.as_ref()),
                ("BLAKE3 before", c.before_hash.as_ref()),
                ("BLAKE3 after", c.after_hash.as_ref()),
            ] {
                if let Some(v) = value {
                    write!(out, "<br>{label} <code>{}</code>", escape(v))?;
                }
            }
            if let Some(reason) = c.diff_omitted {
                write!(out, "<br>Diff unavailable · {}", escape(reason))?;
            }
            if let Some(patch) = &c.diff {
                write!(out, "<pre>")?;
                for line in patch.lines() {
                    let class = match line.as_bytes().first() {
                        Some(b'+') => "plus",
                        Some(b'-') => "minus",
                        Some(b'@') => "hunk",
                        _ => "context",
                    };
                    writeln!(out, r#"<span class="{class}">{}</span>"#, escape(line))?;
                }
                write!(out, "</pre>")?;
            }
            write!(out, "</div></details>")?;
        }
        write!(out, "</div></fieldset>")?;
    }
    write!(
        out,
        "<p>Logical sizes from two snapshots. Concurrent edits may appear. The comparison cannot identify which process made a change.</p></section>"
    )
}
