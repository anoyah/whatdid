# Changelog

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
