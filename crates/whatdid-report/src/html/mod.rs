//! Streaming offline report. Only trusted markup and numeric geometry enter attributes.
mod charts;
mod sections;
#[cfg(test)]
mod tests;

use super::{bytes, duration};
use std::io::{self, Write};
use whatdid_core::Report;

fn escape(s: &str) -> String {
    let mut html = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => html.push_str("&amp;"),
            '<' => html.push_str("&lt;"),
            '>' => html.push_str("&gt;"),
            '"' => html.push_str("&quot;"),
            '\'' => html.push_str("&#39;"),
            '\t' | '\n' => html.push(c),
            c if c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') => {
                html.extend(c.escape_default())
            }
            _ => html.push(c),
        }
    }
    html
}

fn time(v: Option<u64>) -> String {
    v.map_or_else(|| "N/A".into(), |n| duration(n.into()))
}

fn cpu(v: Option<f64>) -> String {
    v.filter(|n| n.is_finite())
        .map_or_else(|| "N/A".into(), |n| format!("{n:.1}%"))
}

pub fn write(out: &mut dyn Write, r: &Report) -> io::Result<()> {
    let version = env!("CARGO_PKG_VERSION");
    let class = if r.exit_code == 0 { "ok" } else { "bad" };
    let status = match r.signal {
        Some(sig) => format!("Signal {sig} · Exit {}", r.exit_code),
        None => format!("Exit {}", r.exit_code),
    };
    write!(
        out,
        r##"<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>whatdid · {status} · {}</title><style>{}</style></head>
<body id="top"><header><nav aria-label="Report sections">
<a class="brand" href="#top"><svg aria-hidden="true" viewBox="0 0 32 32"><rect width="32" height="32" rx="8" fill="currentColor"/><path d="M7 11l5 5-5 5m8 0h10" fill="none" stroke="white" stroke-width="2.5"/></svg>whatdid</a>
<a href="#resources">Resources</a>"##,
        duration(r.elapsed_ns),
        include_str!("report.css")
    )?;
    if r.processes.is_some() {
        write!(out, r##"<a href="#processes">Processes</a>"##)?;
    }
    if r.files.is_some() {
        write!(out, r##"<a href="#files">Files</a>"##)?;
    }
    write!(
        out,
        r#"</nav></header><main><div class="title"><h1>Execution report</h1><strong class="status {class}">{status}</strong></div>
    <dl class="metrics">"#
    )?;
    for (label, value) in [
        ("Wall time", duration(r.elapsed_ns)),
        ("Average CPU", cpu(r.resources.average_cpu_percent)),
        ("Peak RSS", bytes(r.usage.peak_memory_bytes)),
        (
            "CPU time",
            time(
                r.usage
                    .user_cpu_ns
                    .zip(r.usage.system_cpu_ns)
                    .and_then(|(a, b)| a.checked_add(b)),
            ),
        ),
    ] {
        write!(out, "<div><dt>{label}</dt><dd>{value}</dd></div>")?;
    }
    write!(out, "</dl>")?;
    charts::render(out, r)?;
    if let Some(tree) = &r.processes {
        sections::processes(out, tree, r.elapsed_ns)?;
    }
    if let Some(files) = &r.files {
        sections::files(out, files)?;
    }
    write!(
        out,
        r##"</main><footer><span>whatdid v{version} · Offline report</span><a href="#top">Back to top ↑</a></footer></body></html>"##
    )
}
