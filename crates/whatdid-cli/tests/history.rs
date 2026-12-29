#![cfg(feature = "history")]

use serde_json::Value;
use std::fs;
use std::process::Command;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_whatdid"))
}

#[test]
fn default_run_does_not_create_history_db() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("history.db");
    let out = bin()
        .env("WHATDID_HISTORY_DB", &db)
        .args(["sh", "-c", "exit 0"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(!db.exists());
}

#[test]
fn record_query_compare_trends_stats_and_privacy() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("history.db");
    let secret_arg = "SUPER_SECRET_TOKEN_98765";
    let secret_env = "SUPER_SECRET_ENV_54321";

    // Run 1: ok, JSON stdout stays clean, exit code preserved
    let r1 = bin()
        .args([
            "--record",
            "--json",
            "--history-db",
            db.to_str().unwrap(),
            "--tag",
            "bench",
            "--",
            "sh",
            "-c",
            "printf '%s' \"$1\" >/dev/null",
            "ignored_sh",
            secret_arg,
        ])
        .env("SECRET_KEY", secret_env)
        .output()
        .unwrap();
    assert_eq!(r1.status.code(), Some(0));
    let report1: Value = serde_json::from_slice(&r1.stdout).unwrap();
    assert_eq!(report1["exit_code"], 0);
    assert!(db.exists());

    // Run 2: non-zero exit code preserved, recorded in history
    let r2 = bin()
        .args([
            "--record",
            "--history-db",
            db.to_str().unwrap(),
            "--tag",
            "bench",
            "--",
            "sh",
            "-c",
            "sleep 0.05; exit 7",
        ])
        .output()
        .unwrap();
    assert_eq!(r2.status.code(), Some(7));
    assert!(String::from_utf8_lossy(&r2.stderr).contains("History -> #2"));

    // Run 3: --private omits program basename
    let r3 = bin()
        .args([
            "--record",
            "--private",
            "--history-db",
            db.to_str().unwrap(),
            "--",
            "sh",
            "-c",
            "exit 0",
        ])
        .output()
        .unwrap();
    assert_eq!(r3.status.code(), Some(0));

    // Verify raw DB file never contains secret args or env values
    let raw_db = fs::read(&db).unwrap();
    assert!(
        !raw_db
            .windows(secret_arg.len())
            .any(|w| w == secret_arg.as_bytes()),
        "secret argument leaked into SQLite database"
    );
    assert!(
        !raw_db
            .windows(secret_env.len())
            .any(|w| w == secret_env.as_bytes()),
        "secret environment leaked into SQLite database"
    );

    // --history --json
    let list_out = bin()
        .args(["--history", "--json", "--history-db", db.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(list_out.status.code(), Some(0));
    let rows: Value = serde_json::from_slice(&list_out.stdout).unwrap();
    let arr = rows.as_array().unwrap();
    assert_eq!(arr.len(), 3);
    // Newest first is run #3 (private)
    assert_eq!(arr[0]["id"], 3);
    assert!(arr[0]["program"].is_null());

    // --history filtered by --tag and --status fail
    let filtered = bin()
        .args([
            "--history",
            "--json",
            "--tag",
            "bench",
            "--status",
            "fail",
            "--history-db",
            db.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(filtered.status.code(), Some(0));
    let f_arr: Value = serde_json::from_slice(&filtered.stdout).unwrap();
    assert_eq!(f_arr.as_array().unwrap().len(), 1);
    assert_eq!(f_arr[0]["exit_code"], 7);

    // --history-show
    let show_out = bin()
        .args([
            "--history-show",
            "2",
            "--ascii",
            "--history-db",
            db.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(show_out.status.code(), Some(0));
    let show_txt = String::from_utf8_lossy(&show_out.stdout);
    assert!(show_txt.contains("Run #2"));
    assert!(show_txt.contains("never stored"));

    // --compare 1..2 --json
    let cmp_out = bin()
        .args([
            "--compare",
            "1..2",
            "--json",
            "--history-db",
            db.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(cmp_out.status.code(), Some(0));
    let cmp_val: Value = serde_json::from_slice(&cmp_out.stdout).unwrap();
    assert_eq!(cmp_val["baseline"]["id"], 1);
    assert_eq!(cmp_val["target"]["id"], 2);
    assert!(
        cmp_val["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["name"] == "wall_ns")
    );

    // --trends --tag bench --json
    let trends_out = bin()
        .args([
            "--trends",
            "--tag",
            "bench",
            "--json",
            "--history-db",
            db.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(trends_out.status.code(), Some(0));
    let t_val: Value = serde_json::from_slice(&trends_out.stdout).unwrap();
    assert_eq!(t_val["runs"], 2);
    assert_eq!(t_val["succeeded"], 1);
    assert_eq!(t_val["failed"], 1);

    // --history-stats
    let stats_out = bin()
        .args([
            "--history-stats",
            "--json",
            "--history-db",
            db.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(stats_out.status.code(), Some(0));
    let s_val: Value = serde_json::from_slice(&stats_out.stdout).unwrap();
    assert_eq!(s_val["total_runs"], 3);
    assert_eq!(s_val["schema_version"], 1);

    // --prune --keep-last 2
    let prune_out = bin()
        .args([
            "--prune",
            "--keep-last",
            "2",
            "--json",
            "--history-db",
            db.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(prune_out.status.code(), Some(0));
    let p_val: Value = serde_json::from_slice(&prune_out.stdout).unwrap();
    assert_eq!(p_val["deleted"], 1);
    assert_eq!(p_val["remaining"], 2);

    // --delete 2
    let del_out = bin()
        .args(["--delete", "2", "--history-db", db.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(del_out.status.code(), Some(0));

    // --clear-history without --yes fails with exit 2
    let clear_no = bin()
        .args(["--clear-history", "--history-db", db.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(clear_no.status.code(), Some(2));

    // --clear-history --yes succeeds
    let clear_yes = bin()
        .args([
            "--clear-history",
            "--yes",
            "--json",
            "--history-db",
            db.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(clear_yes.status.code(), Some(0));
    let c_val: Value = serde_json::from_slice(&clear_yes.stdout).unwrap();
    assert_eq!(c_val["remaining"], 0);
}

#[test]
fn history_tui_falls_back_cleanly_without_tty() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("tui.db");
    assert_eq!(
        bin()
            .args([
                "--record",
                "--tag",
                "tui",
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
    let out = bin()
        .args([
            "--history",
            "--tui",
            "--ascii",
            "--history-db",
            db.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let txt = String::from_utf8_lossy(&out.stdout);
    assert!(txt.contains("History | 1 run"));
    assert!(!txt.contains("\x1b["));
}

#[test]
fn invalid_history_queries_return_exit_2() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("history.db");

    for args in [
        vec!["--history-show", "999"],
        vec!["--compare", "not-a-ref"],
        vec!["--prune"],
        vec!["--delete", "999"],
        vec!["--history", "--since", "bad"],
    ] {
        let mut cmd = bin();
        cmd.args(&args).args(["--history-db", db.to_str().unwrap()]);
        let out = cmd.output().unwrap();
        assert_eq!(out.status.code(), Some(2), "expected exit 2 for {args:?}");
    }
}
