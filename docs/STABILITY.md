# v1.0 Stability Contract

Starting with **whatdid v1.0.0**, the CLI surface, exit codes and JSON output formats documented here follow Semantic Versioning (`MAJOR.MINOR.PATCH`).

## Versioning guarantees

- **Breaking changes** (removing/renaming documented flags, removing JSON fields, changing field types or exit code semantics) require a major version bump (`2.0.0`).
- **Additive changes** (new optional flags, new optional JSON fields, new MCP tools, new schema kinds) may be added in minor versions (`1.x.0`).
- **Fixes and performance improvements** ship in patch versions (`1.0.x`).

## Stable CLI surface

- Default command execution: `whatdid [OPTIONS] [--] PROGRAM [ARG...]`
  - Preserves argv as native OS strings without invoking an implicit shell.
  - Preserves child stdin, stdout pipe semantics and exit status.
  - Produces no persistent files when `--record` and `--html` are omitted.
- Reports & formats: `--json`, `--markdown`, `--html PATH`, `--ascii`, `--schema [report|benchmark|history|session]`, `--completions <shell>`.
- Observation modes: `--low-overhead`, `--files`, `--hash`, `--diff`, `--root DIR`, `--exclude GLOB`, `--no-gitignore`, `--processes`, `--all`, `--live`, `--watch [--pid PID]`.
- History & privacy: `--record`, `--tag NAME`, `--private`, `--history-db PATH`, `--history`, `--history-show ID`, `--compare SPEC`, `--trends`, `--history-stats`, `--prune`, `--keep-days DAYS`, `--keep-last N`, `--delete ID`, `--clear-history --yes`, `--program NAME`, `--status ok|fail`, `--since SPEC`, `--limit N`.
- AI & MCP: `--session`, `--mcp`.
- Benchmarking: `--bench`, `--runs N`, `--warmup N`, `--baseline PATH`, `--max-regression PCT`.

## Stable exit codes

| Code | Meaning |
| --- | --- |
| `0` | Success (or benchmark passed regression check) |
| `1` | Benchmark regression check failed (or child exited `1`) |
| `2` | Invalid CLI usage, invalid destination, missing history ID, or non-Git `--session` root |
| `125` | Internal error |
| `126` | Executable found but could not be started |
| `127` | Executable not found |
| `128 + N` | Child terminated by Unix signal `N` |

## Stable JSON schemas

All four JSON contracts are published inline via `whatdid --schema <kind>` using Draft 2020-12:

- `report` — single command `Report`
- `benchmark` — repeated-run `BenchmarkReport`
- `history` — SQLite `HistoryRecord`
- `session` — read-only `SessionSummary`

Missing measurements are always represented explicitly as `null`, never fabricated as `0`.

## Privacy guarantees

1. Command arguments (`argv[1..]`) and environment variables are **never** persisted in reports, HTML files, SQLite history or MCP responses.
2. SQLite history (`--record`) is strictly opt-in and stores only executable basename (omitted with `--private`), optional user tag, exit status, resource metrics and aggregate counts.
3. All MCP tools (`--mcp`) are strictly read-only (`readOnlyHint: true`, `destructiveHint: false`, `idempotentHint: true`, `openWorldHint: false`) with zero network access.
4. Standalone HTML reports contain zero JavaScript and zero external requests (`default-src 'none'`).
5. Opt-in tracking adds opaque project, session and tool-call identifiers, client names, hook timestamps, optional program basenames and exit codes, checkpoint relationships and Git counts. See [tracking privacy and retention](AI.md).

## Pre-release naming note

`whatdid` remains the working name; package/registry naming and any optional alias (`wd`) are reviewed before publishing to public registries.
