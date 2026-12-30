use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, ValueEnum};
use std::{
    env,
    ffi::OsString,
    fs,
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};
use toml_edit::{DocumentMut, Item, Table, value};

#[derive(Clone, Copy, ValueEnum)]
pub(crate) enum Client {
    Codex,
    Antigravity,
}

#[derive(Parser)]
#[command(
    name = "whatdid init",
    bin_name = "whatdid init",
    about = "Register the read-only whatdid MCP server without replacing existing entries"
)]
struct Init {
    client: Client,
    /// Directory to analyze
    #[arg(long, default_value = ".")]
    root: PathBuf,
    /// Override the client's user configuration path
    #[arg(long)]
    config: Option<PathBuf>,
}

pub(crate) fn default_config(client: Client) -> Result<PathBuf> {
    let home = || env::home_dir().context("cannot locate home directory, pass --config");
    Ok(match client {
        Client::Codex => match env::var_os("CODEX_HOME").filter(|v| !v.is_empty()) {
            Some(dir) => PathBuf::from(dir),
            None => home()?.join(".codex"),
        }
        .join("config.toml"),
        Client::Antigravity => home()?.join(".gemini/config/mcp_config.json"),
    })
}

const CONFLICT: &str = "different whatdid entry already exists, review it manually";

fn merge(client: Client, raw: &str, exe: &str, root: &str) -> Result<Option<String>> {
    let args = ["--mcp", "--root", root];
    match client {
        Client::Codex => {
            let mut doc = raw
                .parse::<DocumentMut>()
                .map_err(|_| anyhow::anyhow!("invalid TOML"))?;
            let servers = doc
                .entry("mcp_servers")
                .or_insert(Item::Table(Table::new()))
                .as_table_like_mut()
                .context("mcp_servers must be a table")?;
            if let Some(old) = servers.get("whatdid") {
                ensure!(
                    old.get("command").and_then(Item::as_str) == Some(exe)
                        && old
                            .get("args")
                            .and_then(Item::as_array)
                            .is_some_and(|a| a.iter().map(|x| x.as_str()).eq(args.map(Some)))
                        && old.get("enabled").is_none_or(|v| v.as_bool() == Some(true)),
                    CONFLICT
                );
                return Ok(None);
            }
            let mut server = Table::new();
            server["command"] = value(exe);
            server["args"] = value(args.into_iter().collect::<toml_edit::Array>());
            servers.insert("whatdid", Item::Table(server));
            Ok(Some(doc.to_string()))
        }
        Client::Antigravity => {
            use serde_json::{Value, json};
            let mut doc: Value = serde_json::from_str(raw)?;
            let servers = doc
                .as_object_mut()
                .context("expected a JSON object")?
                .entry("mcpServers")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .context("mcpServers must be an object")?;
            if let Some(old) = servers.get("whatdid") {
                ensure!(
                    old["command"] == exe
                        && old["args"] == json!(args)
                        && old.get("disabled").is_none_or(|v| v == false),
                    CONFLICT
                );
                return Ok(None);
            }
            servers.insert("whatdid".into(), json!({"command":exe,"args":args}));
            Ok(Some(format!("{}\n", serde_json::to_string_pretty(&doc)?)))
        }
    }
}

pub(crate) fn read(path: &Path) -> Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() => Ok(Some(fs::read_to_string(path)?)),
        Ok(_) => bail!("expected a regular configuration file (no symlinks)"),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn update(path: &Path, client: Client, exe: &str, root: &str) -> Result<bool> {
    let before = read(path)?;
    let empty = match client {
        Client::Codex => "",
        Client::Antigravity => "{}",
    };
    let Some(contents) = merge(client, before.as_deref().unwrap_or(empty), exe, root)? else {
        return Ok(false);
    };
    save(path, before, &contents)?;
    Ok(true)
}

pub(crate) fn save(path: &Path, before: Option<String>, contents: &str) -> Result<()> {
    let parent = super::output_directory(path);
    fs::create_dir_all(parent)?;
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(contents.as_bytes())?;
    temp.as_file().sync_all()?;
    if before.is_some() {
        ensure!(before == read(path)?, "configuration changed during setup");
        temp.persist(path)?;
    } else {
        temp.persist_noclobber(path)?;
    }
    Ok(())
}

pub fn install(argv: impl Iterator<Item = OsString>) -> Result<()> {
    let opts = Init::parse_from(argv);
    let path = match opts.config {
        Some(p) => p,
        None => default_config(opts.client)?,
    };
    let root = fs::canonicalize(opts.root).context("cannot resolve --root")?;
    ensure!(root.is_dir(), "--root must be a directory");
    let exe = env::current_exe()?;
    let changed = update(
        &path,
        opts.client,
        exe.to_str().context("non-UTF-8 executable path")?,
        root.to_str().context("non-UTF-8 root")?,
    )
    .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    let status = if changed {
        "Registered"
    } else {
        "Already registered"
    };
    println!(
        "{status} whatdid in {} for {}. Reload the MCP client.",
        path.display(),
        root.display()
    );
    Ok(())
}
