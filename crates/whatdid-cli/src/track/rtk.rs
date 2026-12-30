//! Optional CLI bridge. Hook callbacks only use the pure label helpers.
use crate::init::{self, Client};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
use whatdid_core::history::RtkProject;

pub(super) fn is_rtk(name: &str) -> bool {
    name == "rtk" || name.eq_ignore_ascii_case("rtk.exe")
}

/// Recognize fixed tool names only. Never promote arbitrary arguments to history.
pub(super) fn tool(word: Option<&str>) -> Option<&'static str> {
    const TOOLS: &[&str] = &[
        "cargo", "git", "gh", "go", "npm", "npx", "pnpm", "yarn", "bun", "pip", "pytest", "ruff",
        "tsc", "vitest", "jest", "eslint", "rustc", "docker", "kubectl", "rg", "grep", "ls",
        "find", "tree", "curl", "dotnet", "make", "gradle", "swift", "gcc", "cmake",
    ];
    let word = word?;
    TOOLS.iter().copied().find(|&t| t == word)
}

fn executable() -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .filter(|d| d.is_absolute())
        .map(|d| d.join(if cfg!(windows) { "rtk.exe" } else { "rtk" }))
        .find(|p| {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                p.metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            }
            #[cfg(not(unix))]
            {
                p.is_file()
            }
        })
}

// Read a small fixed response without inheriting stdin, forwarding diagnostics,
// or waiting indefinitely for an incompatible executable.
fn probe(exe: &Path, root: &Path, args: &[&str]) -> Option<Vec<u8>> {
    const CAP: u64 = 64 * 1024;
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut child = Command::new(exe)
        .args(args)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let (send, recv) = mpsc::sync_channel(1);
    let reader = thread::Builder::new().spawn(move || {
        let mut data = Vec::new();
        let ok = stdout.take(CAP + 1).read_to_end(&mut data).is_ok() && data.len() <= CAP as usize;
        let _ = send.send(ok.then_some(data));
    });
    let data = reader.ok().and_then(|_| {
        recv.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .ok()
            .flatten()
    });
    while data.is_some() && Instant::now() < deadline {
        match child.try_wait() {
            Ok(Some(status)) => return if status.success() { data } else { None },
            Ok(None) => thread::sleep(Duration::from_millis(5)),
            Err(_) => break,
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

fn version(exe: &Path, root: &Path) -> Option<String> {
    let data = probe(exe, root, &["--version"])?;
    let v = std::str::from_utf8(&data)
        .ok()?
        .trim()
        .strip_prefix("rtk ")?;
    (v.len() <= 64
        && v.starts_with(|c: char| c.is_ascii_digit())
        && v.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".+-".contains(&c)))
    .then(|| v.to_owned())
}

pub(super) fn project_gain(root: &Path) -> RtkProject {
    let Some(exe) = executable() else {
        return RtkProject::NotFound;
    };
    if version(&exe, root).is_none() {
        return RtkProject::Unavailable;
    }
    probe(&exe, root, &["gain", "--project", "--format", "json"])
        .and_then(|data| serde_json::from_slice::<Value>(&data).ok())
        .and_then(|mut doc| serde_json::from_value(doc.get_mut("summary")?.take()).ok())
        .map_or(RtkProject::Unavailable, RtkProject::Available)
}

fn rtk_hook(command: &str, client: &str) -> bool {
    let Some(exe) = command
        .trim()
        .strip_suffix(client)
        .and_then(|v| v.strip_suffix(" hook "))
    else {
        return false;
    };
    is_rtk(
        exe.trim_matches(['"', '\''])
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(""),
    )
}

// Count matching declarations only. Trust and execution are client decisions.
fn registrations(path: &Path, client: &str) -> Option<usize> {
    let meta = match fs::metadata(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Some(0),
        Err(_) => return None,
    };
    if !meta.is_file() || meta.len() > 1024 * 1024 {
        return None;
    }
    let file = fs::File::open(path).ok()?;
    let doc: Value = serde_json::from_reader(file.take(1024 * 1024 + 1)).ok()?;
    Some(
        doc.as_object()?
            .values()
            .filter_map(|group| group["PreToolUse"].as_array())
            .flatten()
            .filter_map(|rule| rule["hooks"].as_array())
            .flatten()
            .filter(|h| {
                h["command"]
                    .as_str()
                    .is_some_and(|cmd| rtk_hook(cmd, client))
            })
            .count(),
    )
}

pub(super) fn status(root: &Path) -> Value {
    let exe = executable();
    let hooks = |client, name: &str, dir: &str| {
        let user_path = init::default_config(client)
            .ok()
            .map(|p| p.with_file_name("hooks.json"));
        let project_path = root.join(dir).join("hooks.json");
        let global = user_path.as_deref().and_then(|p| registrations(p, name));
        // In the home directory both Codex scopes can name the same file.
        let shared = user_path
            .and_then(|p| p.canonicalize().ok())
            .zip(project_path.canonicalize().ok())
            .is_some_and(|(a, b)| a == b);
        let local = if shared {
            Some(0)
        } else {
            registrations(&project_path, name)
        };
        json!({"user":global,"project":local,"multiple":global.zip(local).map(|(a,b)|a+b>1)})
    };
    json!({"found_on_path":exe.is_some(),"version":exe.and_then(|p|version(&p,root)),
        "rtk_hook_declarations":{"codex":hooks(Client::Codex,"codex",".codex"),"antigravity":hooks(Client::Antigravity,"antigravity",".agents")}})
}
