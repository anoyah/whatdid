# whatdid

**DevTools for your terminal.**

Understand what happens when you run a command.

[简体中文](README.zh-CN.md) · [CLI](docs/CLI.md) · [Roadmap](ROADMAP.md)

Run a command and inspect its resource costs when it finishes. One binary, no configuration, daemon, telemetry or project-local logs.

## Product direction

- **Resource Analysis** tracks CPU, memory and I/O over time.
- **Filesystem Impact** compares scoped snapshots and shows changed files, logical byte deltas and optional text diffs.
- **Execution Timeline** will map subprocess lifetimes in v0.4.
- **Visual Reports** start in the terminal, with standalone HTML planned for v0.5 and a live TUI for v0.6.

The working name is whatdid. Naming will be reviewed before public release.

## Build from source

Install stable Rust, then run these commands at the repository root.

```sh
cargo install --path crates/whatdid-cli --locked
whatdid cargo build
whatdid --files --exclude 'vendor/' -- npm install
whatdid --low-overhead -- git status
whatdid --ascii -- git status
whatdid --json -- cargo test > report.json
```

By default the summary goes to stderr so stdout remains pipeable. JSON reserves stdout and directs both child streams to stderr. The child keeps its exit code. Arguments and environment are omitted from reports. Child output may still contain secrets.

## What changed on disk?

```sh
whatdid --files -- cargo build
whatdid --hash --root src -- cargo fmt
whatdid --diff --root src --exclude '*.generated.rs' -- cargo fmt
whatdid --json --files -- npm install
```

File observation is opt-in. The default root is the current directory. The three modes compare metadata, BLAKE3 hashes or hashes with bounded text patches. Nested .gitignore rules apply by default. The terminal folds large groups and JSON lists every observed change.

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

One busy CPU core is 100%. Charts sample the directly launched process. Very short commands may finish before a chart is available. I/O counters depend on OS accounting and caching. Windows includes non-disk transfers. See [measurement scope](docs/CLI.md#resource-measurements). Use `--low-overhead` to skip periodic sampling and I/O probes.

See [platform limits](docs/STATUS.md), [development](CONTRIBUTING.md) and [security](SECURITY.md).

Licensed under [MIT](LICENSE-MIT) OR [Apache-2.0](LICENSE-APACHE).
