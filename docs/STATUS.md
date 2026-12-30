# Status

## 1.4.0 — implemented locally, unreleased

`track list --all` lists retained sessions across projects by hash. Default lists and MCP queries remain scoped to one project.

RTK diagnostics now count shared hook paths once. On macOS, 142 workspace tests passed and the installed release reported one user hook and no duplicate in both the home directory and the project root.

P3 adds optional RTK discovery, project-level savings and compact development reports. On macOS, 141 workspace tests and 51 lean CLI tests passed. Release checks used RTK 1.4.0, project gain JSON, a PATH without RTK, and simulated client events passed through the installed RTK Codex and Antigravity hook processors. Each client produced one paired whatdid call. Live client delivery, Windows and Linux remain unverified.

P2 development reports cover retained conversations or baseline groups. Local macOS checks passed 139 workspace tests and 51 CLI tests without default features. Release smoke checks used a temporary Git repository, simulated Codex hook input and two measured Git commands. JSON and Markdown exports were inspected. Actual client delivery and Linux and Windows validation remain pending.

P1 adds opt-in Codex and Antigravity hooks, conversation queries, and before/after runs. On macOS, the isolated default `make check` passed 137 tests, and the CLI without default features passed 51 plus strict Clippy. Release checks used a temporary repository. Tests exercised both clients' JSON payloads, migration from schema 1, Git changes between measurements and a read-only MCP query. Client delivery, Windows and Linux remain unverified.

AI integration P0 includes local stdio registration and bounded command and session summaries. On macOS, `make check` passed 132 tests and the CLI without default features passed 51. Release smoke checks covered temporary client configurations, a recorded command and compact MCP output. Actual client reload and cross-platform validation remain outstanding.

Local 40- and 80-column pseudo-terminal checks used two overlapping sleep processes and a mix of added, modified and deleted files. The reports retained both PIDs and the nested filename. These changes affect terminal presentation only.

The terminal resource summary now groups CPU times and I/O totals by available width. Local checks cover compact failure markers, sampled maxima, missing counters, ASCII output and colored pseudo-terminal output on macOS. JSON and sampling are unchanged.

Local macOS UX review covered an isolated Cargo build, offline npm install, ten Cargo test iterations, pipeline output, exit 7, HTML structure and an 80-column live terminal. Ctrl+C previously allowed later iterations to run and could produce a successful summary. Process-group interrupt checks now return 130 without a partial report in both warmup and measurement. The earlier CI results below predate this change.

Integrated opt-in filesystem impact observation into `--bench` (`--files`, `--root`, `--exclude`, `--no-gitignore`) with backward-compatible optional JSON fields (`files_delta_bytes`, `samples[].files`), terminal/Markdown rendering and draft release notes ([RELEASE_NOTES.md](RELEASE_NOTES.md)). Both default (125 tests) and lean `--no-default-features` (47 CLI tests) builds pass strict Clippy and test suites on Apple Silicon macOS.

Offline Linux ARM64 Docker validation (`rust:1.100-bookworm`, `rustc 1.100.0`, `--network none`) passed all **129 tests across 28 suites** (default, including Linux-only `/proc` and non-UTF-8 path tests and bundled SQLite 3) and all **47 tests across 10 suites** (`--no-default-features`).

GitHub Actions CI (`macos-latest`, `ubuntu-latest`, `windows-latest`) passed `cargo fmt --check`, strict `cargo clippy -- -D warnings` (Rust 1.101), `cargo test --locked --workspace` and the native Windows early pipe closure smoke test after fixing inherited duplicate handle leakage (`274bc0a`) and `bool::then_some` (`b6277cb`).

## 1.3.0 — implemented locally, unreleased

Added an interactive history browser (`whatdid --history --tui`) with `Runs`, `Detail`, `Compare` and `Trends` tabs, baseline pinning (`Space`/`p`), scrolling and clean non-TTY fallback. Default (124 tests) and lean `--no-default-features` (46 CLI tests) builds pass strict Clippy and test suites on Apple Silicon macOS.

## 1.2.0 — implemented locally, unreleased

SQLite history is now an optional Cargo feature (`default = ["history"]`) in `whatdid-cli`. The stripped lean release build (`--no-default-features`) dropped from `4,705,232` to `2,823,680` bytes (-40.0%) on Apple Silicon macOS. Both default (122 tests) and lean (46 CLI tests) builds pass strict Clippy and test suites.

## 1.1.0 — implemented locally, unreleased

Added read-only MCP `whatdid_regression_check` (7 tools total), reusable PR benchmark regression gate workflow ([`.github/workflows/benchmark-pr.yml`](../.github/workflows/benchmark-pr.yml)), tool comparison guide ([COMPARISON.md](COMPARISON.md)) and deep-path / write-heavy release observations ([BENCHMARKS.md](BENCHMARKS.md)).

## 1.0.0 — local release candidate, unreleased

All engineering milestones on the [roadmap](../ROADMAP.md) (v0.1.0 through v1.0.0) are implemented locally. The v1.0 SemVer stability contract ([STABILITY.md](STABILITY.md)), schema conformance tests, offline static website (`website/`), reproducible demo script (`docs/demos/run-demos.sh`) and fresh release measurements ([BENCHMARKS.md](BENCHMARKS.md)) are complete.

### Current validation

- Apple Silicon macOS passed `cargo fmt --all -- --check`, strict workspace Clippy (`-D warnings`), a locked stripped release build (`4,705,232 bytes` including bundled SQLite 3), all 122 workspace tests across 28 suites and all 7 end-to-end workflows in `docs/demos/run-demos.sh`.
- Remaining pre-public-release checks (honestly left open): native Windows console/pipe validation, Linux x86_64 hosted CI run, sustained load/long-path storage characterization, and pre-release naming review. No git tag, push or public release has been performed.

## 0.9.0 — implemented locally, unreleased

Repeated benchmarking (`--bench`, `--runs`, `--warmup`), descriptive statistics (mean, median, stddev, min, P95, P99, max), regression checks (`--baseline`, `--max-regression`), Markdown reports (`--markdown`), Draft 2020-12 JSON Schemas (`--schema`), shell completions (`--completions`) and distribution templates ([DISTRIBUTION.md](DISTRIBUTION.md)) are available.

### Current validation

- Apple Silicon macOS passed `cargo fmt --all -- --check`, strict workspace Clippy (`-D warnings`) and all 119 workspace tests across 27 suites (including `whatdid-core::bench`, `whatdid-report::bench`, `whatdid-report::markdown`, `whatdid-report::schema` and end-to-end CLI tests in `crates/whatdid-cli/tests/bench.rs`).
- Smoke-tested `./target/debug/whatdid --bench` and `--bench --markdown` and tightened the 80-column terminal table so all 7 columns (`METRIC`, `MEAN`, `MEDIAN`, `STDDEV`, `MIN`, `P95`, `P99`) display cleanly without truncation.
- Distribution workflows and manifests are local templates only; nothing was tagged, pushed or published. Linux x86_64 and native Windows runtime checks remain pending.

## 0.8.0 — implemented locally, unreleased

Read-only AI session summaries (`--session`), line changes, language breakdown, Git analysis (`whatdid-session`) and a stdio JSON-RPC 2.0 read-only MCP server (`--mcp`) with Codex CLI and Claude Code examples ([AI.md](AI.md)) are available.

### Current validation

- Apple Silicon macOS passed `cargo fmt --all -- --check`, strict workspace Clippy (`-D warnings`) and all 108 workspace tests across 26 suites (including `whatdid-session` unit tests, `whatdid-report::session` tests and end-to-end `--session` / `--mcp` integration tests in `crates/whatdid-cli/tests/session.rs`).
- Smoke-tested `./target/debug/whatdid --session` and `--session --ascii` against the live repository.
- Linux x86_64 and native Windows runtime checks remain pending. Hosted CI was not triggered.

## 0.7.0 — implemented locally, unreleased

Opt-in local SQLite history (`whatdid-history`), queries, performance comparisons, trend reports, retention pruning and privacy controls are available. Default invocations remain completely side-effect free and do not create or touch a history database unless `--record` (or a history query flag) is passed.

### Current validation

- Apple Silicon macOS passed `cargo fmt --all -- --check`, strict workspace Clippy (`-D warnings`) and all 98 workspace tests across 23 suites (including new unit tests in `whatdid-history` and `whatdid-report::history`, plus end-to-end CLI integration tests in `crates/whatdid-cli/tests/history.rs`).
- Verified raw SQLite database bytes contain neither secret command arguments nor secret environment variables, `--private` omits the executable basename, Unix database files are created with `0600` permissions, and `PRAGMA secure_delete = ON` is active.
- Smoke-tested `--record`, `--history`, `--history-show`, `--compare`, `--trends` and `--history-stats` visually at 80 columns and refined column widths and percentage-point (`pp`) delta formatting.
- Linux x86_64 and native Windows runtime checks remain pending. Hosted CI was not triggered.

## 0.6.1 — local quality review, unreleased

After the initial review, the command metadata path met the decimal 10 MB target on macOS arm64 for 100,000 short filenames. Maximum total RSS across ten measurements was 6,832,128 bytes unchanged and 9,125,888 bytes with 10,000 modifications. This result is specific to the [measured fixture](BENCHMARKS.md#metadata-scan-results).

The [audit](AUDIT.md) maps shipped claims to implementations and evidence. [Benchmarks](BENCHMARKS.md) compare the two local release builds. The review covers live input, PID identity, missing counters, file event loss, snapshot costs, privacy and shared exit accounting.

macOS arm64 and Linux arm64 have runtime coverage. Windows console input now has an implementation but still requires a native run. Hosted CI was not triggered. The earlier sections describe their respective versions.

## 0.6.0 — implemented locally, unreleased

Live TUI dashboards (`--live`) and independent read-only observer sessions (`--watch [--pid PID] [--files | --root DIR]`) are available. The zero-dependency alternate-screen renderer in `whatdid-report::live` displays live CPU, memory and I/O charts, a dynamic hierarchical process tree and bounded file events with `Overview`, `Processes` and `Files` tabs, pause, scrolling, ASCII fallback and `NO_COLOR` support.

### Current validation

- Apple Silicon macOS passed `cargo fmt --all -- --check`, strict workspace Clippy (`-D warnings`), a locked release build (~2.4 MB stripped) and all 73 workspace tests across 20 suites.
- Smoke-tested `whatdid --live --all` inside a pseudo-terminal, `whatdid --watch --pid PID --json`, `whatdid --watch --pid PID --root DIR --html` and non-TTY `--live` fallback. During smoke testing, attaching to an already-running PID revealed a spurious initial CPU spike from the `(0, 0)` baseline; fixed by adding `Monitor::seed` with a unit test.
- Cross-platform Windows raw terminal key input (`RawTerminal::enter`) currently returns `Ok(None)` as a safe non-interactive stub pending native Windows console input validation. Linux x86_64 and native Windows runs remain pending.

## 0.5.0 baseline

Standalone offline HTML reports are available with `--html PATH`. The report uses the same portable `Report` data as terminal and JSON output, writes through a temporary file with no-clobber persistence and leaves the child's exit code and JSON stdout isolation unchanged. It contains zero JavaScript, a restrictive Content Security Policy, time-spaced inline SVG resource charts, a hierarchical process timeline and CSS-only filterable filesystem changes with optional hashes and bounded unified diffs.

### Current validation

- Apple Silicon macOS passed formatting, strict Clippy, a locked release build (2,338,608 bytes stripped) and all 61 workspace tests in both debug and release.
- Smoke-tested `whatdid --all --diff --html` on a real parallel shell workload that added, modified and deleted files. The generated 16,629-byte HTML file included resource SVG plots, the process timeline and file diffs with no `<script>` tags or external URLs.
- Earlier Linux ARM64, cross-target Clippy and platform caveats from v0.4.0 continue to apply. Hosted CI, Linux x86_64 and native Windows runs have not been executed for v0.5.0.

## 0.4.0 baseline

Execution Timeline is available with --processes. Use --all to include filesystem snapshots. The new whatdid-process crate tracks observed identities, first and last sightings, disappearance bounds, overlap, aggregate counters and the three longest child spans. The existing resource summary remains separate.

### Current validation

- Apple Silicon macOS passed formatting, strict Clippy, a locked release build and 52 tests in both debug and release. The nested family fixture verified a grandchild, overlapping branches, exit 17, file observation and JSON stream isolation. A manual fan-out run found the root and 40 simultaneous children. Terminal Ctrl+C returned 130.
- Linux ARM64 passed all 54 workspace tests under Rust 1.100.0 in a network-disabled Docker container. Two discovery tests initially failed because task children files were absent. The /proc stat fallback fixed both failures. The thread children fast path still needs a runtime check on a kernel exposing it.
- Strict Clippy passed on all six targets. Intel macOS, Linux x86_64 and Windows x86_64 and ARM64 were cross-checked only. Hosted CI has not run.
- The timeline samples presence and cannot guarantee capture of short-lived processes. A missing process can have exited or left the tree. Retention is capped at 4,096 identities. See [timeline semantics](CLI.md#execution-timeline).

## 0.3.0 baseline

Filesystem Impact is opt-in. The new whatdid-fs crate compares scoped regular-file snapshots, honors nested ignore rules and explicit exclusions, streams optional BLAKE3 hashes and builds bounded text patches. Human reports fold large directories. JSON includes each observed change only when file observation is enabled.

### Filesystem validation

- Apple Silicon macOS passed make check, a locked release build and 41 tests in both debug and release. Coverage includes snapshot units, real CLI child commands, terminal snapshots, Unicode widths, filtering, same-size writes, symlinks, invalid roots and partial scans.
- A real temporary-directory run reported seven additions, one modification, one deletion and a net gain of one byte. It preserved stdout and exit 9. Ctrl+C with --files returned 130. An unchanged repository produced an empty change list.
- Strict Clippy passed on the host and five cross-target configurations. Native Linux and Windows runs and hosted CI are pending. The local filesystem rejects invalid UTF-8 names. Unix path encoding was tested in memory, with an additional on-disk test for Linux.
- Scans are non-atomic and cannot establish which process wrote a file. Metadata mode may miss same-size edits. Unreadable or changing paths can produce partial reports. See [scope and limits](CLI.md#filesystem-impact) and [local scan costs](BENCHMARKS.md).

## 0.2.0 baseline

The working name remains whatdid until a pre-release review. The product direction is “DevTools for your terminal. Understand what happens when you run a command.”

Resource Analysis now includes average CPU percentage, direct-process CPU and RSS samples, OS I/O counters, adaptive intervals and a 512-point history. Visual Reports include terminal trends and a JSON resources object. Use --low-overhead for final OS accounting without periodic probes.

### Resource validation

- Apple Silicon macOS passed rustfmt, strict workspace Clippy, a locked release build and all 27 tests in debug and release. These include 15 CLI tests, 7 report tests, 3 monitor tests and 2 Unix accounting tests.
- Verified real CPU, allocation and temporary-file workloads, a 12-second adaptive sampling run, ASCII and Unicode rendering, JSON isolation, low-overhead mode and terminal Ctrl+C (exit 130). See [measurements](BENCHMARKS.md).
- Strict cross-target Clippy passed on Intel macOS, x86_64 and ARM64 Linux and x86_64 GNU and ARM64 MSVC Windows. Native runs on those targets and hosted CI remain pending.

### 0.1.0 baseline

The single binary runs foreground commands, preserves OS arguments, streams and exit codes, handles interrupts and reports wall time, CPU times and peak resident memory. Human summaries adapt to terminal width and support ASCII and NO_COLOR. JSON reserves stdout.

### Earlier validation

- Apple Silicon macOS with Rust 1.100.1 passed formatting, strict workspace Clippy and a release build. Debug and release each passed 20 tests (5 report tests including 3 snapshots, 2 Unix accounting tests and 13 CLI tests).
- Reviewed every production crate. The CLI uses native OS accounting and contains no sample metrics, placeholder implementations or command logging. Test fixtures are confined to test code.
- One early-EOF test timed out before synchronization was added. Its cause was not isolated. After waiting for the child's close notification before the same three-second EOF assertion, the 13-test CLI suite passed 20 consecutive runs. A Windows pipe smoke test is configured in CI and awaits native execution.
- Manual checks covered literal shell characters, stdout pipelines, JSON with exit 7, SIGPIPE (141), terminal Ctrl+C (130) and NO_COLOR in pseudo-terminals at 16, 24, 40, 80 and 120 columns. Unit tests cover widths 1 through 120.
- Strict cross-target Clippy passed for Linux x86_64 and ARM64, Windows x86_64 GNU and ARM64 MSVC, and Intel macOS. These checks do not link or run target executables. Hosted CI has not run.
- See [local measurements](BENCHMARKS.md). Additional memory and sustained overhead remain unverified.

## Known limits and remaining work

Resource scope differs by OS. Observation ends with the root command and does not clean up descendants. JSON redirects child stdout to stderr, which may change buffering or terminal detection. Keep the streams separate when parsing. Unix queues the first directed signal during launch after handler installation. Multiple signals during launch can coalesce. Windows clears `HANDLE_FLAG_INHERIT` on original standard handles to prevent pipe leakage. Native interactive Windows console key input still requires runtime validation.

Samples cover the launched process. CPU accounting at exit may include waited descendants. Short commands may have no samples. I/O may be unavailable or partial. Windows reports process transfer counts including non-disk I/O. Long runs use thinning and can miss brief spikes. See [CLI semantics](CLI.md#resource-measurements).

## Next

Validate interactive Windows console input (`RawTerminal` keys in `--live` and `--history --tui`) on native hardware, characterize long-path trees and write-heavy tail latency across storage devices, and repeat sustained CPU/memory measurements under load.

Complete the pre-release naming review before any public tag or package publication.
