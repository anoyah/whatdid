use super::{bytes, cpu, duration, time};
use crate::rates;
use std::io::{self, Write};
use whatdid_core::Report;

fn transfer(rate: Option<f64>) -> String {
    rate.map_or_else(
        || "N/A".into(),
        |n| format!("{}/s", bytes(Some(n.round() as u64))),
    )
}

fn chart(
    out: &mut dyn Write,
    r: &Report,
    label: &str,
    kind: &str,
    values: &[Option<f64>],
    format: fn(Option<f64>) -> String,
) -> io::Result<()> {
    let valid = values.iter().flatten().copied().filter(|n| n.is_finite());
    let max = valid.clone().reduce(f64::max);
    write!(
        out,
        r#"<div class="track {kind}"><div><b>{label}</b><small>Max {}</small></div>"#,
        format(max)
    )?;
    if valid.count() < 2 {
        return write!(out, r#"<p>Insufficient samples</p></div>"#);
    }
    let scale = max
        .unwrap_or_default()
        .max(if kind == "cpu" { 100.0 } else { 1.0 });
    write!(
        out,
        r#"<svg class="plot" aria-label="{label} over time" role="img" viewBox="0 0 1000 100" preserveAspectRatio="none">"#
    )?;
    let mut previous = None;
    for (p, n) in r.resources.samples.iter().zip(values) {
        let Some(v) = n.filter(|v| v.is_finite()) else {
            previous = None;
            continue;
        };
        let x = (p.elapsed_ns as f64 / r.elapsed_ns.max(1) as f64).clamp(0., 1.) * 1000.;
        let y = 94. - 88. * (v / scale).clamp(0., 1.);
        if let Some((px, py)) = previous {
            write!(
                out,
                r#"<path d="M{px:.2} 96 V{py:.2} L{x:.2} {y:.2} V96Z"/><line x1="{px:.2}" y1="{py:.2}" x2="{x:.2}" y2="{y:.2}"/>"#
            )?;
        }
        write!(
            out,
            r#"<circle cx="{x:.2}" cy="{y:.2}" r="2.4"><title>{} · {}</title></circle>"#,
            duration(p.elapsed_ns),
            format(Some(v))
        )?;
        previous = Some((x, y));
    }
    write!(out, "</svg></div>")
}

pub(super) fn render(out: &mut dyn Write, r: &Report) -> io::Result<()> {
    let resources = &r.resources;
    let samples = &resources.samples;
    let count = samples.len();
    write!(
        out,
        r#"<section id="resources"><h2>Resource usage <span>{count} samples</span></h2>
    <p class="stats"><span>User {}</span><span>System {}</span><span>Read {}</span><span>Write {}</span></p>"#,
        time(r.usage.user_cpu_ns),
        time(r.usage.system_cpu_ns),
        bytes(resources.read_bytes),
        bytes(resources.write_bytes)
    )?;
    if resources.io_elapsed_ns.is_some_and(|at| at < r.elapsed_ns) {
        write!(
            out,
            r#"<p class="warning">I/O counters stop at {}. Final totals unavailable.</p>"#,
            duration(resources.io_elapsed_ns.unwrap_or_default())
        )?;
    }
    if resources.io_source == Some("windows_process_io") {
        write!(out, "<p>Windows transfer counts include non-disk I/O.</p>")?;
    }
    let reads = rates(samples, true);
    let writes = rates(samples, false);
    if count < 2 {
        let message = if resources.io_source.is_none() {
            "No periodic measurements are available."
        } else {
            "At least two samples are needed for a trend."
        };
        write!(out, r#"<p class="empty">{message}</p>"#)?;
    } else {
        write!(out, r#"<div class="tracks">"#)?;
        chart(
            out,
            r,
            "CPU",
            "cpu",
            &samples.iter().map(|s| s.cpu_percent).collect::<Vec<_>>(),
            cpu,
        )?;
        chart(
            out,
            r,
            "Resident memory",
            "rss",
            &samples
                .iter()
                .map(|s| s.rss_bytes.map(|n| n as f64))
                .collect::<Vec<_>>(),
            |n| bytes(n.map(|v| v as u64)),
        )?;
        chart(out, r, "Read rate", "read", &reads, transfer)?;
        chart(out, r, "Write rate", "write", &writes, transfer)?;
        write!(
            out,
            r#"<div class="axis"><span>0 s</span><span>{}</span><span>{}</span></div></div>
        <p>Direct process · One busy core is 100%. Each row has its own scale. Gaps indicate missing observations.</p>"#,
            duration(r.elapsed_ns / 2),
            duration(r.elapsed_ns)
        )?;
    }
    if count > 0 {
        write!(
            out,
            r#"<details><summary>Sample values</summary><div class="scroll"><table><thead><tr><th>Time</th><th>CPU</th><th>RSS</th><th>Read rate</th><th>Write rate</th></tr></thead><tbody>"#
        )?;
        for (i, p) in samples.iter().enumerate() {
            write!(
                out,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                duration(p.elapsed_ns),
                cpu(p.cpu_percent),
                bytes(p.rss_bytes),
                transfer(reads[i]),
                transfer(writes[i])
            )?;
        }
        write!(out, "</tbody></table></div></details>")?;
    }
    write!(out, "</section>")
}
