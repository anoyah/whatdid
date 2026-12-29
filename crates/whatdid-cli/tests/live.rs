use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_whatdid"))
}

#[test]
fn live_conflicts_with_json_and_low_overhead() {
    let json = bin()
        .args(["--live", "--json", "--", "true"])
        .output()
        .unwrap();
    assert_eq!(json.status.code(), Some(2));

    let low = bin()
        .args(["--live", "--low-overhead", "--", "true"])
        .output()
        .unwrap();
    assert_eq!(low.status.code(), Some(2));
}

#[test]
fn watch_rejects_invalid_pid_and_unsupported_modes() {
    for args in [
        ["--watch", "--pid", "0"],
        ["--watch", "--files", "--hash"],
        ["--watch", "--files", "--diff"],
    ] {
        assert_eq!(bin().args(args).output().unwrap().status.code(), Some(2));
    }
}

#[test]
fn watch_requires_target_and_rejects_command() {
    let empty = bin().args(["--watch"]).output().unwrap();
    assert_eq!(empty.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&empty.stderr).contains("--watch requires"),
        "{}",
        String::from_utf8_lossy(&empty.stderr)
    );

    let with_cmd = bin()
        .args(["--watch", "--files", "--", "echo", "hi"])
        .output()
        .unwrap();
    assert_eq!(with_cmd.status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn live_non_tty_falls_back_cleanly() {
    let out = bin()
        .args(["--live", "--", "sh", "-c", "printf hello; exit 7"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(7));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "hello");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("requires a terminal"), "{stderr}");
    assert!(stderr.contains("exit 7"), "{stderr}");
}

#[cfg(unix)]
#[test]
fn watch_unavailable_pid_does_not_invent_a_timeline() {
    let out = bin()
        .args(["--watch", "--json", "--pid", "2147483647"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
    assert!(String::from_utf8_lossy(&out.stderr).contains("unavailable"));
}

#[cfg(unix)]
#[test]
fn watch_pid_observes_short_lived_process_and_emits_json() {
    let mut child = Command::new("sh")
        .args(["-c", "sleep 0.25"])
        .spawn()
        .unwrap();
    let pid = child.id().to_string();
    let out = bin()
        .args(["--watch", "--pid", &pid, "--json"])
        .output()
        .unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "observed child should exit cleanly");
    assert_eq!(out.status.code(), Some(0));
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(val["exit_code"], 0);
    assert!(val["elapsed_ns"].as_u64().unwrap() > 0);
    assert!(!val["processes"]["spans"].as_array().unwrap().is_empty());
    assert_eq!(val["processes"]["spans"][0]["pid"], child.id());
}

#[cfg(unix)]
#[test]
fn watch_pid_with_files_saves_html_report() {
    let dir = tempfile::tempdir().unwrap();
    let html_path = dir.path().join("watch.html");
    let watch_dir = dir.path().join("observed");
    std::fs::create_dir(&watch_dir).unwrap();
    let target_file = watch_dir.join("note.txt");
    let cmd = format!(
        "sleep 0.15; printf hi > '{}'; sleep 0.35",
        target_file.display()
    );
    let mut child = Command::new("sh").args(["-c", &cmd]).spawn().unwrap();
    let pid = child.id().to_string();
    let out = bin()
        .args([
            "--watch",
            "--pid",
            &pid,
            "--root",
            watch_dir.to_str().unwrap(),
            "--html",
            html_path.to_str().unwrap(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(out.status.code(), Some(0));
    let val: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(val["files"]["mode"], "events");
    assert_eq!(val["files"]["dropped_events"], 0);
    let html = std::fs::read_to_string(&html_path).unwrap();
    assert!(html.contains("<!doctype html>") || html.contains("<!DOCTYPE html>"));
    assert!(!html.contains("<script"));
}
