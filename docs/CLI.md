# Command line

`whatdid track list [--all]` prints a JSON array, newest activity first. The default lists up to 50 sessions for the current directory. `--all` lists every retained session in the selected history database and adds the project hash as `project` to each row.

`whatdid track report (SESSION | --baseline RUN_ID) [--json | --markdown | --ai] [--rtk]` prints an AI development report to stdout. Run from the original project root with a history-enabled build. See [coverage and interpretation](AI.md#ai-development-reports).

`whatdid track rtk` reports optional RTK discovery and hook declarations in JSON. Only an explicit `--rtk` on a report requests [project-wide savings](AI.md#optional-rtk-integration).

With the history feature, `whatdid track install <codex|antigravity>` enables project hooks. Use `whatdid track list` and `whatdid track show SESSION` to inspect observed command calls. Run `whatdid track before [--session SESSION] -- PROGRAM [ARG...]`, edit, then `whatdid track after RUN_ID -- PROGRAM [ARG...]` from the same directory. See [tracking scope and retention](AI.md). Use `whatdid -- track ...` to wrap an executable named track.

`whatdid init <codex|antigravity> [--root DIR] [--config PATH]` registers a local MCP server. The leading word `init` is reserved. Use `whatdid -- init ...` to execute a program named init.

`whatdid --ai [--all] -- PROGRAM [ARG...]` and `whatdid --session --ai` emit [compact JSON](AI.md). Child streams go to stderr. This separate format leaves `--json` unchanged.

`whatdid [--ascii] [--json] [--html PATH] [--live] [--low-overhead | --processes | --all] [FILE_OPTIONS] [--] PROGRAM [ARG...]`

`whatdid --watch [--pid PID] [--files | --root DIR] [--exclude GLOB] [--no-gitignore] [--ascii] [--json] [--html PATH]`

Options after PROGRAM belong to the child. Use -- before ambiguous program names. Shell syntax requires explicitly running a shell. stdin is inherited. Human mode inherits stdout and stderr and appends the summary to stderr. NO_COLOR disables styling. Redirected summaries use plain ASCII.

With --json, stdout contains one JSON object followed by a newline. Both child output streams inherit stderr. The original fields exit_code, signal (Unix number or null), elapsed_ns, user_cpu_ns, system_cpu_ns and peak_memory_bytes remain at the top level. Version 0.2 adds resources. Missing measurements are null. The protocol is experimental.

Normal exit codes pass through. Unix signals map to 128 plus the signal number. Missing executables return 127, other launch failures 126, internal errors 125 and syntax errors 2. CLI errors before execution are diagnostics on stderr without a measurement report.

## Examples

On Unix, executable scripts need a valid shebang or an explicitly named interpreter. The launcher searches PATH for bare program names. With PATH unset it searches /usr/bin and /bin. When consuming JSON, keep stderr separate from stdout. Merging them with 2>&1 also merges child output into the report stream.

```sh
whatdid cargo build
whatdid npm install
whatdid --low-overhead -- cargo build
whatdid -- git ls-files | wc -l
whatdid --json -- cargo test > report.json
NO_COLOR=1 whatdid --ascii -- git status
```

Wall time includes process launch and waiting. User and System are CPU durations. Peak RSS is displayed in MiB. Unix accounting can include waited descendants according to OS rules. Windows measures the launched process. Neither measures simultaneous process-tree memory.

On Unix the child shares the foreground group. Terminal Ctrl+C reaches the group and the wrapper waits for the child. Directed INT, TERM, HUP and QUIT signals are relayed to the direct child while waiting. Windows relies on shared console delivery of Ctrl+C and Ctrl+Break. A child may handle or ignore an interrupt.

## Benchmarking, Markdown, schemas and completions

Use `--runs N` for the measured iteration count. Ctrl+C during warmup or measurement stops further iterations after the current child exits. The wrapper returns 130 without emitting a partial benchmark report. Ordinary nonzero child exits during measurement still count as failed samples.

```sh
whatdid --bench --runs 10 --warmup 2 -- cargo build --release
whatdid --bench --json -- cargo test > baseline.json
whatdid --bench --baseline baseline.json --max-regression 10 -- cargo test
whatdid --bench --markdown -- cargo test > bench.md
whatdid --markdown -- git status > report.md
whatdid --schema benchmark > benchmark.schema.json
whatdid --completions zsh > _whatdid
```

`--bench` runs unmeasured warmup iterations followed by measured runs using the existing low-overhead-compatible runner (no shell, preserves argv and privacy). Statistics include mean, median, sample standard deviation, min, P95, P99 and max. Combine `--bench` with `--files`, `--root`, `--exclude` or `--no-gitignore` to record per-run metadata filesystem deltas (`files_delta_bytes`) on each measured iteration. When `--baseline` is provided, median wall time is compared against either a `BenchmarkReport` (`wall_ns.median`) or a single `Report` (`elapsed_ns`); regressions above `--max-regression` exit with status `1`.

See [distribution and packaging](DISTRIBUTION.md) for Homebrew, Scoop, crates.io and GitHub Releases templates.

## AI session summaries and read-only MCP

```sh
whatdid --session
whatdid --session --root /path/to/repo --json
whatdid --mcp --root /path/to/repo --history-db /path/to/history.db
```

`--session` performs read-only Git inspection (never invokes a shell or mutates the index) and reports branch, short HEAD commit, dirty/staged/unstaged/untracked counts, per-file line additions/removals and a language breakdown. Outside a Git repository it exits with status `2`.

`--mcp` starts a newline-delimited JSON-RPC 2.0 MCP server over stdio exposing strictly read-only tools (`whatdid_session_summary`, `whatdid_history_list`, `whatdid_history_show`, `whatdid_history_compare`, `whatdid_history_trends`, `whatdid_history_stats`). See [AI and MCP integration](AI.md) for Claude Code and Codex CLI configuration examples.

## History, comparisons and trends

History storage is strictly opt-in. Normal `whatdid` runs do not create or modify any database file unless `--record` is specified.

```sh
# Record summary metrics (no args, env, file paths or diffs stored)
whatdid --record -- cargo build
whatdid --record --tag release -- cargo build --release
whatdid --record --private -- my-tool

# Query and inspect
whatdid --history
whatdid --history --tui
whatdid --history --program cargo --tag release --status ok --since 7d --limit 10
whatdid --history-show 42
whatdid --history --json

# Compare and analyze trends
whatdid --compare 10..15
whatdid --compare prev..latest --program cargo
whatdid --trends --program cargo --since 30d

# Retention and privacy management
whatdid --history-stats
whatdid --prune --keep-days 30
whatdid --prune --keep-last 100
whatdid --delete 42
whatdid --clear-history --yes
```

Override the default database path with `--history-db PATH` or `WHATDID_HISTORY_DB`. Default locations are:

- macOS: `~/Library/Application Support/whatdid/history.db`
- Linux: `$XDG_DATA_HOME/whatdid/history.db` or `~/.local/share/whatdid/history.db`
- Windows: `%LOCALAPPDATA%\whatdid\history.db`

For privacy, SQLite stores only the executable basename (omitted with `--private`), an optional user-supplied `--tag`, exit status, resource counters and aggregate file/process counts. Command arguments, environment variables, working directories, file paths, hashes and text diffs are never persisted. On Unix, newly created database directories use mode `0700` and database files use `0600`, with `PRAGMA secure_delete = ON` enabled.

## Live TUI and observer sessions

In 0.6.1, use standard command mode for interactive programs that read from the same terminal. Live keys and a child reading the controlling terminal can compete for input. Piped child stdin stays separate. If the controlling terminal cannot be opened, live display can still run without keyboard controls. Windows console keys require native validation. In live command mode pause freezes the display while measurement continues. Detach restores the terminal and waits for the child.

Watch mode accepts metadata events only. PID zero, inaccessible or already exited targets, and `--watch` with `--hash` or `--diff` return 2. The observer ends when it detects target exit, loss of access or a changed root birth token. Its exit code describes the observer. Target exit status and final CPU times are unavailable. Peak RSS is the highest sampled root value. Resource I/O is relative to the initial reading, with unknown baselines left null. Process span counters can include work before attachment. The first transfer rate uses elapsed session time, including setup.

Event totals and changes describe the most recent 512 events. `files.dropped_events` counts earlier discarded events, independently of scan errors. A rename appears as a deletion and an addition when both paths are in scope. A poll can miss intermediate changes. A watch session has no guaranteed final scan at target exit.

Use `--live` to display an alternate-screen live dashboard while a command runs. It conflicts with `--json` and `--low-overhead`. If stderr is not a terminal, `whatdid` prints a short notice and runs the command with the standard summary.

```sh
whatdid --live -- cargo build
whatdid --live --all -- npm test
whatdid --live --all --html run.html -- cargo test
```

Interactive keys (read from `/dev/tty` on Unix so child stdin pipes stay untouched):

- `1`, `2`, `3` or `Tab`: switch between `Overview`, `Processes` and `Files`.
- `Space` or `p`: pause/resume live updates (`--watch` skips polling while paused).
- `j`/`k` or `Up`/`Down`: scroll the process tree or file event list.
- `q`: detach the live UI (command mode keeps waiting for the child) or stop an independent observer session.

Use `--watch` for independent read-only observer sessions without launching a command. Combine `--pid PID` (external process sampling and descendant tree) and/or `--files` / `--root DIR` (bounded metadata-diff file events). Observer sessions never signal, stop or reap the watched PID. With `--json` (or when stderr is redirected), `--watch` emits a standard report when the observed PID exits or `Ctrl+C` interrupts observation.

```sh
whatdid --watch --pid 12345
whatdid --watch --root ./src
whatdid --watch --pid 12345 --root ./src --html session.html
whatdid --watch --pid 12345 --json > watch.json
```

Live file events poll scoped metadata snapshots (`size` and `mtime`) with the same `.gitignore`, exclusion and symlink-safety rules as `--files`. Event history keeps the latest 512 entries and tracks dropped counts and scan errors. Transient edits between polls and same-size/same-mtime rewrites may be missed, and events cannot attribute writes to a specific PID.

## HTML reports

Use `--html PATH` to save a standalone offline HTML file alongside the normal terminal summary or JSON output. The destination must be a new filename inside an existing directory; `-`, directories, missing parent directories and existing files (including symlinks) fail before launch with status 2.

The report is written via a temporary file in the destination directory and committed without replacing an existing file. If the child creates the destination during execution, `whatdid` prints a diagnostic on stderr, leaves the child's file intact and still emits the normal summary or JSON and child exit status. A failed spawn creates no file. In human mode, stderr appends `HTML → PATH` (or `HTML -> PATH` in ASCII).

HTML reports contain no JavaScript, no external requests and a restrictive Content Security Policy (`default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'`). They include:

- Summary metrics (wall time, average CPU, peak RSS, CPU time and exit code or signal).
- Inline SVG charts for CPU, resident memory, read rate and write rate spaced by real timestamps, with gaps for missing observations and a collapsible sample table.
- When `--processes` or `--all` is enabled, a hierarchical process timeline sharing the wall-time axis with estimated span markers, longest child rankings and limited-observation warnings.
- When file observation is enabled, CSS-only filters (All, Added, Modified, Deleted), logical byte deltas, optional BLAKE3 hashes and bounded unified diffs.

Command arguments and environment variables are omitted. Review child file paths, hashes and diffs for sensitive information before sharing an HTML report.

## Execution Timeline

The terminal separates the process tree from resource totals with a blank line. When space permits, the axis runs from zero to elapsed wall time. The Span column uses `~` for estimated child durations. Compact rows shorten names to preserve PIDs.

Use `--processes` for process discovery and `--all` for process discovery plus file observation. File mode defaults to metadata and can be upgraded by --hash or --diff. Either process option conflicts with --low-overhead and returns usage status 2 if combined. Default reports retain the original resource scope and omit the processes field.

```sh
whatdid --processes -- cargo build
whatdid --all --exclude 'vendor/' -- npm install
whatdid --json --processes -- cargo test
```

The tree shows up to 14 processes in depth-first order, followed by up to three longest observed child spans. The root is excluded from the ranking. At sufficient width every bar shares the root's wall-time axis. Bars mark presence, including waiting time. ASCII uses # for occupied cells. Very narrow terminals show names and durations without bars.

The first scan is scheduled immediately. Subsequent target delays are 50 ms for the first 10 seconds, 100 ms until 60 seconds, 250 ms until 10 minutes and 500 ms thereafter. Discovery and scheduling add latency. Process observation stops at root exit. It neither waits for detached descendants nor terminates them. A reparented process may disappear from view. Processes that begin and end between observations can be missed.

The JSON processes object contains the following fields.

| Field | Interpretation |
| --- | --- |
| spans | Parent-first records. id is the local array index, parent_id links to the first observed parent. The root is id 0. pid is the OS PID and name is the last observed process name. |
| scans, incomplete_scans, truncated | Number of attempts, incomplete attempts and whether the 4,096-process limit was reached. Zero scans means only the root was available. |
| peak_concurrent | Largest number of visible processes in a complete scan, including the root. |
| sampled_cpu_ns | Sum of the largest observed direct CPU counters for each identity. The original command's final OS accounting stays separate. |
| peak_rss_sum_bytes | Maximum sum of current RSS in one complete scan with all RSS values present. Shared pages can count more than once. |
| read_bytes, write_bytes | Sums of per-process counters where additive. Linux reports null for tree I/O because waited children may already be included. Windows counts non-disk transfers too. |
| longest_child_ids | Up to three local IDs ranked by descending span_ns. |

Each span has first_seen_ns and last_seen_ns relative to launch. missing_by_ns records the first subsequent complete scan without that identity, or confirmed PID replacement. A null value means disappearance was not observed. The root uses the measured command interval. A child's span_ns runs from first observation to missing_by_ns or the observation boundary, whichever applies. A tilde marks this estimate. It is neither an exit event nor an exact runtime. Use last_seen_ns for the last positive observation.

Per-span cpu_ns, peak_rss_bytes, read_bytes and write_bytes are observed counter maxima. Missing values are null. A missing contributor makes the relevant cumulative sum unavailable. Sampled totals can miss work between scans, especially near exit. Tree totals must not be added to top-level resource fields. When file analysis is enabled, snapshots cannot identify which child made a change.

## Filesystem Impact

Wide terminals label added, modified and deleted counts and the net change in logical bytes. Narrow terminals use `+`, `~` and `-`. Long paths may omit middle components. Use JSON for unabridged paths.

Without file options, whatdid performs no directory scans and omits the JSON files field. Any option in this table enables observation. Options must precede PROGRAM.

| Option | Behavior |
| --- | --- |
| --files | Compare file lengths and modification times. Equal sizes and preserved or coarse timestamps can hide changes. |
| --hash | Stream file contents through BLAKE3. Content equality suppresses timestamp-only changes. |
| --diff | Include BLAKE3 and bounded unified text hunks for additions, modifications and deletions. |
| --root DIR | Observe an existing directory, defaulting to the launch directory. The child working directory stays unchanged. |
| --exclude GLOB | Repeat to exclude gitignore-style patterns. Quote globs. Negation and comment patterns are rejected. |
| --no-gitignore | Disable .gitignore filtering within the root. Custom exclusions still apply. |

The most detailed requested mode wins. File options also work with --low-overhead, which only controls resource sampling. An invalid root or exclusion prevents launch and returns 2. The pre-scan finishes before wall timing starts. The post-scan starts after exit, even for a failed command. Snapshot time adds to user-visible latency.

Only regular files count, including hidden files. The root is resolved once. Descendant links, Windows reparse points, special files, empty directories and .git entries are skipped. Nested .gitignore rules apply even without a repository. Rules above the root, global Git ignores and index state are not consulted. Ignored directories are pruned. A path skipped on either scan is excluded from comparison. Unreadable paths, invalid or oversized ignore files (over 1 MiB) and detected races can produce partial results. Check scan_errors before interpreting an empty list.

The terminal shows the requested root, +added, ~modified, -deleted and the signed net change in logical file bytes. Hard links count per path. Sparse allocation, compression and shared blocks can make physical usage differ. Top-level directories with more than five changes are folded. Up to 12 rows and 60 patch lines are shown. Use --json for the full change list. Keep redirected output outside the observed directory or exclude it.

The optional JSON files object includes root, mode, gitignore, exclusions (pattern count), added, modified, deleted, delta_bytes, scan_errors and changes. Each change includes a relative path, kind, before_bytes, after_bytes and delta_bytes. A missing side is null. Non-UTF-8 paths also carry path_bytes_hex from the platform OS string encoding. Hash modes add before_hash and/or after_hash for existing sides. In diff mode, diff contains unified hunks or diff_omitted explains a skipped patch. Binary or non-UTF-8 files, files over 64 KiB, snapshots over the 8 MiB retained-text budget and patches over the remaining 1 MiB total patch budget can omit text. Hashes remain available for successfully read files.

Snapshots observe state at two times. They cannot establish authorship, see transient changes or distinguish renames from deletion plus addition. Concurrent edits and redirection can affect results. Avoid sensitive roots. A deleted file's old contents can appear in a patch.

## Resource measurements

The terminal summary fits up to four metric columns. At 42 columns or wider, trend rows show `max` for the retained samples of the direct process. CPU uses a scale of at least 100%, while RSS and transfer rates scale independently. A sampled RSS maximum can differ from the OS-reported Peak RSS. Narrower windows omit the annotations before dropping charts below 12 columns.

`resources.average_cpu_percent` is 100 times final user plus system CPU time divided by wall time. One fully busy core is 100%. The average follows final OS accounting, which can include waited descendants on Unix. Periodic probes target the direct command. A compiler launched by a build tool can therefore be absent from the charts.

Each entry in `resources.samples` contains elapsed_ns since launch, cpu_percent over the observed interval, rss_bytes and cumulative read_bytes and write_bytes. CPU and transfer rates start from zero counters at launch. The sampler targets 100 ms for the first 10 s, 250 ms until 60 s, 1 s until 10 minutes and 5 s thereafter. Actual timestamps include scheduling jitter. Older samples are thinned when the 512-point buffer fills. No per-run files are created.

`resources.io_source` identifies how to interpret read_bytes and write_bytes. These fields in resources contain the last available counters. io_elapsed_ns gives their observation time relative to launch. A tilde before Read or Write indicates that the final probe was unavailable.

| Source | Meaning |
| --- | --- |
| macos_diskio | Darwin process disk bytes from proc_pid_rusage |
| linux_proc_io | Storage read_bytes and write_bytes in /proc/PID/io, potentially including waited children |
| windows_process_io | ReadTransferCount and WriteTransferCount, including file, device and other process I/O |

Caching, delayed writes, permissions and platform accounting affect these values. They cannot identify changed files or the physical traffic on a specific drive.

Charts run left to right by retained sample order. Columns show the maximum available value in each bucket. The CPU scale spans at least 100%. RSS and transfer rates use independent observed peaks. A question mark marks an empty bucket. Charts need at least two valid points and 12 columns. Idle transfer series are hidden. Redirected output and --ascii use ASCII charts.

With `--low-overhead`, the wrapper waits without starting a sampler or probing I/O. The average CPU percentage and original exit accounting remain available. The samples array is empty and I/O fields are null. A very short command in default mode can also have an empty array.
