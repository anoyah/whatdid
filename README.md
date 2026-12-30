# whatdid

**DevTools for your terminal.**

Understand what happens when you run a command.

[简体中文](README.zh-CN.md) · [CLI](docs/CLI.md) · [Comparison](docs/COMPARISON.md) · [Stability](docs/STABILITY.md) · [AI & MCP](docs/AI.md) · [Distribution](docs/DISTRIBUTION.md) · [Roadmap](ROADMAP.md)

Run a command and inspect its resource costs when it finishes. One binary, no configuration, daemon, telemetry or project-local logs.

## Product direction

- **Resource Analysis** tracks CPU, memory and I/O over time.
- **Filesystem Impact** compares scoped snapshots and shows changed files, logical byte deltas and optional text diffs.
- **Execution Timeline** maps sampled process lifetimes, overlapping work and the longest observed child spans.
- **Visual Reports** render in the terminal, as standalone offline HTML files and in a live TUI.

The working name is whatdid. Naming will be reviewed before public release.

## Build from source

Install stable Rust, then run these commands at the repository root.

```sh
cargo install --path crates/whatdid-cli --locked
whatdid cargo build
whatdid --processes -- cargo build
whatdid --all -- npm install
whatdid --files --exclude 'vendor/' -- npm install
whatdid --low-overhead -- git status
whatdid --ascii -- git status
whatdid --json -- cargo test > report.json
whatdid --all --diff --html report.html -- cargo test
```

By default the summary goes to stderr so stdout remains pipeable. JSON reserves stdout and directs both child streams to stderr. The child keeps its exit code. Arguments and environment are omitted from reports. Child output may still contain secrets.

## Benchmarking, Markdown, schemas and completions

```sh
whatdid --bench --runs 10 --warmup 2 -- cargo build --release
whatdid --bench --baseline baseline.json --max-regression 10 -- cargo test
whatdid --bench --markdown -- cargo test > bench.md
whatdid --schema report > report.schema.json
whatdid --completions zsh > _whatdid
```

Press Ctrl+C during a benchmark to stop further iterations. Interrupted benchmarks exit with code 130 and omit partial statistics.

Distribution templates for Homebrew, Scoop, crates.io and GitHub Releases are documented in [docs/DISTRIBUTION.md](docs/DISTRIBUTION.md).

## AI session summaries and read-only MCP

[RTK integration](docs/AI.md#optional-rtk-integration) is optional. Check local registration with `whatdid track rtk`. Use `whatdid track report SESSION --ai` for compact JSON and add `--rtk` to include project-wide token savings estimates. Normal runs and hooks never invoke RTK automatically.

Generate an [AI development report](docs/AI.md#ai-development-reports) for a conversation or a measured baseline. Reports separate Git snapshots, tool calls, measured resources and performance changes.

```sh
whatdid track report SESSION
whatdid track report SESSION --markdown > ../task.md
whatdid track report --baseline RUN_ID --json
```

For automatic command tracking, run `whatdid track install codex` or `whatdid track install antigravity` at the project root and review the hooks in your client. Inspect conversations with `whatdid track list` and `whatdid track show SESSION`. For measured comparisons, run `whatdid track before -- cargo test`, edit the code, then `whatdid track after RUN_ID -- cargo test`. Hook intervals can include approval time.

Run `whatdid track list --all` from any directory to list all retained AI sessions by project hash. Run `show` and `report` from the original project root.

Run `whatdid init codex` or `whatdid init antigravity` in the target repository, then reload MCP. See [setup and scope](docs/AI.md).

```sh
whatdid --ai --all -- cargo test
whatdid --session --ai
whatdid --session
whatdid --session --json
whatdid --mcp --root .
```

`--session` summarizes Git status, per-file line changes and language breakdown read-only. `--mcp` exposes 6 strictly read-only tools over stdio JSON-RPC 2.0 for AI assistants. See [Claude Code and Codex CLI examples](docs/AI.md).

## Local history, comparisons and trends

```sh
whatdid --record --tag ci -- cargo build
whatdid --history --program cargo
whatdid --compare prev..latest --program cargo
whatdid --trends --tag ci --since 7d
whatdid --prune --keep-days 30
```

Recording is strictly opt-in and uses a local SQLite database with owner-only permissions on Unix (`0600`) and `secure_delete = ON`. Arguments, environment variables, working directories, file paths, hashes and diffs are never stored; pass `--private` to omit the executable basename as well. See [history semantics](docs/CLI.md#history-comparisons-and-trends).

## Live TUI and observer sessions

```sh
whatdid --live --all -- cargo build
whatdid --watch --pid 12345
whatdid --watch --root ./src
whatdid --watch --pid 12345 --root ./src --html session.html
```

Use standard mode for commands that need the same terminal for input. Watch sessions retain up to 512 metadata events. See the [v0.6.1 audit](docs/AUDIT.md) for platform coverage and measurement limits.

`--live` opens an alternate-screen dashboard with live CPU, RSS and I/O sparklines, a dynamic process tree and recent file events (`1-3`/`Tab` switch views, `Space`/`p` pause, `j`/`k` scroll, `q` detach). `--watch` observes an existing PID and/or directory read-only without launching or terminating any process. See [live and observer semantics](docs/CLI.md#live-tui-and-observer-sessions).

## Standalone HTML reports

```sh
whatdid --html report.html -- cargo build
whatdid --all --diff --html run.html -- npm test
whatdid --json --html run.html -- cargo test > report.json
```

`--html PATH` writes a single self-contained offline file with no JavaScript or external requests. It includes inline SVG resource charts spaced by real timestamps, the process timeline when `--processes` or `--all` is enabled, and filterable file changes with optional hashes and diffs. Existing files are never overwritten. See [HTML report semantics](docs/CLI.md#html-reports).

## Which processes ran together?

```sh
whatdid --processes -- sh -c 'sleep .3 & (sleep .65; sleep .2) & wait'
whatdid --json --processes -- cargo test
```

An excerpt from the first command on macOS shows two overlapping branches.

```text
Processes  5 observed  /  4 concurrent (sampled)
Process [PID]                      0                        964.54 ms       Span
bash [75941]                       ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━  964.54 ms
├─ sleep [75942]                   ···━━━━━━━━━━━━━·················· ~338.60 ms
└─ bash [75943]                    ···━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━ ~867.83 ms
   ├─ sleep [75944]                ···━━━━━━━━━━━━━━━━━━━━━━━━━······ ~671.55 ms
   └─ sleep [75947]                ···························━━━━━━━ ~196.28 ms
```

Bars share a wall-time axis. A tilde marks an estimated child span. Short processes may run entirely between scans. Use --all to add file snapshots to process analysis. See [timeline semantics](docs/CLI.md#execution-timeline) for counter and attribution limits.

## What changed on disk?

```sh
whatdid --files -- cargo build
whatdid --hash --root src -- cargo fmt
whatdid --diff --root src --exclude '*.generated.rs' -- cargo fmt
whatdid --json --files -- npm install
```

File observation is opt-in. The default root is the current directory. The three modes compare metadata, BLAKE3 hashes or hashes with bounded text patches. Nested .gitignore rules apply by default. The terminal folds large groups and shortens long paths in the middle to keep filenames visible. JSON lists every observed change.

```text
Files  .  ·  +7  ~1  -1  ·  +1 B
~ a.txt                         0 B
+ added                        +6 B
- old                          -5 B
▸ build/ (6 files)              0 B
```

The counts show additions, modifications and deletions. Concurrent edits can appear and temporary files can disappear between snapshots. A change does not prove which process made it. Review paths and patches for sensitive information before sharing. See [scope, limits and examples](docs/CLI.md#filesystem-impact).

## Reading a resource report

This excerpt comes from a local run that alternated computation with five 8 MiB temporary file writes.

```text
✓ whatdid  exit 0
Wall 1.341 s  ·  User 530.27 ms  ·  System 25.81 ms  ·  Peak RSS 54.89 MiB
Avg CPU 41.5%  ·  Read 2.00 MiB  ·  Write 40.00 MiB
CPU      ▇▄▂▇▁▅▄▂▇▁▅▄
RSS      ▄▄▅▅▅▆▆▇▇▇██
Read/s   █▁▁▁▁▁▁▁▁▁▁▁
Write/s  █▁█▁▁█▁█▁▁█▁
```

The summary adapts to terminal width. Each chart's `max` is the largest retained sample for the directly launched process. Sampled RSS can differ from the OS-reported Peak RSS.

One busy CPU core is 100%. Very short commands may finish before a chart is available. I/O counters depend on OS accounting and caching. Windows includes non-disk transfers. See [measurement scope](docs/CLI.md#resource-measurements). Use `--low-overhead` to skip periodic sampling and I/O probes.

See [platform limits](docs/STATUS.md), [development](CONTRIBUTING.md) and [security](SECURITY.md).

Licensed under [MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE).
