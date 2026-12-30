# Roadmap

**DevTools for your terminal.** Understand what happens when you run a command.

Resource Analysis explains cost. Filesystem Impact shows changes. Execution Timeline shows when processes ran. Visual Reports present evidence in the terminal, a standalone HTML file and a live TUI.

- [x] AI tracking — List retained sessions across projects with `whatdid track list --all`.

- [x] v0.1.0 — Execution, argv and streams, status, signals, elapsed and CPU time, peak memory, terminal and JSON reports
- [x] v0.2.0 — CPU utilization, memory samples, OS I/O counters, Unicode and ASCII trends, adaptive sampling and low-overhead mode
- [x] v0.3.0 — Filesystem Impact. Before/after snapshots, additions, changes, deletions, space deltas, file diffs, hashes, gitignore, exclusions, directory folding, scope and attribution limits
- [x] v0.4.0 — Execution Timeline. Child discovery, process tree, lifecycle, overlapping spans, aggregate resources and slowest processes
- [x] v0.5.0 — Standalone offline HTML reports with resource charts, file changes and a process timeline
- [x] v0.6.0 — Live CPU, memory and I/O charts, dynamic tree, file events and independent observer sessions
- [x] v0.6.1 — Audit v0.1–0.6, harden observer accounting and terminal handling, measure release overhead and large snapshots
- [x] v0.7.0 — SQLite history, queries, performance comparisons, trends, retention and privacy
- [x] v0.8.0 — AI session file summaries, line changes, language breakdown, Git analysis, read-only MCP and Codex/Claude Code examples
- [x] v0.9.0 — Benchmark and distribution. Repeated runs, warmup, mean, median, standard deviation, P95/P99, regression checks, Markdown, JSON Schema, completions, Homebrew, crates.io, Scoop, GitHub Releases and platform binaries
- [x] v1.0.0 — Stable CLI and JSON, performance and platform validation, complete documentation, website and demos
- [x] AI integration P0 — Codex and Antigravity registration, compact command and Git reports, optional compact MCP session summaries
- [x] AI integration P1 — Project command hooks, conversation tracking and paired performance checkpoints with Git counts
- [x] AI integration P2 — AI development reports by session or baseline, with terminal, Markdown, JSON and read-only MCP output
- [x] AI integration P3 — Optional RTK diagnostics, compatible command hooks, project savings and compact development reports
  - [x] Count shared user and project hook files once while detecting separate registrations

Keep whatdid as the working name. Review naming and command and package conflicts before public release, including any proposed wd alias. Track adoption toward 10,000 GitHub stars separately from engineering milestones.

## Release checks

- [x] Review overlapping process spans and long file paths in 40- and 80-column terminal summaries on macOS.

- [x] Review terminal resource summaries at 40, 60, 80 and 100 columns on macOS.

- [x] Verify Ctrl+C during benchmark warmup and measurement on macOS, including a child that exits successfully.

- [x] Audit execution, signal handling, stream isolation and unsupported executable formats.
- [x] Validate Apple Silicon resource units, terminal layouts and paired launch overhead.
- [x] Run debug and release tests locally and cross-check the other five targets with Clippy.
- [x] Verify adaptive intervals, bounded sample retention, resource JSON, terminal graphs and the low-overhead path on Apple Silicon.
- [x] Validate file snapshots, scoped ignore rules, same-size rewrites, text patches, partial results and terminal folding on Apple Silicon.
- [x] Validate nested and overlapping processes, PID reuse, bounded history, resource aggregation and timeline rendering.
- [x] Run Linux ARM64 workspace tests in an offline container, including /proc parent discovery without task children files.
- [x] Validate standalone offline HTML reports, resource SVG charts, process timeline lanes, CSS-only file filtering, CSP isolation and no-clobber file creation on Apple Silicon.
- [x] Validate live TUI frame rendering, interactive tab/pause/scroll controls, bounded file event polling and independent read-only `--watch --pid` / `--root` observer sessions on Apple Silicon.
- [x] Validate opt-in SQLite history recording, privacy isolation (no argv/env/paths stored), filtering, comparisons, trends, retention pruning and secure deletion on Apple Silicon.
- [x] Validate read-only AI session summaries (`--session`), line changes, language breakdown, Git analysis and stdio JSON-RPC 2.0 MCP server (`--mcp`) on Apple Silicon.
- [x] Validate repeated benchmarking (`--bench`), warmup, statistics (mean, median, stddev, P95/P99), regression checks, Markdown reports, Draft 2020-12 JSON Schemas, shell completions and distribution templates on Apple Silicon.
- [x] Validate v1.0.0 stability contract, Draft 2020-12 schema conformance, stripped release metrics, offline static website and reproducible demo script on Apple Silicon.
- [x] Verify Linux x86_64 and native Windows behavior in GitHub Actions CI, including Rust 1.101 Clippy and Windows early pipe closure.
- [x] Measure wrapper RSS at 30 seconds and one-minute idle overhead on Apple Silicon.
- [x] Benchmark compact metadata snapshots at 100,000 files, including 10,000 modifications, and compare default and low-overhead startup.
- [ ] Characterize long-path trees and write-heavy tail latency across storage devices.
- [ ] Repeat sustained CPU and memory measurements under load and validate Windows console input on native hardware.
