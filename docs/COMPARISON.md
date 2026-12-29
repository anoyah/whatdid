# How `whatdid` compares

`whatdid` is designed as **DevTools for your terminal**: one local binary combining resource analysis, filesystem impact, sampled process timelines, visual reports, opt-in SQLite history and AI/MCP summaries.

| Capability | `time` | `hyperfine` | `strace` / `dtruss` | `whatdid` |
| --- | :---: | :---: | :---: | :---: |
| Wall, CPU & peak RSS | Yes | Wall only | No | Yes |
| CPU / RSS / I/O sparklines | No | No | No | Yes |
| Sampled process tree & overlap | No | No | Syscall-level | Yes |
| Scoped filesystem diff & hashes | No | No | Syscall-level | Yes |
| Offline HTML / Markdown / TUI | No | Markdown/JSON | No | HTML, MD, JSON, TUI |
| Repeated benchmarks & P95/P99 | No | Yes | No | Yes (`--bench`) |
| CI regression gate | No | External script | No | Built-in (`--baseline`) |
| Opt-in SQLite history & trends | No | No | No | Yes (`--record`) |
| Read-only Git / AI / MCP | No | No | No | Yes (`--session`, `--mcp`) |
| Requires elevated privileges | No | No | Often | No |
| Stores args/env by default | No | Exports command | Logs args | Never |

## When to use something else

- Use **`hyperfine`** when you need multi-command side-by-side shell benchmarking with shell-level parameter sweeps.
- Use **`strace` / `dtruss` / `perf` / `Instruments`** when you need exact kernel syscall traces, flamegraphs or hardware performance counters.
- Use **`whatdid`** when you want fast, privacy-preserving, cross-platform answers to *"what happened when I ran that command?"* with zero setup or elevated permissions.
