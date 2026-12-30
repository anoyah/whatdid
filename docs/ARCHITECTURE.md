# Architecture

The CLI owns optional RTK discovery and fixed-argument probes. Only the typed numeric project summary reaches the report layer. SQLite and MCP do not depend on RTK. The hook adapter normalizes a small set of known RTK tool names in memory and keeps the existing invocation key. It does not execute or parse shell commands. Compact development reports skip live Git analysis.

Development reports read project-scoped hook aggregates and stream retained checkpoint rows in one SQLite read transaction. The history layer keeps a bounded set of pair details while counting all eligible pairs. The CLI attaches a separate current Git count after the transaction. Terminal, Markdown, JSON and MCP share the resulting portable report. No new tables or background collectors are required.

The CLI handles explicit `init` requests separately from child execution. It merges the client configuration locally and persists a sibling temporary file. The stdio MCP server remains read-only. CLI and MCP compact sessions share the same report projection, and compact command output uses the existing runner measurements.

In 0.6.1 both command paths join workers before passing the owned child to `whatdid_runner::finish` for the last probe and reap. Watch mode uses the root reading from the same process scan as the tree and checks its birth token against the attachment scan. Windows reads key records from a separately owned console input handle. Unix reads noncanonical input without waiting for a line and sleeps on empty reads. Rendering releases the state lock before writing to stderr.

Snapshots compare native strings assembled from directory entry names. Only diff capture sorts each directory before reading, because traversal order determines which text fits the budget. Both event polling and command snapshots construct the same scope. Event retention bounds the final log, not the transient scan or detected batch.

For command metadata comparisons, the first traversal appends each relative path's exact OS encoding to one byte buffer. Rows grow in blocks of 4,096 to avoid moving a large allocation. Each row stores its end offset, logical size and modification time. The second traversal compares each name with the next row. The first mismatch builds a sorted list of row indices for exact lookup.

Each match replaces the original timestamp with an unchanged marker or the new file size. Only additions need new paths. Unmatched rows are deletions only outside skipped subtrees. Rows are released block by block while expanding changes into the portable report. No path hash, lossy conversion or temporary snapshot file is required.

Hash and text modes keep their content maps. Live polling retains successive maps to establish the next baseline. Memory use still depends on path lengths, skipped subtrees and the number of changes presented in full. A directory read error marks the subtree partial and suppresses inferred changes for unseen names.

At the CLI boundary a leading program or explicit separator followed by a command uses the default options and forwards the trailing OS strings directly. Clap handles all wrapper options and missing commands.

Resource Analysis, Filesystem Impact and Execution Timeline produce portable evidence. Visual Reports consume it. Keep observation independent of terminal, standalone HTML (v0.5) and live TUI (v0.6) rendering. History, comparisons and trends live in `whatdid-history` (v0.7).

## Benchmarking, Markdown, schemas and completions

`whatdid-core::bench` holds portable benchmark sample, statistics (mean, median, sample stddev, linearly interpolated P95/P99) and regression check types. `whatdid-report::{bench, markdown, schema}` own terminal tables/sparklines, GitHub-flavored Markdown and Draft 2020-12 JSON Schemas. `whatdid-cli::bench` executes warmup and measured runs through `whatdid-runner`. `whatdid-cli::completions` generates shell completions directly from `clap`'s live `Command` metadata with zero extra dependencies.

## AI session summaries and read-only MCP

`whatdid-core::session` defines portable session summary, line-change, language and Git analysis types. `whatdid-session` performs read-only Git inspection (`git -C root --no-optional-locks ...` with explicit argv, zero shell) and unified-diff line counting plus extension/filename language classification. `whatdid-report::session` owns terminal and JSON rendering. `whatdid-cli::mcp` implements a minimal, zero-network, strictly read-only stdio JSON-RPC 2.0 MCP server scoped to the configured `--root` and optional `--history-db`.

## Local SQLite history

`whatdid-core::history` defines portable records and metrics. `whatdid-history` owns bundled SQLite, WAL, secure deletion and schema 2. Large counters use exact decimal strings. Writable opens add tool events and checkpoints to version 1 databases. MCP opens history read-only and never migrates it. The CLI hashes project and client identifiers before storage. Paired callbacks update one row by project, conversation and invocation. Hook intervals stay separate from sampled process measurements. Checkpoints link normal run IDs to compact Git counts in one transaction. Deleting a run removes its checkpoint. Arguments, environment, raw paths, content hashes and diffs are excluded. `whatdid-report` renders the timeline and resource reports.

## Live TUI and observer sessions

`whatdid-report::live` renders full frames purely from portable `LiveSnapshot` and `LiveView` structs with zero direct I/O or OS dependencies. `whatdid-platform` provides external read-only PID probing (`sample_pid`, `process_alive`, `process_name`, `processes_by_pid`), `terminal_size` and Unix termios `RawTerminal` input via `/dev/tty` so child stdin pipes stay untouched. `whatdid-fs` adds bounded live metadata-diff polling (`EventStream`, `EventLog`, `EVENT_LIMIT = 512`) reusing existing ignore, exclusion and symlink-safety rules with no extra crate dependencies. `whatdid-cli::live` coordinates the alternate-screen session, worker threads and graceful fallback on non-TTY stderr. `Monitor::seed` establishes the baseline when attaching to an already-running process so the first delta does not spike.

## HTML presentation

`whatdid-report::html` streams a self-contained UTF-8 HTML document directly from a portable `Report`. It emits no JavaScript or external references and applies a restrictive Content Security Policy. All untrusted text (process names, relative paths, hashes, diff lines and omission reasons) escapes HTML syntax, control characters and Unicode bidi overrides. Only trusted markup and finite numeric SVG/CSS geometry enter attributes. The CLI validates the destination before launch and writes atomically with `persist_noclobber` inside the destination directory.

## Process discovery

The runner schedules optional process scans and direct resource samples on the same scoped worker with independent deadlines. The main thread retains the launched process until the worker stops. whatdid-platform traverses descendants breadth-first, deduplicates PIDs and rejects parent edges with inconsistent birth order. macOS uses libproc, Linux uses each thread's children list with a /proc stat parent index fallback, and Windows uses Tool Help snapshots and query handles. No command-line or environment collection is needed.

whatdid-process maps PID and native birth token pairs to local span IDs. Partial observations cannot prove disappearance. The tracker retains at most 4,096 identities, records overlapping spans and computes aggregate counters and a top-three ranking. OS snapshots are not atomic and birth tokens have platform-specific resolution. The report crate renders terminal-safe names with shared time coordinates.

## Filesystem observation

The CLI wraps the existing timed runner with optional whatdid-fs snapshots. Only portable FileImpact and FileChange values cross into presentation. The scanner walks iteratively with native path keys and per-directory ignore matchers. It tracks skipped ancestors to avoid reporting an unreadable subtree as deleted. Metadata is the default file mode. Content modes stream BLAKE3 in 32 KiB chunks and retain bounded UTF-8 text only for requested diffs. Snapshot maps scale with the number of paths. No snapshots are persisted.

The post-run signal handler can cancel scanning after the child exits. A partial comparison reports issues without replacing the child's status. The report crate escapes terminal control characters, handles display width and folds groups only in human output. JSON retains the sorted change list.

The CLI parses OS strings and selects output policy. The runner spawns one foreground command and times it with a monotonic clock. Platform code collects final OS accounting and handles interrupts. Core defines the portable report. The report crate renders it without executing commands.

Windows releases unused, non-aliased standard pipe handles after the child inherits its copies. Shared handles remain open so diagnostics and JSON output can still be written.

Unix uses nix to call posix_spawn with explicit PATH search and native argument bytes. The single-use wrapper redirects its unused standard input and output to /dev/null after launch to release pipe endpoints. JSON mode keeps the wrapper's stdout. The runner must therefore run in a dedicated CLI process.

Unix waitid with WNOWAIT lets the wrapper stop signal forwarding while the PID is still reserved. wait4 reaps the child and collects exit status and usage. Darwin reports bytes and Linux reports KiB. Windows uses Command and reads process times and peak working set through the child handle.

## Resource sampling

The runner owns a scoped worker borrowing the child. The main thread blocks on exit, records wall time, disconnects the worker's channel to wake it immediately, then joins before final I/O collection and reaping. This keeps PID or handle ownership valid. If worker creation fails, final accounting can still succeed. Low-overhead mode skips the worker and I/O probes.

whatdid-platform returns optional cumulative counters. macOS converts Mach ticks with the host timebase. Linux uses /proc stat fields with the kernel tick frequency and page size. Windows uses process times, working set and I/O counters. whatdid-monitor computes deltas and adaptive intervals, thinning retained points by a factor of two at capacity. whatdid-report converts cumulative transfers to rates for display. No background service or persistent history is involved.
