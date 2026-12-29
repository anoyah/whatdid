use super::*;
use whatdid_core::ProcessReading;

fn scan(rows: &[(u32, u32, u64, u64)]) -> ProcessScan {
    ProcessScan {
        readings: rows
            .iter()
            .map(|&(pid, parent, birth, n)| ProcessReading {
                pid,
                parent,
                birth,
                name: format!("p{pid}"),
                counters: Counters {
                    cpu_ns: Some(n),
                    rss_bytes: Some(n),
                    read_bytes: Some(n),
                    write_bytes: Some(n),
                },
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn overlap_and_aggregation() {
    let mut t = Tracker::new(1, "root".into());
    t.record(10, scan(&[(1, 0, 1, 5), (2, 1, 2, 25), (3, 2, 3, 10)]));
    t.record(30, scan(&[(1, 0, 1, 20), (2, 1, 2, 30)]));
    t.record(60, scan(&[(1, 0, 1, 21)]));
    let result = t.finish(
        70,
        Counters {
            cpu_ns: Some(25),
            ..Default::default()
        },
        true,
    );
    assert_eq!(result.peak_concurrent, Some(3));
    assert_eq!(result.peak_rss_sum_bytes, Some(50));
    assert_eq!(result.sampled_cpu_ns, Some(65));
    assert_eq!(result.read_bytes, Some(61));
    assert_eq!(result.write_bytes, Some(61));
    assert_eq!(result.spans[0].span_ns, 70);
    assert_eq!(result.spans[1].span_ns, 50);
    assert_eq!(result.spans[2].parent_id, Some(1));
    assert_eq!(result.spans[2].span_ns, 20);
    assert_eq!(result.longest_child_ids, [1, 2]);
}

#[test]
fn partial_scan_and_recycled_pid() {
    let mut t = Tracker::new(1, "root".into());
    t.record(1, scan(&[(1, 0, 1, 1), (2, 1, 2, 3)]));
    t.record(2, ProcessScan::default());
    let mut next = scan(&[(1, 0, 1, 1), (2, 1, 9, 5)]);
    next.incomplete = true;
    t.record(5, next);
    let result = t.finish(8, Counters::default(), false);
    assert_eq!(result.incomplete_scans, 2);
    assert_eq!(result.spans.len(), 3);
    assert_eq!(result.spans[1].missing_by_ns, Some(5));
    assert_eq!(result.spans[2].missing_by_ns, None);
    assert_eq!(result.spans[2].span_ns, 3);
    assert_eq!(result.read_bytes, None);
}

#[test]
fn unavailable_counters_remain_unknown() {
    let mut t = Tracker::new(1, "root".into());
    let mut data = scan(&[(1, 0, 1, 10), (2, 1, 2, 1)]);
    data.readings[1].counters = Counters::default();
    t.record(10, data);
    let r = t.finish(20, Counters::default(), true);
    assert_eq!(r.peak_rss_sum_bytes, None);
    assert_eq!(r.sampled_cpu_ns, None);
    assert_eq!(r.read_bytes, None);
    assert_eq!(r.spans[1].cpu_ns, None);
}

#[test]
fn history_and_ranking_are_bounded() {
    let mut t = Tracker::new(1, "root".into());
    for i in 2..=PROCESS_LIMIT + 2 {
        t.record(i as u128, scan(&[(1, 0, 1, 1), (i as u32, 1, i as u64, 2)]));
    }
    let r = t.finish(5000, Counters::default(), true);
    assert_eq!(r.spans.len(), PROCESS_LIMIT);
    assert!(r.truncated);
    assert_eq!(r.longest_child_ids.len(), 3);
}
