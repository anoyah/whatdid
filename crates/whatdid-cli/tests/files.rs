use std::{fs, process::Command};
use tempfile::tempdir;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_whatdid"))
}

#[test]
fn scope_diff_json_and_exit() {
    if std::env::var_os("WHATDID_FS_CHILD").is_some() {
        fs::write("outside", "private").unwrap();
        fs::write("tree/message", "after\n").unwrap();
        fs::write("tree/new", "added").unwrap();
        fs::write("tree/debug.log", "ignored").unwrap();
        fs::write("tree/cache.tmp", "excluded").unwrap();
        fs::remove_file("tree/old").unwrap();
        std::process::exit(23);
    }
    let d = tempdir().unwrap();
    let tree = d.path().join("tree");
    fs::create_dir(&tree).unwrap();
    fs::write(tree.join(".gitignore"), "*.log\n").unwrap();
    fs::write(tree.join("message"), "before\n").unwrap();
    fs::write(tree.join("old"), "12").unwrap();
    let out = cli()
        .current_dir(d.path())
        .args([
            "--json",
            "--diff",
            "--root",
            "tree",
            "--exclude",
            "*.tmp",
            "--low-overhead",
            "--",
        ])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", "scope_diff_json_and_exit"])
        .env("WHATDID_FS_CHILD", "1")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(23), "{out:?}");
    assert!(d.path().join("outside").exists());
    let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["exit_code"], 23);
    assert_eq!(r["resources"]["samples"], serde_json::json!([]));
    let f = &r["files"];
    assert_eq!(f["root"], "tree");
    assert_eq!(f["scan_errors"], 0);
    assert_eq!(f["added"], 1);
    assert_eq!(f["modified"], 1);
    assert_eq!(f["deleted"], 1);
    assert_eq!(f["delta_bytes"], 2);
    let changes = f["changes"].as_array().unwrap();
    assert_eq!(changes.len(), 3);
    assert_eq!(changes[0]["path"], "message");
    assert_eq!(changes[0]["kind"], "modified");
    assert!(
        changes[0]["diff"]
            .as_str()
            .unwrap()
            .contains("-before\n+after")
    );
    assert!(changes[1]["diff"].as_str().unwrap().contains("+added"));
    assert!(changes[2]["diff"].as_str().unwrap().contains("-12"));
    assert!(!r.to_string().contains("private"));
}

#[test]
fn invalid_root_prevents_execution() {
    let d = tempdir().unwrap();
    for args in [["--root", "absent"], ["--exclude", "!secret"]] {
        let out = cli()
            .current_dir(d.path())
            .args(args)
            .arg("nonexistent-whatdid-command")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
        assert!(
            String::from_utf8(out.stderr)
                .unwrap()
                .contains("cannot observe files")
        );
    }
}

#[cfg(unix)]
#[test]
fn human_folding_does_not_affect_json_or_pipes() {
    let d = tempdir().unwrap();
    let script = "mkdir -p out; for i in 1 2 3 4 5 6 7; do printf hi > out/$i; done; printf body";
    let out = cli()
        .current_dir(d.path())
        .args(["--files", "sh", "-c", script])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout, b"body");
    let text = String::from_utf8(out.stderr).unwrap();
    assert!(text.contains("\n\nFiles  "));
    assert!(
        text.contains("> out/ (7 files)") && text.contains("+14 B"),
        "{text}"
    );
    assert!(!text.contains("out/1"));
    let out = cli()
        .current_dir(d.path())
        .args([
            "--json",
            "--hash",
            "sh",
            "-c",
            "for i in out/*; do printf bye > $i; done",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["files"]["changes"].as_array().unwrap().len(), 7);
    assert_eq!(r["files"]["modified"], 7);
    assert!(!r.to_string().contains("bye"));
}

#[cfg(unix)]
#[test]
fn metadata_json_keeps_sorted_paths_and_exact_sizes() {
    let dir = tempdir().unwrap();
    for path in ["z", "a", "keep", "路径"] {
        fs::write(dir.path().join(path), "abc").unwrap();
    }
    let out = cli()
        .current_dir(dir.path())
        .args([
            "--files",
            "--json",
            "--",
            "sh",
            "-c",
            "mv z b && printf x > a && printf xyz >> 路径",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let files = &report["files"];
    assert_eq!(files["scan_errors"], 0);
    assert_eq!(files["delta_bytes"], 1);
    let changes = files["changes"].as_array().unwrap();
    assert_eq!(
        changes
            .iter()
            .map(|c| c["path"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["a", "b", "z", "路径"]
    );
    assert_eq!(changes[0]["before_bytes"], 3);
    assert_eq!(changes[0]["after_bytes"], 1);
    assert!(changes[1]["before_bytes"].is_null());
    assert!(changes[2]["after_bytes"].is_null());
    assert_eq!(changes[3]["after_bytes"], 6);
}

#[cfg(unix)]
#[test]
fn flags_after_command_stay_with_child() {
    let out = cli()
        .args(["--json", "printf", "%s", "--files", "--hash", "--diff"])
        .output()
        .unwrap();
    assert_eq!(out.stderr, b"--files--hash--diff");
    let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(r.get("files").is_none());
}
