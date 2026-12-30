use serde_json::Value;
use std::{process::Command, thread::sleep, time::Duration};
fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_whatdid"))
}

#[test]
fn family() {
    let exe = std::env::current_exe().unwrap();
    let spawn = |role: &str| {
        Command::new(&exe)
            .args(["--exact", "family"])
            .env("WHATDID_ROLE", role)
            .spawn()
            .unwrap()
    };
    match std::env::var("WHATDID_ROLE").as_deref() {
        Ok("leaf") => sleep(Duration::from_millis(650)),
        Ok("sibling") => sleep(Duration::from_millis(850)),
        Ok("branch") => {
            let mut child = spawn("leaf");
            assert!(child.wait().unwrap().success());
        }
        Ok("root") => {
            let mut branch = spawn("branch");
            let mut sibling = spawn("sibling");
            std::fs::write("observed", "ok").unwrap();
            assert!(branch.wait().unwrap().success());
            assert!(sibling.wait().unwrap().success());
            sleep(Duration::from_millis(200));
            std::process::exit(17);
        }
        _ => {
            let dir = tempfile::tempdir().unwrap();
            let out = cli()
                .current_dir(dir.path())
                .args(["--all", "--json", "--"])
                .arg(exe)
                .args(["--exact", "family"])
                .env("WHATDID_ROLE", "root")
                .env("SECRET", "unreported-value")
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(17), "{out:?}");
            let r: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(r["files"]["added"], 1);
            assert_eq!(r["exit_code"], 17);
            assert!(!r.to_string().contains("unreported-value"));
            let t = &r["processes"];
            let spans = t["spans"].as_array().unwrap();
            assert_eq!(spans.len(), 4, "{t}");
            assert_eq!(spans[0]["span_ns"], r["elapsed_ns"]);
            assert!(spans[0]["parent_id"].is_null());
            assert_eq!(spans.iter().filter(|p| p["parent_id"] == 0).count(), 2);
            assert!(
                spans
                    .iter()
                    .any(|p| p["parent_id"].as_u64().is_some_and(|id| id > 0))
            );
            assert_eq!(t["peak_concurrent"], 4);
            assert!(t["sampled_cpu_ns"].is_u64());
            let ranks = t["longest_child_ids"].as_array().unwrap();
            assert_eq!(ranks.len(), 3);
            let lengths = ranks
                .iter()
                .map(|id| {
                    spans[id.as_u64().unwrap() as usize]["span_ns"]
                        .as_u64()
                        .unwrap()
                })
                .collect::<Vec<_>>();
            assert!(lengths.windows(2).all(|w| w[0] >= w[1]));
            for p in &spans[1..] {
                assert!(p["span_ns"].as_u64().unwrap() > 0);
                assert!(p["last_seen_ns"].as_u64() >= p["first_seen_ns"].as_u64());
                assert!(p["missing_by_ns"].as_u64() > p["last_seen_ns"].as_u64());
            }
        }
    }
}

#[test]
fn mode_conflicts() {
    for flag in ["--all", "--processes"] {
        let out = cli()
            .args([flag, "--low-overhead", "missing-exe"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
    }
}

#[cfg(unix)]
#[test]
fn process_pipes_and_private_arguments() {
    let out = cli()
        .args([
            "--processes",
            "--ascii",
            "sh",
            "-c",
            "printf output; sleep 0.35 & wait",
            "private-arg",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout, b"output");
    let text = String::from_utf8(out.stderr).unwrap();
    assert!(text.is_ascii() && !text.contains("private-arg"));
    assert!(text.contains("\n\nProcesses") && text.contains("Process [PID]"));
    assert!(
        text.contains("Processes") && text.contains("sleep") && text.contains("Longest"),
        "{text}"
    );
}

#[cfg(unix)]
#[test]
fn short_command_has_a_root_and_no_invented_children() {
    let out = cli()
        .args(["--json", "--processes", "true"])
        .output()
        .unwrap();
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    let spans = r["processes"]["spans"].as_array().unwrap();
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0]["span_ns"], r["elapsed_ns"]);
    assert!(r.get("files").is_none());
    let out = cli()
        .args(["--json", "printf", "%s", "--processes", "--all"])
        .output()
        .unwrap();
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(r.get("processes").is_none());
    assert_eq!(out.stderr, b"--processes--all");
}
