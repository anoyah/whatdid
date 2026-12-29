# AI Session Summaries & Read-Only MCP

`whatdid` v0.8.0 adds read-only AI session summaries (`--session`) and a zero-network, stdio JSON-RPC 2.0 MCP server (`--mcp`).

## Session summaries

```sh
whatdid --session
whatdid --session --root /path/to/repo
whatdid --session --json
```

`--session` inspects the Git repository read-only (never invokes a shell, never modifies the index) and reports:

- Branch, short HEAD commit, dirty state, staged, unstaged, untracked and conflict counts.
- Per-file line additions/removals (`git diff --numstat -z`, plus bounded line counts for small untracked text files under 128 KiB).
- Language breakdown sorted by churn descending.

Outside a Git repository, or when `git` is unavailable, `--session` exits with status `2` and an explicit diagnostic on stderr.

## Read-only MCP server

```sh
whatdid --mcp
whatdid --mcp --root /path/to/repo --history-db /path/to/history.db
```

The MCP server communicates over newline-delimited JSON-RPC 2.0 on stdin/stdout (`protocolVersion: "2024-11-05"`). Every exposed tool is strictly read-only (`readOnlyHint: true`, `destructiveHint: false`, `idempotentHint: true`, `openWorldHint: false`). No commands are executed, no files are written and no network requests are made.

| Tool | Purpose |
| --- | --- |
| `whatdid_session_summary` | Git status, line changes and language breakdown for the configured `--root`. |
| `whatdid_history_list` | Query recorded runs from local SQLite history (`program`, `tag`, `status`, `since`, `limit`). |
| `whatdid_history_show` | Inspect one recorded run by `id`. |
| `whatdid_history_compare` | Compare two recorded runs (`spec`, e.g. `"1..2"` or `"prev..latest"`). |
| `whatdid_history_trends` | Compute trend statistics (min, median, mean, max, delta) for matching runs. |
| `whatdid_history_stats` | Inspect SQLite database path, size, schema version and counts. |
| `whatdid_regression_check` | Compare the latest recorded run against the median of prior matching runs and report regression status. |

## Claude Code example

Add to your project `.mcp.json` or user Claude Code MCP configuration:

```json
{
  "mcpServers": {
    "whatdid": {
      "command": "whatdid",
      "args": ["--mcp", "--root", "."]
    }
  }
}
```

Or via the Claude Code CLI:

```sh
claude mcp add --transport stdio whatdid -- whatdid --mcp --root .
```

## Codex CLI example

Add to `~/.codex/config.toml`:

```toml
[mcp_servers.whatdid]
command = "whatdid"
args = ["--mcp", "--root", "."]
```

To point at a dedicated history database:

```toml
[mcp_servers.whatdid]
command = "whatdid"
args = ["--mcp", "--root", "/path/to/repo", "--history-db", "/path/to/history.db"]
```
