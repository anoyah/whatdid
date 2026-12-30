//! Bounded summaries independent of sample, process and file counts.
use serde_json::{Value, json};
use whatdid_core::history::ToolEvent;
use whatdid_core::{Report, session::SessionSummary};

pub fn timeline(events: &[ToolEvent], runs: &[(i64, Option<i64>)]) -> Value {
    let calls:Vec<_>=events.iter().map(|e|{
        let gap=e.post_ms.zip(e.pre_ms).and_then(|(post,pre)|post.checked_sub(pre)).filter(|v|*v>=0);
        json!({"program":e.program,"client":e.client,"pre_ms":e.pre_ms,"post_ms":e.post_ms,"hook_interval_ms":gap,"exit_code":e.exit_code})
    }).collect();
    let checkpoints: Vec<_> = runs
        .iter()
        .map(|(id, before)| json!({"run_id":id,"baseline_id":before}))
        .collect();
    json!({"recent_calls":calls,"recent_checkpoints":checkpoints})
}

#[test]
fn unavailable_is_not_zero() {
    let result = run(&Report {
        exit_code: 0,
        signal: None,
        elapsed_ns: 1,
        usage: Default::default(),
        resources: Default::default(),
        files: None,
        processes: None,
    });
    for key in ["peak_memory_bytes", "read_bytes", "files", "processes"] {
        assert!(result.get(key).unwrap().is_null());
    }
}

pub fn run(r: &Report) -> Value {
    let io = &r.resources;
    json!({
        "exit_code":r.exit_code,"signal":r.signal,"elapsed_ns":r.elapsed_ns,
        "user_cpu_ns":r.usage.user_cpu_ns,"system_cpu_ns":r.usage.system_cpu_ns,
        "peak_memory_bytes":r.usage.peak_memory_bytes,
        "io_source":io.io_source,"read_bytes":io.read_bytes,"write_bytes":io.write_bytes,
        "io_elapsed_ns":io.io_elapsed_ns,
        "files":r.files.as_ref().map(|f|json!({
            "added":f.added,"modified":f.modified,"deleted":f.deleted,
            "delta_bytes":f.delta_bytes,"scan_errors":f.scan_errors
        })),
        "processes":r.processes.as_ref().map(|p|json!({
            "observed":p.spans.len(),"peak_concurrent":p.peak_concurrent,
            "scans":p.scans,"incomplete_scans":p.incomplete_scans,"truncated":p.truncated
        }))
    })
}

pub fn session(s: &SessionSummary) -> Value {
    json!({"files_changed":s.files_changed,"lines_added":s.lines_added,"lines_removed":s.lines_removed,
        "unknown_line_counts":s.files.iter().filter(|f|f.lines_added.is_none() || f.lines_removed.is_none()).count(),
        "git":s.git.as_ref().map(|g|json!({
            "staged":g.staged_count,"unstaged":g.unstaged_count,"untracked":g.untracked_count,
            "conflicts":g.conflict_count,"truncated":g.truncated
        }))
    })
}
