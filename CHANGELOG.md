# Changelog

## 1.4.0 — Unreleased

- Add `whatdid track list --all` to list retained AI sessions across projects from any directory, including the project hash.

- Fix a false duplicate RTK hook warning when running `track rtk` in the Codex user's home directory.

- Add optional RTK diagnostics and project savings in development reports. Recognized RTK hooks retain one call per invocation. Explicit wrapped checkpoints use separate program labels. Add compact development reports through `--ai` and MCP `compact: true`. Default output retains its previous fields.

- Add `track report` and the read-only `whatdid_development_report` MCP tool. Summarize Git counts, command activity, measured resources and paired performance by conversation or baseline.

- Add opt-in project hooks for Codex and Antigravity, automatic AI conversation tracking, read-only MCP session queries and measured before/after checkpoints. SQLite schema 2 upgrades existing run databases on writable open. Use `whatdid -- track ...` for an executable named track.

- Add Codex and Antigravity MCP setup, compact command and session JSON (`--ai`) and optional MCP session counts (`compact: true`). A leading `init` now selects setup. Use `whatdid -- init ...` to wrap an executable named init.

- Separate process and file sections, label the timeline axis and file totals, and retain PIDs and filename endings in compact terminal reports.

- Align terminal resource metrics in responsive columns, preserve compact status markers and show sampled maxima beside color-coded trends when space permits.

- Stop benchmark repetitions after an interrupt, including during warmup. Clarify the benchmark invocation in help and label the live dashboard's `q` action as detach.

- Integrate opt-in filesystem impact observation (`--files`, `--root`, `--exclude`, `--no-gitignore`) into `--bench` so repeated runs no longer silently ignore file flags.
- Add optional `files_delta_bytes` (`BenchmarkReport`) and `files` (`BenchRun`) fields with `skip_serializing_if = "Option::is_none"` to preserve full v1.0 JSON backward compatibility when file observation is disabled.
- Render `File Δ` / `File dB` stats and last-run `+added ~modified -deleted` summary in terminal benchmark tables and `File Delta` in Markdown reports.
- Fix Windows early pipe closure leakage by clearing `HANDLE_FLAG_INHERIT` on original standard handles before `Command::spawn()` (`274bc0a`), and switch `percent()` to `bool::then_some` for Rust 1.101 Clippy (`b6277cb`).
- Add draft release notes in [docs/RELEASE_NOTES.md](docs/RELEASE_NOTES.md).

## 1.3.0 — Unreleased

- Add an interactive alternate-screen history browser (`whatdid --history --tui`) with 4 views: `1 Runs`, `2 Detail`, `3 Compare`, and `4 Trends`.
- Supports `1-4`/`Tab` view switching, `j`/`k`/arrow row selection, `Space`/`p` to pin a comparison baseline (`*`), and `q`/`Ctrl+C` to exit cleanly. Falls back to the standard history table when stderr is not a TTY.
- Add pure, zero-I/O renderer in `whatdid-report::history_tui` and `Key::Tab(3)` mapping for `4` in `whatdid-platform`.

## 1.2.0 — Unreleased

- Make SQLite history an optional Cargo feature (`default = ["history"]`) in `crates/whatdid-cli`.
- Building with `--no-default-features` omits bundled SQLite 3 and shrinks the stripped macOS arm64 release binary from `4,705,232` to `2,823,680` bytes (**-40.0%**).
- In lean builds, history CLI actions exit with status `2` and an explicit diagnostic, and `--mcp` advertises only `whatdid_session_summary`.

## 1.1.0 — Unreleased

- Add `whatdid_regression_check` to the read-only MCP server (`--mcp`) to compare the latest recorded run against the median of prior matching runs (now 7 strictly read-only MCP tools).
- Add a reusable PR benchmark regression gate template ([`.github/workflows/benchmark-pr.yml`](.github/workflows/benchmark-pr.yml)).
- Add a positioning comparison guide against `time`, `hyperfine` and `strace`/`dtruss` ([docs/COMPARISON.md](docs/COMPARISON.md)).
- Record deep-path (20 levels × 10 files) and write-heavy (`dd` 16 MiB) release observations on Apple Silicon in [docs/BENCHMARKS.md](docs/BENCHMARKS.md).
- Audited the pre-existing `crates/whatdid-platform/src/win.rs` `Drop for RawTerminal` implementation: safe (field `File` destructor still runs to close `CONIN$`), left uncommitted as unrelated work.

## 1.0.0 — Unreleased

- Establish the v1.0 SemVer stability contract for CLI flags, exit codes, Draft 2020-12 JSON Schemas and privacy guarantees ([docs/STABILITY.md](docs/STABILITY.md)).
- Add schema conformance, version and exit-code contract tests in `crates/whatdid-cli/tests/contract.rs`.
- Add a zero-JS, zero-external-request static documentation website (`website/index.html`, `website/style.css`) with CSS-only interactive feature tabs and automatic light/dark theming.
- Add a reproducible end-to-end demo script (`docs/demos/run-demos.sh`) covering all core workflows.
- Record stripped release build size (`4,705,232 bytes`, including bundled SQLite 3) and `/usr/bin/true` benchmark measurements on Apple Silicon in [docs/BENCHMARKS.md](docs/BENCHMARKS.md).

## 0.9.0 — Unreleased

- Add repeated benchmarking (`--bench`, `--runs N`, `--warmup N`) with mean, median, sample standard deviation, min, max, P95 and P99 statistics across wall time, CPU time and peak RSS.
- Add CI regression checks (`--baseline PATH`, `--max-regression PCT`) accepting either a `BenchmarkReport` (`wall_ns.median`) or a single `Report` (`elapsed_ns`) and exiting with status `1` when exceeded.
- Add GitHub-flavored Markdown reports (`--markdown`) for both single commands and benchmarks. In single-command mode, `--markdown` routes child stdout to stderr so stdout contains clean Markdown.
- Add Draft 2020-12 JSON Schemas (`--schema report|benchmark|history|session`) and dynamic zero-dependency shell completions (`--completions bash|zsh|fish|powershell|elvish`).
- Add distribution templates and release automation: `.github/workflows/release.yml`, `packaging/homebrew/whatdid.rb`, `packaging/scoop/whatdid.json`, crates.io package metadata in `crates/whatdid-cli/Cargo.toml` and [docs/DISTRIBUTION.md](docs/DISTRIBUTION.md). Nothing has been tagged or published.

## 0.8.0 — Unreleased

- Add `whatdid-session` for read-only AI session summaries (`--session [--root DIR] [--json]`), Git working tree analysis (branch, HEAD short hash, staged/unstaged/untracked/conflict counts), per-file line additions/removals and language breakdown.
- Add `whatdid_session` portable types in `whatdid-core::session` and width-adaptive terminal/JSON rendering in `whatdid-report::session`.
- Add a strictly read-only, zero-network stdio JSON-RPC 2.0 MCP server (`--mcp [--root DIR] [--history-db PATH]`) exposing 6 read-only tools over session/Git analysis and local SQLite history, each annotated with `readOnlyHint: true`.
- Add Codex CLI and Claude Code integration examples in [docs/AI.md](docs/AI.md).

## 0.7.0 — Unreleased

- Add `whatdid-history` with opt-in local SQLite storage (`--record`, `--tag NAME`, `--private`, `--history-db PATH` / `WHATDID_HISTORY_DB`). Zero side effects when `--record` is omitted.
- Strictly preserve privacy: never store command arguments, environment variables, working directory paths, file paths, hashes or text diffs. Store only executable basename (omitted with `--private`), optional user tag, exit status, resource counters and aggregate file/process counts. Enforce owner-only permissions (`0700`/`0600`) on Unix and `PRAGMA secure_delete = ON`.
- Add history queries (`--history`, `--history-show ID`, `--program`, `--tag`, `--status ok|fail`, `--since SPEC`, `--limit N`), side-by-side performance comparisons (`--compare BASE..TARGET`, `prev..latest`, or `ID`), trend summaries with sparklines and min/median/mean/max/delta (`--trends`), and database metadata (`--history-stats`).
- Add retention and deletion controls (`--prune --keep-days DAYS --keep-last N`, `--delete ID`, `--clear-history --yes`), plus optional auto-pruning when combined with `--record`.
- Support both width-adaptive terminal tables/sparklines (Unicode, ASCII, `NO_COLOR`) and machine-readable `--json` output across all history commands.
- Add portable history types to `whatdid-core` and terminal/JSON formatters to `whatdid-report::history`.

## 0.6.1 — Unreleased

- Store command metadata in a compact path buffer and compare during the second traversal. Build a lookup index only if traversal order diverges. Skip option parsing for unambiguous command-only invocations.

- Fix live pause, idle input spinning on Darwin, raw terminal restoration on detach and fallback when the waiter cannot start. Add Windows console key handling (cross-checked at compile time only).
- Share final accounting between live and standard commands. Stop observer sessions on root identity changes and Unix zombies. Windows now checks process signaling rather than treating exit 259 as running.
- CLI change. Reject unavailable targets, PID zero and unsupported watch hash/diff requests with exit 2. Observer resource I/O now measures bytes since attachment. Missing baselines stay unavailable.
- Experimental JSON change. Event reports include `files.dropped_events`, preserve non-UTF-8 identity and report known before sizes. Terminal and HTML disclose dropped events.
- Reduce snapshot comparison and large event batch costs. See the [audit](docs/AUDIT.md) and [measurements](docs/BENCHMARKS.md).

## 0.6.0 — Unreleased

- Add `--live` to display an alternate-screen live TUI with dynamic CPU, memory and I/O sparkline charts, a live hierarchical process tree and recent file events while a command runs. Supports `1-3`/`Tab` view switching, `Space`/`p` pause, `j`/`k`/arrow scrolling and `q` detach without killing the command. Falls back cleanly on non-TTY stderr.
- Add independent read-only observer sessions via `--watch` with `--pid PID` and/or file observation (`--files`, `--root DIR`, `--exclude GLOB`, `--no-gitignore`). Works interactively in a terminal or emits standard summaries, JSON (`--json`) and standalone offline HTML (`--html PATH`) on exit.
- Seed cumulative counters when attaching to an already-running PID so the first sample does not report a spurious CPU spike.
- Add bounded live filesystem event polling (`EventStream`, `EventLog`, `EVENT_LIMIT = 512`) in `whatdid-fs` reusing existing scoped gitignore, exclusion and symlink-safety rules with zero new dependencies.
- Add cross-platform `terminal_size`, raw-mode `RawTerminal` input handling (Unix termios + `/dev/tty`, Windows stub) and external PID probing (`sample_pid`, `process_alive`, `process_name`, `processes_by_pid`) in `whatdid-platform`.
- Add `Tracker::snapshot` in `whatdid-process` and portable live snapshot/event types in `whatdid-core`.

## 0.5.0 — Unreleased

- Add `--html PATH` to save a standalone offline HTML report alongside the normal terminal summary or JSON output.
- Render summary metrics, time-spaced inline SVG resource charts (CPU, RSS, read/write rates) with gap markers and a collapsible sample table, a hierarchical process execution timeline and filterable filesystem impact with hashes and bounded unified diffs.
- Keep HTML reports self-contained with zero JavaScript, a restrictive Content Security Policy (`default-src 'none'`), automatic light/dark and print styling, control/bidi/HTML escaping and no command arguments or environment variables.
- Validate the destination before launch (exit 2) and write atomically without replacing existing files via a temporary file in the destination directory.

## 0.4.0 — Unreleased

- Add --processes for a sampled process tree with overlapping spans, peak observed concurrency, resource totals and the three longest observed child spans.
- Add --all to combine process discovery with scoped file snapshots. Both process options conflict with --low-overhead.
- Include an optional JSON processes object with local span IDs, parent links, observation bounds and partial scan indicators. Existing commands retain their report shape.
- Implement macOS libproc, Linux /proc and Windows Tool Help discovery. Fall back to a Linux parent index on kernels without task children files.

## 0.3.0 — Unreleased

- Add opt-in filesystem snapshots with --files, --root, repeatable --exclude and --no-gitignore.
- Compare file sizes and timestamps or opt into BLAKE3 with --hash and bounded unified text hunks with --diff.
- Report relative paths, additions, modifications, deletions, logical byte deltas and partial scans. Fold large directories in the terminal and retain per-file changes in the optional JSON files object.
- Preserve the original report shape when file observation is disabled. Document scope, privacy, scan cost and attribution limits.

## 0.2.0 — Unreleased

- Adopt “DevTools for your terminal” and schedule filesystem analysis, process timelines and standalone HTML for v0.3 through v0.5.
- Add CPU utilization, resident memory samples and platform-specific I/O counters with adaptive sampling and bounded retention.
- Render Unicode and ASCII trends for CPU, RSS and transfer rates. Add --low-overhead for final accounting only.
- Extend the experimental JSON report with resources while preserving the six original fields.

## 0.1.0 — Unreleased

- Run a foreground command with native arguments, inherited input and exit status propagation.
- Report elapsed time, user and system CPU time and peak resident memory using native OS accounting.
- Render adaptive summaries on stderr with Unicode, ASCII and NO_COLOR support.
- Reserve stdout for a single JSON report with --json.
- Add macOS, Linux and Windows CI, CLI integration tests and rendering snapshots.

### Quality review

- Launch Unix programs with posix_spawn and explicit PATH search. Executable text without a valid interpreter now returns 126 instead of falling back to a shell.
- Release unused pipe endpoints after spawn, preserve shared Windows handles and restore child SIGPIPE behavior on Unix.
- Retain the first directed signal during Unix startup after handler installation and stop forwarding before reaping the child.
- Fit summaries to narrow terminals and keep measurement units with their values when space allows.
- Cover raw arguments, private inputs, early EOF, signal status, resident memory and CPU unit conversions in regression tests.
