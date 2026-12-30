#![cfg(feature = "history")]
use serde_json::{Value, json};
use std::{
    fs,
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn cli(root: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_whatdid"));
    c.current_dir(root)
        .env("WHATDID_HISTORY_DB", root.join("test.db"));
    c
}
fn track(root: &Path, args: &[&str]) -> Value {
    let out = cli(root).arg("track").args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{:?}",
        String::from_utf8_lossy(&out.stderr)
    );
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn git_counts_and_performance_bracket_a_real_edit() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("repo");
    fs::create_dir(&root).unwrap();
    let Ok(status) = Command::new("git")
        .current_dir(&root)
        .args(["init", "-q"])
        .status()
    else {
        return;
    };
    assert!(status.success());
    let measure = |args: &[&str]| {
        let out = cli(&root)
            .env("WHATDID_HISTORY_DB", tmp.path().join("history.db"))
            .arg("track")
            .args(args)
            .args(["--", "git", "status", "--short"])
            .output()
            .unwrap();
        assert!(out.status.success());
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let before = measure(&["before"]);
    fs::write(root.join("app.rs"), "fn main() {}\n").unwrap();
    let after = measure(&["after", &before["run_id"].to_string()]);
    assert_eq!(after["baseline_git"]["files_changed"], 0);
    assert_eq!(after["git"]["files_changed"], 1);
    assert_eq!(after["git"]["lines_added"], 1);
    assert!(after["metrics"][0]["delta"].is_number());
    let output = cli(&root)
        .env("WHATDID_HISTORY_DB", tmp.path().join("history.db"))
        .args([
            "track",
            "report",
            "--baseline",
            &before["run_id"].to_string(),
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{:?}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["checkpoint_count_delta"]["lines_added"], 1);
    assert_eq!(report["current_worktree"]["files_changed"], 1);
    assert_eq!(report["resources"]["runs"], 2);
    assert_eq!(report["compared"], 1);
    assert!(!report.to_string().contains("app.rs"));
}
fn send(root: &Path, args: &[&str], event: Value) -> Value {
    let mut child = cli(root)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(child.stdin.take().unwrap(), "{event}").unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    serde_json::from_slice(&out.stdout).unwrap()
}

fn install(root: &Path, client: &str, dir: &str, group: &str) -> String {
    let path = root.join(dir).join("hooks.json");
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
    let doc: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    for phase in ["PreToolUse", "PostToolUse"] {
        assert_eq!(doc[group][phase].as_array().unwrap().len(), 1);
    }
    doc[group]["PreToolUse"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap()
        .split_whitespace()
        .next_back()
        .unwrap()
        .into()
}

#[test]
fn list_all_works_outside_tracked_projects() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    assert_eq!(track(root, &["list", "--all"]), json!([]));
    let mut keys = Vec::new();
    for name in ["first", "second"] {
        let dir = root.join(name);
        fs::create_dir(&dir).unwrap();
        let key = install(&dir, "codex", ".codex", "hooks");
        send(
            root,
            &["track", "hook", "codex", &key],
            json!({
                "session_id":"private-session","tool_use_id":"call","hook_event_name":"PreToolUse",
                "tool_name":"Bash","tool_input":{"command":"cargo test"}
            }),
        );
        keys.push(key);
    }
    assert_eq!(track(root, &["list"]), json!([]));
    let all = track(root, &["list", "--all"]);
    assert_eq!(all.as_array().unwrap().len(), 2);
    for key in keys {
        assert!(
            all.as_array()
                .unwrap()
                .iter()
                .any(|row| row["project"] == key && row["calls"] == 1)
        );
    }
    assert!(!all.to_string().contains("private-session"));
}

#[test]
fn hooks_pair_without_retaining_payloads() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    for (client, dir, group) in [
        ("codex", ".codex", "hooks"),
        ("antigravity", ".agents", "whatdid"),
    ] {
        let key = install(root, client, dir, group);
        for phase in ["PostToolUse", "PreToolUse", "PostToolUse"] {
            let event = if client == "codex" {
                json!({"session_id":"private-session","tool_use_id":"private-id","hook_event_name":phase,
                "tool_name":"Bash","tool_input":{"command":"cargo test private-arg"},"tool_response":{"exit_code":7,"stdout":"private-output"}})
            } else {
                json!({"conversationId":"private-session","hookEventName":phase,
                    "toolCall":{"name":"run_command","id":"private-id","args":{"CommandLine":"cargo test private-arg"}},
                    "result":"private-output"})
            };
            assert_eq!(
                send(root, &["track", "hook", client, &key], event),
                json!({})
            );
        }
    }
    let list = track(root, &["list"]);
    assert_eq!(list.as_array().unwrap().len(), 2);
    for item in list.as_array().unwrap() {
        assert!(item.get("project").is_none());
        assert_eq!(item["paired"], 1);
        assert_eq!(item["calls"], 1);
        assert_eq!(
            item["known_exits"],
            if item["client"] == "codex" { 1 } else { 0 }
        );
        let detail = track(root, &["show", item["session"].as_str().unwrap()]);
        assert_eq!(detail["recent_calls"][0]["program"], "cargo");
        let report = track(
            root,
            &["report", item["session"].as_str().unwrap(), "--json"],
        );
        assert_eq!(report["commands"], *item);
        assert!(report["resources"]["elapsed_ns"].is_null());
        assert!(!report.to_string().contains("private-"));
        let response = send(
            root,
            &["--mcp"],
            json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"whatdid_development_report","arguments":{"session":item["session"]}}}),
        );
        let same: Value =
            serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(same, report);
        let compact = track(root, &["report", item["session"].as_str().unwrap(), "--ai"]);
        let response = send(
            root,
            &["--mcp"],
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"whatdid_development_report","arguments":{"session":item["session"],"compact":true}}}),
        );
        let result: Value =
            serde_json::from_str(response["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(result, compact);
        assert!(compact.to_string().len() < report.to_string().len());
        assert_eq!(compact["calls"]["total"], 1);
        assert!(compact.get("rtk_project").is_none());
    }
    let mcp = send(
        root,
        &["--mcp"],
        json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"whatdid_ai_sessions","arguments":{}}}),
    );
    assert_eq!(
        serde_json::from_str::<Value>(mcp["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap(),
        list
    );
    assert!(
        !String::from_utf8_lossy(&fs::read(root.join("test.db")).unwrap()).contains("private-")
    );
    assert!(
        cli(root)
            .args(["--clear-history", "--yes"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(track(root, &["list"]), json!([]));
}

#[cfg(unix)]
#[test]
fn measured_pairs_are_scoped_and_keep_child_status() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let key = install(root, "codex", ".codex", "hooks");
    send(
        root,
        &["track", "hook", "codex", &key],
        json!({"session_id":"s","tool_use_id":"t","hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"sh"}}),
    );
    let sessions = track(root, &["list"]);
    let session = sessions[0]["session"].as_str().unwrap();
    assert_eq!(sessions[0]["paired"], 0);
    let before = track(
        root,
        &[
            "before",
            "--session",
            session,
            "--",
            "sh",
            "-c",
            "echo hello",
        ],
    );
    let id = before["run_id"].to_string();
    let after = track(root, &["after", &id, "--", "sh", "-c", "echo hello"]);
    assert_eq!(after["baseline_id"], before["run_id"]);
    assert_eq!(after["metrics"][0]["name"], "wall_ns");
    assert_eq!(
        track(root, &["show", session])["recent_checkpoints"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    let failure = cli(root)
        .args(["track", "after", &id, "--", "sh", "-c", "exit 7"])
        .output()
        .unwrap();
    assert_eq!(failure.status.code(), Some(7));
    let task = track(root, &["report", session, "--json"]);
    assert_eq!(task["resources"]["runs"], 3);
    assert_eq!(task["resources"]["failed"], 1);
    assert_eq!(task["skipped_pairs"], 1);
    assert_eq!(task["compared"], 1);
    let md = cli(root)
        .args(["track", "report", session, "--markdown"])
        .output()
        .unwrap();
    let md = String::from_utf8(md.stdout).unwrap();
    assert!(md.contains("# AI development report"));
    assert!(md.contains("| #1 -> #2 | sh |"));
    assert!(!md.contains("echo hello"));
    assert!(serde_json::from_slice::<Value>(&failure.stdout).unwrap()["metrics"].is_null());
    assert!(
        !cli(root)
            .args(["track", "after", &id, "--", "touch", "wrong"])
            .output()
            .unwrap()
            .status
            .success()
    );
    assert!(!root.join("wrong").exists());
    let other = cli(root)
        .current_dir(root.join(".codex"))
        .args(["track", "list"])
        .output()
        .unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&other.stdout).unwrap(),
        json!([])
    );
}
