# AI Session Summaries & Read-Only MCP

`whatdid` v0.8.0 adds read-only AI session summaries (`--session`) and a zero-network, stdio JSON-RPC 2.0 MCP server (`--mcp`).

## Quick setup

Run either command from the repository you want the client to inspect, using a stable installation of whatdid.

```sh
whatdid init codex
whatdid init antigravity
```

Reload the client's MCP servers and ask for `whatdid_session_summary` with `{"compact":true}`. The default response still includes file details. The entry uses the absolute executable and a fixed project root (current directory or `--root DIR`). Switching projects in the client does not switch that root. History queries use the default local history database and may include other projects. Registration does not automatically record commands.

- [Codex](https://developers.openai.com/codex/mcp/) uses `$CODEX_HOME/config.toml` or `~/.codex/config.toml`.
- [Antigravity](https://antigravity.google/docs/mcp/) uses `~/.gemini/config/mcp_config.json`. For other client versions, copy the configuration path from the MCP settings and pass `--config PATH`.

Both accept `--config PATH` to target another file. Existing unrelated settings are kept. JSON is reformatted on insertion. Invalid configurations, symlink files and conflicting entries are refused. Repeating the same setup leaves the file unchanged. To change projects or uninstall, edit or remove only the `whatdid` entry in `mcp_servers` (TOML) or `mcpServers` (JSON).

## Track AI commands

Use a default build with SQLite history. From the same project root used for MCP, choose the client you use.

```sh
whatdid track install codex
whatdid track install antigravity
whatdid track list
whatdid track show SESSION
```

The installer merges project hooks into [Codex](https://developers.openai.com/codex/hooks/) `.codex/hooks.json` or [Antigravity](https://antigravity.google/docs/hooks/) `.agents/hooks.json`. It registers local `PreToolUse` and `PostToolUse` commands for `Bash` or `run_command` respectively. Inspect the generated commands before trusting them. Reload the client and approve the hooks if prompted. These files include an absolute executable path and a project identifier, so keep them local. To disable collection, remove just the whatdid matcher groups in both events and reload. Reinstall after moving the executable or project.

Run a command through the agent, then replace SESSION with an identifier from `track list`. No explicit start or stop is required. A session covers observed command-tool calls in one client conversation, grouped under the installation directory even if a command changes directories. The list returns up to 50 conversations with first and last observed Unix timestamps in milliseconds, call counts, paired events, known exit codes and known failures. Show returns up to 100 recent calls and 100 linked checkpoints, newest first. The MCP tool `whatdid_ai_sessions` accepts the same optional `session` identifier.

Use `whatdid track list --all` from any directory to include all retained conversations in the same history database, newest activity first. Each row adds `project`, the hashed identifier in the installed hook command. The database does not need a directory lookup. `show`, `report` and MCP queries remain project-scoped.

- A tool call may contain multiple commands. Its program is a best-effort leading executable basename. Unsupported expressions can yield null. Only explicit numeric exit codes in structured responses are counted. Missing posts may indicate canceled, denied or interrupted calls. A paired event does not imply success.
- `hook_interval_ms` uses the local clock between callbacks. Approval delays and asynchronous execution can change this interval. It does not measure process wall time. Hook payloads above 4 MiB, malformed events and storage failures can cause gaps. Hooks return a neutral response and never rerun commands.
- Tracking keeps opaque project, conversation and call identifiers, client name, optional basename, timestamps and optional exit code. Raw payloads, command arguments, environment, transcripts and tool output are not saved. Each ingestion expires events older than 30 days and caps the database at 10,000 tool calls across projects. Checkpoints follow normal run retention. `--clear-history --yes` removes both across all projects. Set the same absolute `WHATDID_HISTORY_DB` in the client and terminal to use a dedicated database.

## Measure before and after an edit

```sh
whatdid track before -- cargo test
# Edit the code. Replace 42 with the returned run_id.
whatdid track after 42 -- cargo test
```

To associate both runs with a conversation, use `whatdid track before --session SESSION -- cargo test`. The after run inherits that association. Each invocation captures a compact Git snapshot before launch (null when unavailable), measures one command with normal sampling and records it in history. Child output goes to stderr. JSON on stdout includes the run ID and measurements. A successful pair includes both Git summaries and metric deltas (after minus before, with percent change where defined). Failed baselines are rejected. A failed repeat preserves its exit code and returns null metrics.

Use identical arguments, inputs and cache conditions. The directory and executable basename are checked. Arguments are never stored, so whatdid cannot verify them. Git counts include pre-existing edits and exclude committed changes from the working-tree diff. Compare repeated measurements with `--bench` before attributing a difference to an edit. Use `--compare 42..43 --json` to revisit recorded performance metrics.

## AI development reports

From the project root, select a conversation from `whatdid track list`. Use its identifier for SESSION. Link measurements with `track before --session SESSION` before editing, then use `track after RUN_ID` for the repeats.

```sh
whatdid track report SESSION
whatdid track report SESSION --markdown > ../task.md
whatdid track report SESSION --json
whatdid track report --baseline 42
```

The baseline form selects one retained before run and all its repeats in this project. It also works without hooks and excludes conversation events. Replace 42 with the before run ID. Write the output outside the project to avoid counting the report itself in the current Git snapshot.

The read-only MCP tool `whatdid_development_report` returns the JSON form. Supply exactly one of `{"session":"SESSION"}` or `{"baseline_id":42}`. The history database must already exist. The tool never replays a command.

- **Code changes.** The first and last retained checkpoint counts are sampled before launching each measured command, ordered by run ID. The delta subtracts the first working-tree counts from the last. It is null for a single checkpoint, unavailable snapshots, truncation or unknown line counts. It does not count distinct edits or committed changes. Current working-tree counts are collected separately at report time and may include later work. No file paths or patch contents are included.
- **Commands.** Counts include all retained tool calls, even unpaired events. Unknown exits stay separate from failures. The report lists up to ten most frequent observed basenames. A call may wrap a measured run, so the two counts overlap.
- **Resources.** Only selected checkpoint runs supply measured resources. Wall time sums individual durations and can overlap. CPU sums runs with both user and system counters. Memory is the highest individual peak. Read and write totals use available OS counters. Coverage counts identify partial totals. No observations gives null, while an observed zero stays zero.
- **Performance.** Counts cover all successful pairs, including repeats against the same baseline. Shorter and longer refer to elapsed time, with no significance threshold. Failed runs still contribute to resource totals. Pairs with a missing baseline or failed command are skipped. The most recent 20 valid comparisons include wall time, CPU, peak memory and I/O metrics in JSON. Percent changes can be unavailable for a zero baseline. Differences alone do not identify a cause.

## Optional RTK integration

Run `whatdid track list` from the directory where you installed the hooks. Other directories have separate session lists. When the user and project hook paths resolve to the same file, `track rtk` counts it once under the user scope.

whatdid works independently of RTK. RTK can rewrite commands and filter output. whatdid measures commands, observes tool calls and reports its own metrics. The installer leaves other hook entries in place. The whatdid hook returns `{}`, never runs RTK and never requests a rewrite. There is no need to install a second RTK hook.

```sh
whatdid track rtk
whatdid track report SESSION --ai
whatdid track report SESSION --rtk --markdown
whatdid track report --baseline 42 --rtk --json
```

`track rtk` checks absolute PATH entries and runs `rtk --version` when found. It counts direct `rtk hook codex` and `rtk hook antigravity` declarations in standard user and project `hooks.json` files. `multiple` flags more than one declaration per client for review. An unreadable or invalid file yields null. The counts do not establish activation or trust, and exclude inline TOML, plugins and custom scripts.

For ordinary agent commands, leave command selection to the client. A hook event for `rtk cargo test` is labeled `cargo`. Only recognized tool names are mapped. Other RTK calls keep the `rtk` label. Call identifiers keep pre, post and repeated callbacks on one row even if the client changes the command text. For an explicit measurement use one of these paths.

```sh
whatdid track before -- cargo test
whatdid track before -- rtk cargo test
```

The second includes RTK's overhead. Repeat the same invocation with `track after RUN_ID`. Recognized wrapped checkpoints use a separate label such as `rtk:cargo`, so they cannot be compared accidentally with direct Cargo checkpoints. The remaining arguments are never stored or compared.

Only `track report --rtk` requests savings. After a version check, it runs `rtk gain --project --format json` in the current project. Each probe has a two-second timeout and 64 KiB stdout limit. The optional `rtk_project` field reports RTK's cumulative project estimates across sessions. These values are neither a session delta nor a billing measurement. whatdid never adds RTK command counts to hook or run totals, persists the gain response, or falls back to global statistics. Missing RTK gives `not_found`. A timeout, unsupported version response or invalid statistics gives `unavailable`. Both leave the development report usable.

`track report --ai` and `whatdid_development_report` with `"compact":true` return aggregate counts, saved Git count changes and measured totals. They skip the live Git scan, command list and per-pair details. Request the full report for individual comparisons or I/O. MCP never launches RTK. To include the project estimate with compact CLI output, combine `--ai --rtk`.

## Compact reports

```sh
whatdid --ai --all --record --tag build -- cargo build
whatdid --session --ai
```

Read stdout for a single compact JSON object. Child output goes to stderr and can still contain sensitive data. Command reports include exit status, signal, elapsed and CPU times in nanoseconds, peak memory and I/O in bytes, I/O source and observation duration. Missing counters and disabled sections are null. File totals compare snapshots and cannot attribute changes to the command. Process counts cover observed spans only and can miss short-lived children. Check scan errors, incomplete scans and truncation before interpreting totals.

Session reports give Git status counts, file and line totals, unknown line counts and truncation. These describe the working tree, including pre-existing edits. Both formats omit paths, arguments, diffs and sample arrays. Use `--json` for full details.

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
| `whatdid_ai_sessions` | List conversations or show recent tool calls and checkpoint IDs for one session (history builds). |
| `whatdid_development_report` | Summarize retained evidence for a project session or baseline ID (history builds). |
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
