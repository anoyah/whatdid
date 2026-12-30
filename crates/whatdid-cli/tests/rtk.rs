#![cfg(feature = "history")]

use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn cli(dir: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_whatdid"));
    cmd.current_dir(dir)
        .env("WHATDID_HISTORY_DB", dir.join("history.db"))
        .env("PATH", dir)
        .env("HOME", dir)
        .env("CODEX_HOME", dir.join("codex-user"));
    cmd
}

fn json_output(dir: &Path, args: &[&str]) -> Value {
    let result = cli(dir).args(args).output().unwrap();
    assert!(
        result.status.success(),
        "{:?}",
        String::from_utf8_lossy(&result.stderr)
    );
    serde_json::from_slice(&result.stdout).unwrap()
}

#[test]
fn codex_counts_shared_hook_file_once_but_distinct_files_twice() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let user = root.join(".codex");
    let repo = root.join("repo");
    let config =
        json!({"hooks":{"PreToolUse":[{"hooks":[{"command":"rtk hook codex"}]}]}}).to_string();
    for dir in [&user, &repo.join(".codex")] {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("hooks.json"), &config).unwrap();
    }
    for (cwd, project) in [(root, 0), (repo.as_path(), 1)] {
        let out = cli(cwd)
            .env("CODEX_HOME", &user)
            .args(["track", "rtk"])
            .output()
            .unwrap();
        assert!(out.status.success());
        let status: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            status["rtk_hook_declarations"]["codex"],
            json!({"user":1,"project":project,"multiple":project==1})
        );
    }
}

#[test]
fn client_rewrites_keep_one_invocation_and_preserve_rtk_hooks() {
    for (client, folder, group) in [
        ("codex", ".codex", "hooks"),
        ("antigravity", ".agents", "rtk"),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let hooks = root.join(folder).join("hooks.json");
        fs::create_dir(root.join(folder)).unwrap();
        let old = json!({"matcher":"Bash|run_command","hooks":[{"type":"command","command":format!("/usr/bin/rtk hook {client}")}]});
        fs::write(&hooks, json!({(group):{"PreToolUse":[old]}}).to_string()).unwrap();
        for _ in 0..2 {
            assert!(
                cli(root)
                    .args(["track", "install", client])
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
        }
        let config: Value = serde_json::from_slice(&fs::read(hooks).unwrap()).unwrap();
        assert_eq!(config[group]["PreToolUse"][0], old);
        let status = json_output(root, &["track", "rtk"]);
        assert_eq!(status["found_on_path"], false);
        assert_eq!(status["rtk_hook_declarations"][client]["project"], 1);
        let rules = &config[if client == "codex" {
            "hooks"
        } else {
            "whatdid"
        }];
        let pre = rules["PreToolUse"].as_array().unwrap();
        assert_eq!(pre.len(), if client == "codex" { 2 } else { 1 });
        let project = pre.last().unwrap()["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .split_whitespace()
            .next_back()
            .unwrap();
        for (phase, command) in [
            ("PreToolUse", "rtk git status"),
            ("PostToolUse", "git status"),
            ("PostToolUse", "rtk git status"),
        ] {
            let payload = if client == "codex" {
                json!({"tool_name":"Bash","session_id":"s","tool_use_id":"t","hook_event_name":phase,"tool_input":{"command":command}})
            } else {
                json!({"hookEventName":phase,"conversationId":"s","toolCall":{"name":"run_command","id":"t","args":{"CommandLine":command}}})
            };
            let mut child = cli(root)
                .args(["track", "hook", client, project])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            writeln!(child.stdin.take().unwrap(), "{payload}").unwrap();
            let result = child.wait_with_output().unwrap();
            assert!(result.status.success());
            assert_eq!(
                serde_json::from_slice::<Value>(&result.stdout).unwrap(),
                json!({})
            );
        }
        let list = json_output(root, &["track", "list"]);
        let session = list[0]["session"].as_str().unwrap();
        let report = json_output(root, &["track", "report", session, "--json", "--rtk"]);
        assert_eq!(report["commands"]["calls"], 1);
        assert_eq!(report["commands"]["paired"], 1);
        assert_eq!(report["top_programs"], json!([["git", 1]]));
        assert_eq!(report["rtk_project"]["status"], "not_found");
    }
}

#[cfg(unix)]
#[test]
fn gain_is_explicit_project_only_bounded_and_never_replays_the_command() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let exe = root.join("rtk");
    fs::write(&exe,r#"#!/bin/sh
case "$*" in
  --version) echo 'rtk 1.4.0' ;;
  'gain --project --format json')
    echo gain >> probes
    if [ -f hang ]; then exec /bin/sleep 10; fi
    if [ -f broken ]; then echo '["private-arg"]'; exit 0; fi
    echo '{"summary":{"total_commands":12,"total_input":100,"total_output":40,"total_saved":60,"avg_savings_pct":60.0,"extra":"private-arg"}}' ;;
  'git status') echo run >> runs ;;
  *) exit 9 ;;
esac
"#).unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o755)).unwrap();
    let before = json_output(root, &["track", "before", "--", "rtk", "git", "status"]);
    let id = before["run_id"].to_string();
    let full = json_output(root, &["track", "report", "--baseline", &id, "--json"]);
    assert!(full.get("rtk_project").is_none());
    assert!(!root.join("probes").exists());
    let args = ["track", "report", "--baseline", &id, "--json", "--rtk"];
    let task = json_output(root, &args);
    assert_eq!(task["rtk_project"]["summary"]["total_saved"], 60);
    assert_eq!(task["resources"]["runs"], 1);
    assert!(!task.to_string().contains("private-arg"));
    assert_eq!(fs::read_to_string(root.join("probes")).unwrap(), "gain\n");
    assert_eq!(fs::read_to_string(root.join("runs")).unwrap(), "run\n");
    let compact = json_output(
        root,
        &["track", "report", "--baseline", &id, "--rtk", "--ai"],
    );
    assert_eq!(compact["rtk_project"]["saved_tokens"], 60);
    assert!(compact.to_string().len() < task.to_string().len());
    let other = cli(root)
        .args(["track", "after", &id, "--", "rtk", "cargo", "test"])
        .output()
        .unwrap();
    assert!(!other.status.success());
    assert!(String::from_utf8_lossy(&other.stderr).contains("baseline program differs"));
    fs::write(root.join("broken"), "").unwrap();
    assert_eq!(
        json_output(root, &args)["rtk_project"]["status"],
        "unavailable"
    );
    fs::write(root.join("hang"), "").unwrap();
    let start = std::time::Instant::now();
    assert_eq!(
        json_output(root, &args)["rtk_project"]["status"],
        "unavailable"
    );
    assert!(start.elapsed().as_secs() < 8);
}
