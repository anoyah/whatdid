use serde_json::Value;
use std::{fs, process::Command};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_whatdid"))
}

#[test]
fn init_preserves_siblings_repeats_and_rejects_conflicts() {
    for (client, seed) in [
        ("codex", "# keep\n[mcp_servers.other]\ncommand='existing'\n"),
        (
            "antigravity",
            r#"{"mcpServers":{"other":{"command":"existing"}},"setting":true}"#,
        ),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("client config");
        let setup = |root: &str| {
            cli()
                .current_dir(dir.path())
                .args(["init", client, "--root", root, "--config"])
                .arg(&path)
                .output()
                .unwrap()
        };
        assert!(setup(".").status.success());
        fs::write(&path, seed).unwrap();
        assert!(setup(".").status.success());
        let merged = fs::read_to_string(&path).unwrap();
        assert!(merged.contains("existing"));
        if client == "codex" {
            assert!(merged.contains("# keep"));
            let doc = merged.parse::<toml_edit::DocumentMut>().unwrap();
            assert_eq!(
                doc["mcp_servers"]["whatdid"]["args"][0].as_str(),
                Some("--mcp")
            );
        } else {
            let doc: Value = serde_json::from_str(&merged).unwrap();
            assert_eq!(doc["setting"], true);
            assert_eq!(doc["mcpServers"]["whatdid"]["args"][0], "--mcp");
        }
        assert!(setup(".").status.success());
        assert!(!setup("..").status.success());
        assert_eq!(fs::read_to_string(&path).unwrap(), merged);
        fs::write(&path, "[").unwrap();
        assert!(!setup(".").status.success());
        assert_eq!(fs::read_to_string(&path).unwrap(), "[");
    }
}

#[test]
fn ai_rejects_overlapping_formats() {
    assert_eq!(
        cli()
            .args(["--ai", "--json", "--", "unreachable"])
            .output()
            .unwrap()
            .status
            .code(),
        Some(2)
    );
}

#[cfg(unix)]
#[test]
fn compact_keeps_status_and_routes_output() {
    let dir = tempfile::tempdir().unwrap();
    let out = cli()
        .current_dir(dir.path())
        .args([
            "--ai",
            "--all",
            "--",
            "sh",
            "-c",
            "echo hello; echo hidden > private.txt; exit 7",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(7));
    assert_eq!(out.stderr, b"hello\n");
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["exit_code"], 7);
    assert_eq!(v["files"]["added"], 1);
    assert!(v["processes"]["observed"].is_number());
    assert!(!v.to_string().contains("private.txt"));
}
