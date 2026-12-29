use super::*;
use whatdid_core::{ProcessSpan, Resources, Sample, Timeline};

fn empty() -> Report {
    Report {
        exit_code: 0,
        signal: None,
        elapsed_ns: 1_000_000_000,
        usage: Default::default(),
        resources: Resources::default(),
        processes: None,
        files: None,
    }
}

fn render(r: &Report) -> String {
    let mut buf = Vec::new();
    write(&mut buf, r).unwrap();
    String::from_utf8(buf).unwrap()
}

#[test]
fn missing_measurements_and_signal() {
    let mut r = empty();
    r.exit_code = 130;
    r.signal = Some(2);
    let s = render(&r);
    assert!(s.contains("Signal 2 · Exit 130"));
    assert!(s.contains("<dt>Peak RSS</dt><dd>N/A</dd>"));
    assert!(s.contains("No periodic measurements"));
    assert!(!s.contains("<circle"));
    assert!(!s.contains("href=\"#files\""));
    assert!(!s.contains("href=\"#processes\""));
    assert!(!s.contains("NaN"));
}

#[test]
fn actual_time_spacing_gaps_and_transfer_rates() {
    let mut r = empty();
    for (at, cpu, read) in [
        (100, Some(50.), 100),
        (300, None, 200),
        (800, Some(100.), 500),
    ] {
        r.resources.samples.push(Sample {
            elapsed_ns: at * 1_000_000,
            cpu_percent: cpu,
            rss_bytes: Some(4096),
            read_bytes: Some(read),
            write_bytes: None,
        });
    }
    let s = render(&r);
    let cpu = s
        .split_once("class=\"track cpu\"")
        .unwrap()
        .1
        .split_once("</svg>")
        .unwrap()
        .0;
    assert!(cpu.contains("cx=\"100.00\"") && cpu.contains("cx=\"800.00\""));
    assert!(!cpu.contains("<line"));
    assert!(s.contains("500 B/s") && s.contains("600 B/s"));
    assert!(s.contains("Insufficient samples"));
}

#[test]
fn shared_timeline_and_untrusted_name() {
    let mut r = empty();
    r.processes = Some(Timeline {
        spans: (0..2)
            .map(|id| ProcessSpan {
                id,
                parent_id: (id != 0).then_some(0),
                pid: id as u32 + 9,
                name: "</bdi><script>x</script>&".into(),
                first_seen_ns: 250_000_000 * id as u128,
                last_seen_ns: 750_000_000,
                missing_by_ns: None,
                span_ns: if id == 0 { 1_000_000_000 } else { 500_000_000 },
                cpu_ns: None,
                peak_rss_bytes: None,
                read_bytes: None,
                write_bytes: None,
            })
            .collect(),
        longest_child_ids: vec![1],
        truncated: true,
        ..Default::default()
    });
    let s = render(&r);
    assert!(s.contains("left:25.00000%;width:50.00000%"));
    assert!(s.contains("Parent PID 9") && s.contains("Process limit reached"));
    assert!(s.contains("&lt;script&gt;x&lt;/script&gt;&amp;"));
    assert!(!s.contains("<script"));
}

#[test]
fn terminal_path_is_safe_and_bounded() {
    assert_eq!(
        crate::html_notice("run.html", 80, false, false),
        "HTML → run.html"
    );
    let s = crate::html_notice("a\x1b[31m\n路径.html", 14, true, false);
    assert!(s.is_ascii() && !s.contains(['\n', '\x1b']) && s.len() <= 14);
}
