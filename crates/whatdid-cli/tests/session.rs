use serde_json::Value;
#[cfg(feature = "history")]
use serde_json::json;
use std::fs;
#[cfg(feature = "history")]
use std::io::Write;
use std::process::Command;
#[cfg(feature = "history")]
use std::process::Stdio;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_whatdid"))
}

fn setup_git_repo(root: &std::path::Path) -> bool {
    if Command::new("git").arg("--version").output().is_err() {
        return false;
    }
    let run = |args: &[&str]| {
        let status = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?} failed");
    };
    run(&["init", "-b", "main"]);
    run(&["config", "user.email", "test@example.com"]);
    run(&["config", "user.name", "Test"]);
    fs::write(root.join("app.rs"), "fn main() {}\nfn old() {}\n").unwrap();
    run(&["add", "app.rs"]);
    run(&["commit", "-m", "initial"]);

    fs::write(root.join("app.rs"), "fn main() {}\nfn a() {}\nfn b() {}\n").unwrap();
    fs::write(root.join("guide.md"), "# Guide\nLine 2\n").unwrap();
    true
}

#[test]
fn session_cli_outputs_human_and_json() {
    let dir = tempfile::tempdir().unwrap();
    if !setup_git_repo(dir.path()) {
        return;
    }
    let text_out = bin()
        .args([
            "--session",
            "--ascii",
            "--root",
            dir.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(text_out.status.code(), Some(0));
    let text = String::from_utf8_lossy(&text_out.stdout);
    assert!(text.contains("Session | 2 files | +4 -1"));
    assert!(text.contains("Git  main"));
    assert!(text.contains("Rust"));
    assert!(text.contains("Markdown"));

    let json_out = bin()
        .args([
            "--session",
            "--json",
            "--root",
            dir.path().to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(json_out.status.code(), Some(0));
    let val: Value = serde_json::from_slice(&json_out.stdout).unwrap();
    assert_eq!(val["files_changed"], 2);
    assert_eq!(val["lines_added"], 4);
    assert_eq!(val["lines_removed"], 1);
    assert_eq!(val["git"]["branch"], "main");
    let compact = bin()
        .args(["--session", "--ai", "--root"])
        .arg(dir.path())
        .output()
        .unwrap();
    let summary: Value = serde_json::from_slice(&compact.stdout).unwrap();
    assert_eq!(summary["files_changed"], 2);
    assert!(summary.get("files").is_none());
    assert!(compact.stdout.len() < json_out.stdout.len());
}

#[test]
fn session_outside_git_repo_returns_exit_2() {
    if Command::new("git").arg("--version").output().is_err() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let out = bin()
        .args(["--session", "--root", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}

#[cfg(feature = "history")]
#[test]
fn mcp_stdio_readonly_protocol_and_tools() {
    let dir = tempfile::tempdir().unwrap();
    if !setup_git_repo(dir.path()) {
        return;
    }
    let db = dir.path().join("history.db");

    // Seed two recorded runs
    for _ in 0..2 {
        let out = bin()
            .args([
                "--record",
                "--tag",
                "ci",
                "--history-db",
                db.to_str().unwrap(),
                "--",
                "sh",
                "-c",
                "exit 0",
            ])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0));
    }

    let mut child = bin()
        .args([
            "--mcp",
            "--root",
            dir.path().to_str().unwrap(),
            "--history-db",
            db.to_str().unwrap(),
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();

    let requests = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"0"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"ping"}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"whatdid_session_summary","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"whatdid_history_list","arguments":{"tag":"ci","limit":5}}}),
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"whatdid_history_show","arguments":{"id":1}}}),
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"whatdid_history_compare","arguments":{"spec":"1..2"}}}),
        json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"whatdid_history_trends","arguments":{"tag":"ci"}}}),
        json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"whatdid_history_stats","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"whatdid_regression_check","arguments":{"tag":"ci","max_regression_percent":500}}}),
        json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"no_such_tool","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":12,"method":"unknown/method"}),
        json!({"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"whatdid_session_summary","arguments":{"compact":true}}}),
    ];

    {
        let mut stdin = child.stdin.take().unwrap();
        for req in requests {
            writeln!(stdin, "{req}").unwrap();
        }
        writeln!(stdin, "{{not json").unwrap();
    }

    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(0));
    let lines: Vec<Value> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();

    assert_eq!(lines.len(), 14);
    assert_eq!(lines[0]["result"]["serverInfo"]["name"], "whatdid");
    assert_eq!(lines[1]["id"], 2);

    let tools = lines[2]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 9);
    assert!(
        tools
            .iter()
            .all(|t| t["annotations"]["readOnlyHint"] == true)
    );

    let session_text = lines[3]["result"]["content"][0]["text"].as_str().unwrap();
    let session_val: Value = serde_json::from_str(session_text).unwrap();
    assert_eq!(session_val["lines_added"], 4);

    let list_val: Value =
        serde_json::from_str(lines[4]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(list_val.as_array().unwrap().len(), 2);

    let show_val: Value =
        serde_json::from_str(lines[5]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(show_val["id"], 1);

    let cmp_val: Value =
        serde_json::from_str(lines[6]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(cmp_val["baseline"]["id"], 1);
    assert_eq!(cmp_val["target"]["id"], 2);

    let trends_val: Value =
        serde_json::from_str(lines[7]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(trends_val["runs"], 2);

    let stats_val: Value =
        serde_json::from_str(lines[8]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(stats_val["total_runs"], 2);

    let reg_val: Value =
        serde_json::from_str(lines[9]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(reg_val["latest_id"], 2);
    assert_eq!(reg_val["baseline_runs"], 1);
    assert_eq!(reg_val["regression"]["passed"], true);

    assert_eq!(lines[10]["result"]["isError"], true);
    assert_eq!(lines[11]["error"]["code"], -32601);
    let compact: Value =
        serde_json::from_str(lines[12]["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(compact["lines_added"], 4);
    assert!(compact["git"].get("files").is_none());
    assert_eq!(lines[13]["error"]["code"], -32700);
}
