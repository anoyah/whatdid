use std::process::Command;
fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_whatdid"))
}

#[cfg(unix)]
#[test]
fn no_shell_fallback() {
    use std::{fs, io::Write, os::unix::fs::OpenOptionsExt};
    let path = std::env::temp_dir().join(format!("whatdid-format-{}", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .mode(0o700)
        .open(&path)
        .unwrap();
    file.write_all(b"echo unexpected\n").unwrap();
    drop(file);
    let out = cli().arg(&path).output();
    fs::remove_file(path).unwrap();
    let out = out.unwrap();
    assert_eq!(out.status.code(), Some(126));
    assert!(out.stdout.is_empty());
}

#[cfg(unix)]
#[test]
fn early_stdout_eof() {
    use std::{
        io::{BufRead, BufReader, Read},
        process::Stdio,
        sync::mpsc,
        time::Duration,
    };
    let mut child = cli()
        .args([
            "sh",
            "-c",
            "exec 1>&-; echo ready >&2; read input || exit 0",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut ready = String::new();
    BufReader::new(child.stderr.take().unwrap())
        .read_line(&mut ready)
        .unwrap();
    assert_eq!(ready, "ready\n");
    assert!(child.try_wait().unwrap().is_none());
    let mut pipe = child.stdout.take().unwrap();
    let (send, recv) = mpsc::channel();
    let reader = std::thread::spawn(move || send.send(pipe.read(&mut [0])).unwrap());
    let eof = recv.recv_timeout(Duration::from_secs(3));
    drop(child.stdin.take());
    let status = child.wait().unwrap();
    reader.join().unwrap();
    assert!(status.success());
    assert_eq!(eof.unwrap().unwrap(), 0);
}

#[cfg(unix)]
#[test]
fn closed_downstream_reports_sigpipe() {
    let (read, write) = std::io::pipe().unwrap();
    drop(read);
    let out = cli()
        .args(["printf", "hello"])
        .stdout(write)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(141));
    assert!(String::from_utf8(out.stderr).unwrap().contains("signal 13"));
}

#[cfg(unix)]
#[test]
fn exit_code_is_distinct_from_signal() {
    for (script, code, signal) in [
        ("exit 143", 143, None),
        ("kill -TERM $$", 143, Some(15)),
        ("exit 255", 255, None),
    ] {
        let out = cli().args(["--json", "sh", "-c", script]).output().unwrap();
        assert_eq!(out.status.code(), Some(code));
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["signal"], serde_json::json!(signal));
        assert_eq!(report["exit_code"], code);
    }
}

#[cfg(unix)]
#[test]
fn child_arguments_and_environment_remain_private() {
    let out = cli()
        .env("WHATDID_TEST", "sensitive")
        .args([
            "--json",
            "--",
            "sh",
            "-c",
            r#"printf '%s|' "$WHATDID_TEST" "$@""#,
            "sh",
            "--help",
            "--ascii",
            "--",
            "☃",
            "a\nb",
            "secret",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(
        out.stderr,
        "sensitive|--help|--ascii|--|☃|a\nb|secret|".as_bytes()
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report.as_object().unwrap().len(), 7);
    assert!(report["resources"]["samples"].is_array());
    assert!(!report.to_string().contains("secret"));
    assert!(!report.to_string().contains("sensitive"));
}

#[cfg(unix)]
#[test]
fn measured_workload() {
    // Reuse the test executable to touch resident pages without external runtimes.
    if std::env::var_os("WHATDID_WORKLOAD_CHILD").is_some() {
        let mut memory = vec![0u8; 32 * 1024 * 1024];
        for (i, byte) in memory.iter_mut().enumerate() {
            *byte = i as u8;
        }
        std::hint::black_box(memory);
        return;
    }
    let out = cli()
        .arg("--json")
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", "measured_workload"])
        .env("WHATDID_WORKLOAD_CHILD", "1")
        .output()
        .unwrap();
    assert!(out.status.success());
    let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(
        r["peak_memory_bytes"].as_u64().unwrap() >= 32 * 1024 * 1024,
        "{r}"
    );
    assert!(r["user_cpu_ns"].as_u64().unwrap() > 0, "{r}");
}

#[test]
fn sampling_and_low_overhead() {
    if std::env::var_os("WHATDID_SAMPLING_CHILD").is_some() {
        let data = vec![7u8; 8 * 1024 * 1024];
        std::thread::sleep(std::time::Duration::from_millis(620));
        std::hint::black_box(data);
        return;
    }
    for low in [false, true] {
        let mut command = cli();
        if low {
            command.arg("--low-overhead");
        }
        let out = command
            .arg("--json")
            .arg(std::env::current_exe().unwrap())
            .args(["--exact", "sampling_and_low_overhead"])
            .env("WHATDID_SAMPLING_CHILD", "1")
            .output()
            .unwrap();
        assert!(out.status.success());
        let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let elapsed = r["elapsed_ns"].as_u64().unwrap();
        let m = &r["resources"];
        let cpu = r["user_cpu_ns"].as_u64().unwrap() + r["system_cpu_ns"].as_u64().unwrap();
        assert!(
            (m["average_cpu_percent"].as_f64().unwrap() - 100. * cpu as f64 / elapsed as f64).abs()
                < 1e-6
        );
        let samples = m["samples"].as_array().unwrap();
        if low {
            assert!(samples.is_empty());
            for key in ["read_bytes", "write_bytes", "io_source", "io_elapsed_ns"] {
                assert!(m[key].is_null());
            }
        } else {
            assert!(samples.len() >= 2, "{m}");
            assert!(m["io_source"].is_string());
            assert!(m["io_elapsed_ns"].as_u64().is_some_and(|t| t <= elapsed));
            assert!(m["read_bytes"].is_u64() && m["write_bytes"].is_u64());
            let mut last = 0;
            for p in samples {
                let at = p["elapsed_ns"].as_u64().unwrap();
                assert!(at > last && at <= elapsed);
                last = at;
            }
            assert!(
                samples
                    .iter()
                    .any(|p| p["rss_bytes"].as_u64().is_some_and(|n| n > 0)
                        && p["cpu_percent"].is_number())
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn ascii_trends_keep_pipes_clean() {
    let out = cli()
        .args(["--ascii", "sh", "-c", "printf body; exec sleep 0.55"])
        .output()
        .unwrap();
    assert_eq!(out.stdout, b"body");
    let summary = String::from_utf8(out.stderr).unwrap();
    assert!(summary.is_ascii());
    assert!(
        summary.contains("\nCPU      ") && summary.contains("\nRSS      "),
        "{summary}"
    );
}

#[test]
fn missing_program() {
    let out = cli()
        .args(["--json", "whatdid-nonexistent-482754", "private-value"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(127));
    assert!(out.stdout.is_empty());
    assert!(!String::from_utf8_lossy(&out.stderr).contains("private-value"));
}

#[test]
fn syntax() {
    assert_eq!(cli().output().unwrap().status.code(), Some(2));
    assert_eq!(cli().arg("--").output().unwrap().status.code(), Some(2));
    assert_eq!(
        cli().arg("--invalid").output().unwrap().status.code(),
        Some(2)
    );
    assert!(cli().arg("--help").output().unwrap().status.success());
}

#[cfg(unix)]
#[test]
fn command_only_preserves_child_options_with_or_without_separator() {
    for separator in [false, true] {
        let mut command = cli();
        if separator {
            command.arg("--");
        }
        let output = command
            .args(["printf", "%s|", "--live", "--json", "--", "", "路径"])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, "--live|--json|--||路径|".as_bytes());
    }
}

#[test]
fn json_and_exit() {
    let mut cmd = cli();
    cmd.args(["--json", "--"]);
    #[cfg(unix)]
    cmd.args(["sh", "-c", "echo child; echo err >&2; exit 37"]);
    #[cfg(windows)]
    cmd.args([
        "cmd.exe",
        "/D",
        "/C",
        "echo child & echo err >&2 & exit /b 37",
    ]);
    let out = cmd.output().unwrap();
    assert_eq!(out.status.code(), Some(37));
    let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["exit_code"], 37);
    assert!(r["elapsed_ns"].as_u64().unwrap() > 0);
    assert!(r["user_cpu_ns"].is_u64() && r["system_cpu_ns"].is_u64());
    assert!(r.as_object().unwrap().contains_key("peak_memory_bytes"));
    let err = String::from_utf8(out.stderr).unwrap();
    assert!(err.contains("child") && err.contains("err"));
}

#[test]
fn stdout_pipeline() {
    let mut cmd = cli();
    #[cfg(unix)]
    cmd.args(["sh", "-c", "printf hello"]);
    #[cfg(windows)]
    cmd.args(["cmd.exe", "/D", "/C", "echo hello"]);
    let out = cmd.env("NO_COLOR", "1").output().unwrap();
    assert!(out.status.success());
    assert_eq!(String::from_utf8(out.stdout).unwrap().trim(), "hello");
    let summary = String::from_utf8(out.stderr).unwrap();
    assert!(summary.is_ascii() && !summary.contains('\x1b') && summary.contains("Peak RSS"));
    assert!(summary.starts_with("OK whatdid  exit 0\nWall"));
    assert!(summary.lines().any(|line| line.contains("  |  User")));
}

#[cfg(unix)]
#[test]
fn argv_bytes() {
    use std::os::unix::ffi::OsStrExt;
    let raw = std::ffi::OsStr::from_bytes(b"\xff");
    let out = cli()
        .args(["printf", "%s|", "--json", "--", "a b", "$(echo secret)", ""])
        .arg(raw)
        .output()
        .unwrap();
    assert_eq!(out.stdout, b"--json|--|a b|$(echo secret)||\xff|");
    assert!(!String::from_utf8_lossy(&out.stderr).contains("secret"));
}

#[cfg(unix)]
#[test]
fn stdin() {
    use std::{io::Write, process::Stdio};
    let mut child = cli()
        .arg("cat")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"input\0data")
        .unwrap();
    assert_eq!(child.wait_with_output().unwrap().stdout, b"input\0data");
}

#[cfg(unix)]
#[test]
fn interrupt() {
    use std::{
        io::{BufRead, BufReader},
        process::Stdio,
    };
    let mut child = cli()
        .args(["--json", "sh", "-c", "echo ready; exec sleep 5"])
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stderr.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert_eq!(line, "ready\n");
    assert!(
        Command::new("kill")
            .arg("-INT")
            .arg(child.id().to_string())
            .status()
            .unwrap()
            .success()
    );
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(130));
    let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["signal"], 2);
}
