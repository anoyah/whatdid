use super::*;
use whatdid_core::{ProcessSpan, Resources, Sample};

fn sample_snapshot<'a>(
    resources: &'a Resources,
    timeline: &'a Timeline,
    events: &'a [FileEvent],
) -> LiveSnapshot<'a> {
    LiveSnapshot {
        mode_label: "command",
        target_label: "cargo build",
        elapsed_ns: 4_000_000_000,
        active: true,
        status_text: "running",
        resources,
        peak_rss_bytes: Some(64 * 1024 * 1024),
        timeline: Some(timeline),
        events,
        events_dropped: 0,
        event_scan_errors: 0,
        file_watch_root: Some("."),
    }
}

fn sample_data() -> (Resources, Timeline, Vec<FileEvent>) {
    let resources = Resources {
        average_cpu_percent: Some(75.0),
        io_source: Some("macos_diskio"),
        read_bytes: Some(8192),
        write_bytes: Some(16384),
        io_elapsed_ns: Some(4_000_000_000),
        samples: (1..=4u64)
            .map(|i| Sample {
                elapsed_ns: u128::from(i) * 1_000_000_000,
                cpu_percent: Some(i as f64 * 25.0),
                rss_bytes: Some(i * 16 * 1024 * 1024),
                read_bytes: Some(i * 2048),
                write_bytes: Some(i * 4096),
            })
            .collect(),
    };
    let timeline = Timeline {
        spans: vec![
            ProcessSpan {
                id: 0,
                parent_id: None,
                pid: 100,
                name: "cargo".into(),
                first_seen_ns: 0,
                last_seen_ns: 4_000_000_000,
                missing_by_ns: None,
                span_ns: 4_000_000_000,
                cpu_ns: Some(500_000_000),
                peak_rss_bytes: Some(32 * 1024 * 1024),
                read_bytes: None,
                write_bytes: None,
            },
            ProcessSpan {
                id: 1,
                parent_id: Some(0),
                pid: 101,
                name: "rustc\x1b[31m".into(),
                first_seen_ns: 1_000_000_000,
                last_seen_ns: 3_500_000_000,
                missing_by_ns: None,
                span_ns: 3_000_000_000,
                cpu_ns: Some(1_000_000_000),
                peak_rss_bytes: Some(64 * 1024 * 1024),
                read_bytes: None,
                write_bytes: None,
            },
        ],
        scans: 5,
        peak_concurrent: Some(2),
        longest_child_ids: vec![1],
        ..Default::default()
    };
    let events = vec![
        FileEvent {
            elapsed_ns: 1_200_000_000,
            path: "src/main.rs".into(),
            path_bytes_hex: None,
            kind: FileEventKind::Modified,
            bytes: Some(1024),
            delta_bytes: 64,
        },
        FileEvent {
            elapsed_ns: 2_400_000_000,
            path: "target/debug/app".into(),
            path_bytes_hex: None,
            kind: FileEventKind::Created,
            bytes: Some(2048),
            delta_bytes: 2048,
        },
    ];
    (resources, timeline, events)
}

#[test]
fn overview_renders_charts_tree_and_events() {
    let (res, tree, events) = sample_data();
    let snap = sample_snapshot(&res, &tree, &events);
    let view = LiveView {
        tab: LiveTab::Overview,
        color: false,
        ascii: false,
        ..Default::default()
    };
    let frame = render_frame(&snap, &view, 90, 24);
    assert!(frame.contains("LIVE"), "{frame}");
    for ascii in [false, true] {
        let header = render_header(&snap, &LiveView { ascii, ..view }, 80);
        assert!(header[1].contains("q detach"));
    }
    assert!(frame.contains("CPU"), "{frame}");
    assert!(frame.contains("RSS"), "{frame}");
    assert!(frame.contains("Read/s"), "{frame}");
    assert!(frame.contains("Write/s"), "{frame}");
    assert!(frame.contains("cargo [100]"), "{frame}");
    assert!(frame.contains("target/debug/app"), "{frame}");
    assert!(
        !frame.contains("\x1b[31m"),
        "untrusted ANSI leaked: {frame}"
    );
}

#[test]
fn processes_and_files_tabs_respect_scroll_and_ascii() {
    let (res, tree, events) = sample_data();
    let snap = sample_snapshot(&res, &tree, &events);
    let proc_view = LiveView {
        tab: LiveTab::Processes,
        scroll: 1,
        ascii: true,
        color: false,
        paused: false,
    };
    let proc_frame = render_frame(&snap, &proc_view, 80, 16);
    assert!(proc_frame.is_ascii(), "{proc_frame}");
    assert!(proc_frame.contains("rustc"), "{proc_frame}");

    let file_view = LiveView {
        tab: LiveTab::Files,
        scroll: 0,
        ascii: true,
        color: false,
        paused: true,
    };
    let file_frame = render_frame(&snap, &file_view, 80, 16);
    assert!(file_frame.is_ascii(), "{file_frame}");
    assert!(file_frame.contains("PAUSED"), "{file_frame}");
    assert!(file_frame.contains("+ NEW"), "{file_frame}");
    assert!(file_frame.contains("~ MOD"), "{file_frame}");
}

#[test]
fn overview_chart_rows_align_on_same_axis() {
    let (res, tree, events) = sample_data();
    let snap = sample_snapshot(&res, &tree, &events);
    let view = LiveView {
        tab: LiveTab::Overview,
        color: false,
        ascii: false,
        ..Default::default()
    };
    let frame = render_frame(&snap, &view, 90, 24);
    let chart_lines: Vec<&str> = ["CPU     ", "RSS     ", "Read/s  ", "Write/s "]
        .into_iter()
        .map(|prefix| {
            frame
                .lines()
                .find(|l| l.starts_with(prefix))
                .unwrap_or_else(|| panic!("missing chart row {prefix}: {frame}"))
        })
        .collect();
    let max_cols: Vec<Option<usize>> = chart_lines
        .iter()
        .map(|line| line.find("max ").map(|i| line[..i].width()))
        .collect();
    assert!(
        max_cols.windows(2).all(|w| w[0] == w[1]),
        "misaligned max columns {max_cols:?}:\n{}",
        chart_lines.join("\n")
    );
    assert!(
        chart_lines.iter().all(|l| l.width() == 90),
        "expected full-width aligned chart rows:\n{}",
        chart_lines.join("\n")
    );
}

#[test]
fn live_frame_fits_narrow_and_tiny_terminals() {
    let (res, tree, events) = sample_data();
    let snap = sample_snapshot(&res, &tree, &events);
    for tab in [LiveTab::Overview, LiveTab::Processes, LiveTab::Files] {
        for ascii in [false, true] {
            for width in [16, 24, 40, 80, 120] {
                let view = LiveView {
                    tab,
                    ascii,
                    color: false,
                    ..Default::default()
                };
                let frame = render_frame(&snap, &view, width, 12);
                assert!(frame.lines().count() <= 12);
                assert!(
                    frame.lines().all(|l| l.width() <= width),
                    "tab={tab:?} ascii={ascii} width={width}:\n{frame}"
                );
            }
        }
    }
}
