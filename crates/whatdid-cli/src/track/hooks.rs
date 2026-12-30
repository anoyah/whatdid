use crate::init::{self, Client};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    env,
    io::{self, Read},
    path::Path,
};
use whatdid_core::history::ToolEvent;
use whatdid_history::{HistoryStore, now_ms};

pub(super) fn install(root: &Path, client: Client) -> Result<()> {
    let (dir, key, matcher, client_name) = match client {
        Client::Codex => (".codex", "hooks", "^Bash$", "codex"),
        Client::Antigravity => (".agents", "whatdid", "^run_command$", "antigravity"),
    };
    let path = root.join(dir).join("hooks.json");
    ensure!(
        !root.join(dir).is_symlink(),
        "refusing linked hook directory"
    );
    let exe = env::current_exe()?;
    let exe = exe.to_str().context("non-UTF-8 executable path")?;
    // Clients interpret the configured command. Never interpolate user payloads.
    ensure!(
        !exe.chars()
            .any(|c| c.is_control() || matches!(c, '"' | '$' | '%' | '!' | '\u{60}')),
        "unsupported executable path for hook command"
    );
    #[cfg(unix)]
    ensure!(
        !exe.contains('\\'),
        "unsupported executable path for hook command"
    );
    let command = format!(
        "\"{exe}\" track hook {client_name} {}",
        super::project(root)?
    );
    let entry =
        json!({"matcher":matcher,"hooks":[{"type":"command","command":command,"timeout":5}]});
    let old = init::read(&path)?;
    let mut doc: Value = serde_json::from_str(old.as_deref().unwrap_or("{}"))?;
    let events = doc
        .as_object_mut()
        .context("expected JSON object")?
        .entry(key)
        .or_insert_with(|| json!({}))
        .as_object_mut()
        .context("invalid hook group")?;
    let mut changed = false;
    for name in ["PreToolUse", "PostToolUse"] {
        let list = events
            .entry(name)
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .context("invalid matcher list")?;
        if list.contains(&entry) {
            continue;
        }
        ensure!(
            !list
                .iter()
                .filter_map(|v| v["hooks"].as_array())
                .flatten()
                .any(|h| h["command"]
                    .as_str()
                    .is_some_and(|s| s.contains(" track hook "))),
            "conflicting whatdid hook, review {}",
            path.display()
        );
        list.push(entry.clone());
        changed = true;
    }
    if changed {
        init::save(
            &path,
            old,
            &format!("{}\n", serde_json::to_string_pretty(&doc)?),
        )?;
    }
    println!(
        "Hooks configured in {}. Review and trust the hooks in your client.",
        path.display()
    );
    Ok(())
}

// Do not parse shell syntax, assignments, or output text as trusted metadata.
fn program(input: &str) -> Option<String> {
    let mut words = input.split_whitespace();
    let first = words.next()?;
    if !first
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "_./+-".contains(c))
        || first.starts_with('-')
    {
        return None;
    }
    let base = whatdid_history::sanitize_program(first.as_ref())?;
    if super::rtk::is_rtk(&base)
        && let Some(tool) = super::rtk::tool(words.next())
    {
        return Some(tool.to_owned());
    }
    Some(base)
}

pub(super) fn receive(client: Client, project: &str) -> Result<()> {
    ensure!(
        project.len() == 32 && project.bytes().all(|b| b.is_ascii_hexdigit()),
        "invalid project key"
    );
    const LIMIT: u64 = 4 * 1024 * 1024;
    let mut buf = Vec::new();
    io::stdin().take(LIMIT + 1).read_to_end(&mut buf)?;
    ensure!(buf.len() <= LIMIT as usize, "hook payload too large");
    let data: Value = serde_json::from_slice(&buf)?;
    let (source, phase, session, call, command, exit) = match client {
        Client::Codex if data["tool_name"] == "Bash" => (
            "codex",
            &data["hook_event_name"],
            &data["session_id"],
            &data["tool_use_id"],
            &data["tool_input"]["command"],
            &data["tool_response"]["exit_code"],
        ),
        Client::Antigravity if data["toolCall"]["name"] == "run_command" => (
            "antigravity",
            &data["hookEventName"],
            &data["conversationId"],
            &data["toolCall"]["id"],
            &data["toolCall"]["args"]["CommandLine"],
            &data["result"]["exitCode"],
        ),
        _ => return Ok(()),
    };
    let post = match phase.as_str() {
        Some("PreToolUse") => false,
        Some("PostToolUse") => true,
        _ => return Ok(()),
    };
    let id = |v: &Value| {
        v.as_str()
            .filter(|s| !s.is_empty())
            .map(|s| super::key(s.as_bytes()))
            .context("missing hook identifier")
    };
    let session = super::key(format!("{project}:{source}:{}", id(session)?).as_bytes());
    let call = id(call)?;
    let now = now_ms();
    let event = ToolEvent {
        client: source.into(),
        session,
        program: command.as_str().and_then(program),
        pre_ms: (!post).then_some(now),
        post_ms: post.then_some(now),
        exit_code: exit
            .as_i64()
            .and_then(|n| i32::try_from(n).ok())
            .filter(|_| post),
    };
    HistoryStore::open(super::db_path()?)?.observe_tool(project, &call, &event)?;
    Ok(())
}

#[test]
fn shell_expressions_are_not_labels() {
    assert_eq!(program("TOKEN=secret cargo test"), None);
    assert_eq!(program("echo;secret"), None);
    assert_eq!(program("/bin/echo secret").as_deref(), Some("echo"));
    assert_eq!(
        program("/bin/rtk cargo test --secret").as_deref(),
        Some("cargo")
    );
    assert_eq!(program("rtk private-value").as_deref(), Some("rtk"));
    assert_eq!(program("rtk git;secret").as_deref(), Some("rtk"));
}
