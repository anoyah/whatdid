use std::{fs, process::Command};
use tempfile::tempdir;

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_whatdid"))
}

#[test]
fn combined_report() {
    if std::env::var_os("WHATDID_HTML_FIXTURE").is_some() {
        fs::write("file & name.txt", "<script>alert('x')</script>\n").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(600));
        std::process::exit(37);
    }
    let dir = tempdir().unwrap();
    fs::write(dir.path().join("file & name.txt"), "before\n").unwrap();
    let dest = dir.path().join("run report.html");
    let out = cli()
        .current_dir(dir.path())
        .args([
            "--json",
            "--all",
            "--diff",
            "--html",
            "run report.html",
            "--",
        ])
        .arg(std::env::current_exe().unwrap())
        .args(["--exact", "combined_report"])
        .env("WHATDID_HTML_FIXTURE", "1")
        .env("PRIVATE_ENV", "sensitive-value")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(37), "{out:?}");
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["files"]["added"], 0);
    assert_eq!(json["files"]["modified"], 1);
    assert_eq!(json["exit_code"], 37);
    let s = fs::read_to_string(dest).unwrap();
    for value in [
        "<!doctype html>",
        "default-src 'none'",
        "Exit 37",
        "<svg class=\"plot\"",
        "Execution timeline",
        "file &amp; name.txt",
        "&lt;script&gt;",
        "-before",
        "BLAKE3 after",
        "</html>",
    ] {
        assert!(s.contains(value), "missing {value}");
    }
    for value in [
        "<script",
        "sensitive-value",
        "combined_report",
        "https://",
        "http://",
        "<iframe",
        "src=",
    ] {
        assert!(!s.contains(value), "unexpected {value}");
    }
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn refuses_invalid_destinations_before_launch() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("exists.html");
    fs::write(&path, "keep").unwrap();
    for name in ["exists.html", "absent/out.html", "-", "."] {
        let out = cli()
            .current_dir(dir.path())
            .args(["--html", name, "whatdid-missing-program"])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2));
        assert!(out.stdout.is_empty());
    }
    assert_eq!(fs::read_to_string(path).unwrap(), "keep");
}

#[cfg(unix)]
#[test]
fn reports_do_not_clobber_child_output() {
    let dir = tempdir().unwrap();
    let out = cli()
        .current_dir(dir.path())
        .args([
            "--html",
            "r.html",
            "sh",
            "-c",
            "printf child > r.html; exit 9",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(9));
    assert!(String::from_utf8_lossy(&out.stderr).contains("cannot save HTML report"));
    assert_eq!(
        fs::read_to_string(dir.path().join("r.html")).unwrap(),
        "child"
    );
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn pipes_forwarding_and_low_overhead() {
    let d = tempdir().unwrap();
    let out = cli()
        .current_dir(d.path())
        .args([
            "--low-overhead",
            "--html",
            "a.html",
            "printf",
            "%s",
            "--html",
            "secret-argument",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert_eq!(out.stdout, b"--htmlsecret-argument");
    assert!(String::from_utf8_lossy(&out.stderr).contains("HTML -> a.html"));
    let s = fs::read_to_string(d.path().join("a.html")).unwrap();
    assert!(s.contains("No periodic measurements"));
    assert!(
        !s.contains("secret-argument")
            && !s.contains("id=\"files\"")
            && !s.contains("id=\"processes\"")
    );
}

#[test]
fn failed_spawn_creates_nothing() {
    let dir = tempdir().unwrap();
    let out = cli()
        .current_dir(dir.path())
        .args(["--html", "none.html", "whatdid-nonexistent-92345"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(127));
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}
