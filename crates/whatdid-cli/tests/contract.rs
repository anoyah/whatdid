use serde_json::Value;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_whatdid"))
}

fn assert_required_keys(value: &Value, schema: &Value, label: &str) {
    let required = schema["required"].as_array().unwrap();
    for key in required {
        let name = key.as_str().unwrap();
        assert!(
            value.get(name).is_some(),
            "{label}: missing required schema key '{name}' in {value}"
        );
    }
}

#[test]
fn version_matches_workspace_package() {
    let out = bin().arg("--version").output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let txt = String::from_utf8_lossy(&out.stdout);
    let expected = env!("CARGO_PKG_VERSION");
    assert!(
        txt.contains(expected),
        "unexpected version output: {txt} (expected {expected})"
    );
}

#[test]
fn json_outputs_conform_to_required_schema_keys() {
    // 1. Report schema
    let report_schema: Value =
        serde_json::from_slice(&bin().args(["--schema", "report"]).output().unwrap().stdout)
            .unwrap();
    let report_out = bin()
        .args(["--json", "--", "sh", "-c", "exit 0"])
        .output()
        .unwrap();
    assert_eq!(report_out.status.code(), Some(0));
    let report: Value = serde_json::from_slice(&report_out.stdout).unwrap();
    assert_required_keys(&report, &report_schema, "Report");
    assert_required_keys(
        &report["resources"],
        &report_schema["properties"]["resources"],
        "Report.resources",
    );

    // 2. Benchmark schema
    let bench_schema: Value = serde_json::from_slice(
        &bin()
            .args(["--schema", "benchmark"])
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let bench_out = bin()
        .args([
            "--bench", "--runs", "2", "--warmup", "0", "--json", "--", "sh", "-c", "exit 0",
        ])
        .output()
        .unwrap();
    assert_eq!(bench_out.status.code(), Some(0));
    let bench: Value = serde_json::from_slice(&bench_out.stdout).unwrap();
    assert_required_keys(&bench, &bench_schema, "BenchmarkReport");

    // 3. History schema
    #[cfg(feature = "history")]
    {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("h.db");
        assert_eq!(
            bin()
                .args([
                    "--record",
                    "--history-db",
                    db.to_str().unwrap(),
                    "--",
                    "sh",
                    "-c",
                    "exit 0",
                ])
                .output()
                .unwrap()
                .status
                .code(),
            Some(0)
        );
        let history_schema: Value =
            serde_json::from_slice(&bin().args(["--schema", "history"]).output().unwrap().stdout)
                .unwrap();
        let show_out = bin()
            .args([
                "--history-show",
                "1",
                "--json",
                "--history-db",
                db.to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert_eq!(show_out.status.code(), Some(0));
        let rec: Value = serde_json::from_slice(&show_out.stdout).unwrap();
        assert_required_keys(&rec, &history_schema, "HistoryRecord");
    }

    // 4. Session schema (on this git repo)
    if Command::new("git").arg("--version").output().is_ok() {
        let session_schema: Value =
            serde_json::from_slice(&bin().args(["--schema", "session"]).output().unwrap().stdout)
                .unwrap();
        let sess_out = bin().args(["--session", "--json"]).output().unwrap();
        if sess_out.status.code() == Some(0) {
            let sess: Value = serde_json::from_slice(&sess_out.stdout).unwrap();
            assert_required_keys(&sess, &session_schema, "SessionSummary");
        }
    }
}

#[test]
fn stable_exit_code_contract() {
    assert_eq!(
        bin()
            .args(["sh", "-c", "exit 0"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(0)
    );
    assert_eq!(
        bin()
            .args(["sh", "-c", "exit 42"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(42)
    );
    assert_eq!(
        bin()
            .args(["definitely_nonexistent_whatdid_binary_xyz"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(127)
    );
    assert_eq!(
        bin()
            .args(["--schema", "invalid"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
}
