use serde_json::Value;
use std::fs;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_whatdid"))
}

#[test]
#[cfg(unix)]
fn interrupt_stops_warmup_and_measured_runs_even_if_child_succeeds() {
    for warmup in ["2", "0"] {
        let out = bin()
            .args([
                "--bench",
                "--json",
                "--warmup",
                warmup,
                "--runs",
                "3",
                "--",
                "sh",
                "-c",
                "trap '' INT; echo started >&2; kill -INT $PPID; exit 0",
            ])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(130));
        assert!(out.stdout.is_empty());
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(stderr.matches("started").count(), 1);
        assert!(stderr.contains("benchmark interrupted"));
    }
}

#[test]
fn bench_runs_warmup_stats_and_markdown() {
    let out = bin()
        .args([
            "--bench",
            "--runs",
            "3",
            "--warmup",
            "1",
            "--json",
            "--",
            "sh",
            "-c",
            "sleep 0.02",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let val: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(val["warmup"], 1);
    assert_eq!(val["runs"], 3);
    assert_eq!(val["succeeded"], 3);
    assert_eq!(val["failed"], 0);
    assert_eq!(val["samples"].as_array().unwrap().len(), 3);
    assert!(val["wall_ns"]["mean"].is_number());
    assert!(val["wall_ns"]["median"].is_number());
    assert!(val["wall_ns"]["stddev"].is_number());
    assert!(val["wall_ns"]["p95"].is_number());
    assert!(val["wall_ns"]["p99"].is_number());

    let md = bin()
        .args([
            "--bench",
            "--runs",
            "2",
            "--warmup",
            "0",
            "--markdown",
            "--",
            "sh",
            "-c",
            "exit 0",
        ])
        .output()
        .unwrap();
    assert_eq!(md.status.code(), Some(0));
    let md_txt = String::from_utf8_lossy(&md.stdout);
    assert!(md_txt.contains("## whatdid benchmark"));
    assert!(md_txt.contains("| Metric | Mean | Median |"));
}

#[test]
fn bench_regression_check_passes_and_fails() {
    let dir = tempfile::tempdir().unwrap();
    let pass_base = dir.path().join("pass.json");
    fs::write(&pass_base, r#"{"wall_ns":{"median":10000000000.0}}"#).unwrap();

    let ok = bin()
        .args([
            "--bench",
            "--runs",
            "2",
            "--warmup",
            "0",
            "--baseline",
            pass_base.to_str().unwrap(),
            "--max-regression",
            "10",
            "--json",
            "--",
            "sh",
            "-c",
            "exit 0",
        ])
        .output()
        .unwrap();
    assert_eq!(ok.status.code(), Some(0));
    let ok_val: Value = serde_json::from_slice(&ok.stdout).unwrap();
    assert_eq!(ok_val["regression"]["passed"], true);

    let fail_base = dir.path().join("fail.json");
    fs::write(&fail_base, r#"{"elapsed_ns":1000}"#).unwrap();

    let bad = bin()
        .args([
            "--bench",
            "--runs",
            "2",
            "--warmup",
            "0",
            "--baseline",
            fail_base.to_str().unwrap(),
            "--max-regression",
            "5",
            "--ascii",
            "--",
            "sh",
            "-c",
            "exit 0",
        ])
        .output()
        .unwrap();
    assert_eq!(bad.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&bad.stdout).contains("REGRESSION"));
}

#[test]
fn single_command_markdown_output() {
    let out = bin()
        .args(["--markdown", "--", "sh", "-c", "exit 0"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("## whatdid report (exit 0)"));
}

#[test]
fn bench_with_files_records_per_run_and_delta_stats() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let script = format!("printf 'abcd' >> '{}/out.txt'", root.display());

    let out = bin()
        .args([
            "--bench",
            "--runs",
            "3",
            "--warmup",
            "0",
            "--files",
            "--root",
            root.to_str().unwrap(),
            "--json",
            "--",
            "sh",
            "-c",
            &script,
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let val: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(val["files_delta_bytes"]["median"], 4.0);
    assert_eq!(val["samples"][0]["files"]["added"], 1);
    assert_eq!(val["samples"][1]["files"]["modified"], 1);
    assert_eq!(val["samples"][2]["files"]["delta_bytes"], 4);

    let md = bin()
        .args([
            "--bench",
            "--runs",
            "2",
            "--warmup",
            "0",
            "--files",
            "--root",
            root.to_str().unwrap(),
            "--markdown",
            "--",
            "sh",
            "-c",
            &script,
        ])
        .output()
        .unwrap();
    assert_eq!(md.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&md.stdout).contains("| File Delta |"));
}

#[test]
fn schema_and_completions_commands() {
    for kind in ["report", "benchmark", "history", "session"] {
        let out = bin().args(["--schema", kind]).output().unwrap();
        assert_eq!(out.status.code(), Some(0));
        let val: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(
            val["$schema"],
            "https://json-schema.org/draft/2020-12/schema"
        );
    }
    let bad_schema = bin().args(["--schema", "nope"]).output().unwrap();
    assert_eq!(bad_schema.status.code(), Some(2));

    for shell in ["bash", "zsh", "fish", "powershell", "elvish"] {
        let out = bin().args(["--completions", shell]).output().unwrap();
        assert_eq!(out.status.code(), Some(0));
        let script = String::from_utf8_lossy(&out.stdout);
        assert!(script.contains("--bench"), "{shell}: missing --bench");
        assert!(script.contains("--history"), "{shell}: missing --history");
    }
    let bad_shell = bin().args(["--completions", "tcsh"]).output().unwrap();
    assert_eq!(bad_shell.status.code(), Some(2));
}
