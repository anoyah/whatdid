# whatdid v1.4.0 Release Notes (Draft)

> Draft notes prepared locally. No tag, push or public release has been made.

**DevTools for your terminal.** Understand what happens when you run a command — one local binary, zero telemetry, no daemon, no cloud, and never persists command arguments or environment variables.

## Highlights

- **Resource Analysis**: wall time, user/system CPU, peak RSS, OS I/O counters, adaptive sampling, Unicode/ASCII sparklines and `--low-overhead`.
- **Filesystem Impact**: scoped before/after snapshots with `.gitignore`, exclusions, BLAKE3 hashes, unified diffs and now integrated into `--bench --files` to track artifact byte deltas across repeated runs.
- **Execution Timeline**: sampled process trees, overlapping spans, peak concurrency and longest observed children (`--processes`, `--all`).
- **Visual Reports**: adaptive terminal summaries, zero-JS offline HTML (`--html`), GitHub-flavored Markdown (`--markdown`), live dashboard (`--live`), read-only observer (`--watch`) and interactive history browser (`--history --tui`).
- **Opt-in SQLite History**: `--record`, queries, comparisons, trends, retention pruning and owner-only `0600` privacy. Build with `--no-default-features` to drop bundled SQLite 3 and cut stripped release size by 40% (2.69 MiB vs 4.49 MiB on macOS arm64).
- **AI & Read-Only MCP**: `--session` (Git status, line changes, language breakdown) and `--mcp` (7 strictly read-only JSON-RPC 2.0 tools for Codex CLI and Claude Code).
- **Benchmarking & CI**: `--bench --runs --warmup`, mean/median/stddev/P95/P99, `--baseline` regression checks, PR workflow template, Draft 2020-12 JSON Schemas and dynamic shell completions.

## Verification status

- Verified on Apple Silicon macOS: `cargo fmt`, strict Clippy (`-D warnings`) on both default and `--no-default-features` builds, 125 workspace tests (default) and 47 CLI tests (lean).
- Verified in offline Linux ARM64 Docker (`rust:1.100-bookworm`, `rustc 1.100.0`, `--network none`): 129 workspace tests (default, including `/proc` and non-UTF-8 path tests) and 47 CLI tests (lean).
- Verified on GitHub Actions CI across `macos-latest`, `ubuntu-latest` (x86_64) and `windows-latest` (fmt, strict Rust 1.101 Clippy, workspace tests and native Windows early pipe closure smoke check).
- Pending before public release: pre-release naming review and native interactive Windows console key validation.
