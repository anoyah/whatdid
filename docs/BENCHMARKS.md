# Performance goals

## Compact development report

One macOS 1.4.0 release check compared two explicit `rtk git status --short` measurements with RTK 1.4.0. For that baseline, `track report --baseline 1 --json` wrote 1,530 bytes and `--ai` wrote 221 bytes including newlines. Neither included the optional project-wide gain field. These are stdout sizes, independent of RTK's token estimates.

## Development report coverage

An in-memory regression test aggregates 101 tool calls and 102 checkpoint runs in one project. It checks that all 101 comparisons contribute to the counts while only 20 pairs are returned in detail. This is a coverage test, not a throughput measurement. Report generation and the current Git scan occur outside the recorded command timers.

## Paired measurement scope

`track before` and `track after` each measure one invocation. Git snapshots and checkpoint writes are outside the runner timer. A local macOS release smoke test of two consecutive `git status --short` runs on the same unchanged temporary tree measured 67.38 ms and 39.84 ms. This illustrates run-to-run variation without an edit. Control warmup and cache state and use repeated benchmarks for performance claims. Hook intervals include client behavior and should not be compared with runner timings.

## Compact session output (local 1.4.0 release build)

On macOS with 32 changed files, `whatdid --session --json | wc -c` measured 9,599 bytes and `whatdid --session --ai | wc -c` measured 161 bytes including the newline. This measures stdout size for one working tree. Token counts depend on the model.

## 1.0.0 release measurements

Apple Silicon macOS (arm64), Rust 1.100.1, stripped release profile (`lto = "thin"`, `strip = true`, bundled SQLite 3). Binary size: **4,705,232 bytes** (~4.49 MiB, zero runtime network or external SQLite library dependencies).

Measured with `target/release/whatdid --bench --runs 10 --warmup 2`:

| Workload | Median wall | Mean wall | StdDev | P95 wall | P99 wall | Median CPU | Peak RSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `/usr/bin/true` (default) | 1.17 ms | 1.30 ms | 434.6 us | 1.99 ms | 2.32 ms | 848.0 us | 1.03 MiB |
| `/usr/bin/true` (`--low-overhead`) | 1.42 ms | 1.39 ms | 340.0 us | 1.82 ms | 1.93 ms | 1.05 ms | 1.03 MiB |

These values are local warm-cache observations on Apple Silicon and are reported separately from cross-platform performance goals.

### 1.1.0 deep-path and write-heavy observations

Apple Silicon macOS (arm64), `target/release/whatdid` (warm cache):

| Workload | Runs | Min | Median | Mean | P95 / Max | Peak RSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 20-level deep tree (200 files, `--files --root`, end-to-end) | 5 | 10.414 ms | 11.295 ms | 11.317 ms | 11.823 ms max | N/A (external timer) |
| Write-heavy `dd` (16 MiB sequential write, `--bench`) | 3 | 23.44 ms | 36.85 ms | 53.77 ms | 94.61 ms P95 / 101.03 ms max | 2.17 MiB |

Note: As of 1.1.0, `--bench` did not run `--files` snapshots inside each iteration, so the deep-tree row above was timed externally around `whatdid --files --root`. Starting in 1.4.0, `--bench --files` snapshots each measured iteration directly.

### 1.2.0 optional `history` feature size comparison

| Build (`cargo build --release -p whatdid-cli`) | Stripped binary size | Delta |
| --- | ---: | ---: |
| Default (`history` enabled, bundled SQLite 3) | 4,705,232 bytes (~4.49 MiB) | baseline |
| Lean (`--no-default-features`, no SQLite) | 2,823,680 bytes (~2.69 MiB) | -1,881,552 bytes (-40.0%) |

## 0.6.1 metadata follow-up

The baseline for this section is the initial 0.6.1 commit dea3cc1. Both builds used the same stripped release profile, macOS 27.3.1 arm64, Apple M3 Pro, Rust 1.100.1 and Python 3.14.3. The release binary grew from 2,472,256 to 2,505,920 bytes. Reproduce with the original executable saved separately before rebuilding.

```sh
python3 scripts/bench_metadata.py --startup 300 --scans 10 --max-peak-bytes 10000000 target/pre-memory061 target/release/whatdid
python3 scripts/bench_metadata.py --startup 300 --scans 0 target/release/whatdid target/pre-memory061
```

Each workload discards two warmups, then rotates direct, original and revised execution order. Times are wall-clock milliseconds. Paired overhead subtracts direct time within each triplet. Peak memory is the **maximum** Darwin wait4 ru_maxrss in bytes across measured runs. This conservative check includes the wrapper and may reflect waited children. No peak subtraction is used. The budget is decimal 10 MB. P95 uses nearest rank, so for ten trials it is the slowest observation.

The fixture holds 100,000 flat files named 0 through 99999. The unchanged case runs /usr/bin/true. For changes, a shell loop appends two bytes to each of 10,000 existing files per invocation. A shell builtin keeps the child's own peak small enough to check the memory budget. The harness validates change counts and rejects partial reports. The previous Python writer itself exceeded 10 MB, so its timings and peaks are kept separate below. Filesystem caches, delayed writes and competing work are uncontrolled.

### Metadata scan results

| 100k files | Median wall ms | P95 wall ms | Median user ms | Median system ms | Max RSS bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Direct true | 3.093 | 3.561 | 0.732 | 1.140 | 983,040 |
| Unchanged, original | 1,003.762 | 1,236.034 | 188.964 | 797.845 | 48,758,784 |
| Unchanged, revised | 829.002 | 1,146.546 | 52.208 | 749.998 | 6,832,128 |
| Direct writer | 461.384 | 586.719 | 93.649 | 357.511 | 2,326,528 |
| 10k modifications, original | 1,426.643 | 1,611.600 | 274.495 | 1,136.745 | 50,790,400 |
| 10k modifications, revised | 1,333.824 | 1,476.525 | 147.817 | 1,149.125 | 9,125,888 |

Both cases passed the 10,000,000-byte limit without subtracting child usage. Peak RSS fell 86.0% and 82.0% respectively. Median elapsed time fell 17.4% and 6.5%. An intermediate build with a growing row vector reached 9,191,424 and 10,289,152 bytes. Fixed blocks and reusing matched rows for new sizes removed that transient peak. These measurements cover short numeric paths, ordinary metadata mode and terminal summaries. They do not bound arbitrary paths, content capture, live polling, redirected JSON or a report containing 100,000 changes.

To separate the writer from the wrapper, each trial also subtracts the rounded Wall field for that same invocation from its externally measured time. This estimates setup, both scans, comparison, report and teardown. In the modification runs its median fell from 959.322 to 864.986 ms and P95 from 1,011.379 to 899.765 ms. Meanwhile the wrapped writer median rose from 457.675 to 471.250 ms. Even without observation the writer ranged up to 586.719 ms. The smaller user CPU cost is consistent with less indexing and allocation. System time and storage activity remain variable. Ten samples cannot establish a stable tail bound.

For continuity, `python3 scripts/bench.py target/pre-memory061 target/release/whatdid` repeated the original Python append workload. Across three trials, median wall time fell from 1,360.970 to 1,316.959 ms and median paired extra time fell from 950.177 to 898.664 ms. The slowest paired delta increased from 1,017.006 to 1,079.736 ms. This does not demonstrate elimination of stalls. Median peak RSS was 13.156 MiB direct, 46.906 MiB before and 13.281 MiB after. These values include the Python workload. The unchanged comparison in the same run measured 46.500 and 6.484 MiB respectively.

### Startup investigation

Each cell shows the paired median and P95 overhead in ms for 300 warm launches of /usr/bin/true. The second pass reverses the binary arguments. All four cells in each row use the same invocation syntax.

| Syntax | Original pass 1 | Revised pass 1 | Original pass 2 | Revised pass 2 |
| --- | ---: | ---: | ---: | ---: |
| Direct program argument | 2.736 / 3.764 | 2.639 / 3.790 | 2.768 / 4.151 | 2.663 / 3.806 |
| Explicit -- separator | 2.484 / 3.850 | 2.475 / 3.541 | 2.872 / 4.029 | 2.857 / 3.769 |
| --low-overhead -- | 2.562 / 3.667 | 2.670 / 3.669 | 2.878 / 3.977 | 2.848 / 3.890 |

The earlier 0.031 ms increase against 0.6.0 was smaller than the variation between passes. No file index exists on this path. Bypassing clap for a leading command reduced median overhead by approximately 0.1 ms in both passes. With an explicit separator the difference was at most 0.015 ms. The low-overhead control still uses clap and skips the sampler. Its difference changed sign, so these data do not isolate a persistent regression in sampling or justify changing accounting.

## Initial 0.6.1 comparison against 0.6.0

Apple M3 Pro, macOS 27.3.1 arm64, Rust 1.100.1, Python 3.14.3. Both binaries were built locally with the workspace release profile (thin LTO, stripped, compiler cache disabled). The original 45d32a1 executable was saved before edits. Size changed from **2,472,272 to 2,472,256 bytes**. The pre-existing Windows-only local edit does not enter these macOS builds.

From the repository root, supply two distinct release builds. The second command needs access to ps. The last command requires a controlling terminal.

```sh
TERM=xterm python3 scripts/bench.py target/base060 target/release/whatdid
TERM=xterm LONG_ONLY=1 python3 scripts/bench.py target/base060 target/release/whatdid
python3 scripts/check_tty.py target/release/whatdid
```

### Elapsed time in milliseconds

Each repeated workload has one discarded warmup triplet. The harness alternates direct/old/new and reverse order. Values are medians. Extra time is the median of within-triplet differences from direct execution. Negative values reflect run variation. No-op paired P95 was 3.240 ms before and 3.411 ms after (nearest rank). This is warm end-to-end startup with reporting, not cold loader time.

| Workload | Runs each | Direct | 0.6.0 | 0.6.1 | Extra old | Extra new |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| /usr/bin/true | 100 | 2.602 | 5.200 | 5.121 | 2.550 | 2.581 |
| Sleep 50 ms | 10 | 60.151 | 64.781 | 61.870 | 4.293 | 3.255 |
| Sum 8 million squares | 3 | 389.715 | 401.512 | 400.609 | 9.393 | 2.709 |
| 128 MiB bytearray and 300 ms sleep | 3 | 351.845 | 352.054 | 350.022 | 0.210 | -0.440 |
| Shell with 40 parallel sleeps, --processes | 3 | 340.244 | 344.191 | 335.932 | 7.101 | -7.273 |
| 10,000 empty files | 3 | 2.937 | 97.619 | 78.511 | 94.681 | 76.007 |
| 100,000 empty files | 3 | 2.885 | 950.997 | 852.266 | 948.111 | 849.503 |
| Append one byte to 10,000 of 100,000 files | 3 | 433.182 | 1445.999 | 1419.037 | 976.840 | 985.855 |
| Sleep 60 s | 1 | 60015.857 | 60016.846 | 60015.958 | 0.989 | 0.102 |
| Sleep 60 s, --live | 1 | 60011.402 | 60057.646 | 60088.522 | 46.244 | 77.120 |

### CPU and memory

Each cell gives median user plus system CPU in ms and peak RSS in MiB from wait4. These are OS accounting values for the launched workload, potentially including waited children. Do not subtract peak RSS values to estimate wrapper memory. Default streams go to /dev/null. Live stderr goes to a drained PTY. The harness and drain thread are outside child accounting.

| Workload | Direct CPU / RSS | 0.6.0 CPU / RSS | 0.6.1 CPU / RSS |
| --- | ---: | ---: | ---: |
| No-op | 1.479 / 0.938 | 3.757 / 2.422 | 3.701 / 2.484 |
| Short | 3.492 / 1.000 | 7.018 / 2.422 | 4.942 / 2.484 |
| CPU | 387.257 / 12.891 | 398.435 / 12.828 | 397.222 / 12.969 |
| Memory | 41.182 / 141.047 | 43.256 / 140.844 | 43.714 / 140.906 |
| Fan-out | 96.145 / 2.031 | 108.586 / 2.766 | 102.378 / 2.750 |
| 10k | 1.574 / 0.938 | 95.958 / 8.047 | 76.719 / 7.141 |
| 100k | 1.763 / 0.938 | 947.184 / 56.000 | 848.443 / 46.453 |
| 10k changes | 412.697 / 13.266 | 1400.229 / 56.078 | 1343.382 / 46.875 |
| Long | 2.627 / 0.969 | 13.303 / 2.375 | 12.970 / 2.391 |
| Live | 3.838 / 0.969 | 138.231 / 3.531 | 136.917 / 3.250 |

The two 60-second scenarios ran separately with each triplet sleeping concurrently. At 30 seconds ps measured wrapper-only RSS of 1,792 → 1,728 KiB for default and 3,056 → 2,624 KiB for live. CPU above direct was 10.676 → 10.343 ms and 134.393 → 133.079 ms respectively. The live sessions each emitted 719 cursor-home markers including setup. An earlier final-build trial recorded extra wall times of 1.998 → 1.012 ms and 66.078 → 65.213 ms. Two trials cannot establish sustained latency or exclude leaks.

### Interpretation

Metadata scans use a single temporary directory and --root. Estimated effective throughput (twice the file count divided by wrapped wall time) rose from 205k to 255k entries/s at 10k and from 210k to 235k at 100k. This includes process startup, comparison and rendering. The 100k median fell 10.4% and peak RSS fell 17.0%. These earlier snapshots exceeded the 10 MB goal on large directories.

The change-heavy case showed no reliable wall-time gain. An earlier trial overlapping compilation measured 2,325.345 → 3,036.561 ms. A repeat after compilation measured 1,405.312 → 1,685.068 ms before the last Unix TTY fix. The table uses the final binary and shows a small increase in paired overhead. These warm-cache runs share a machine with other activity. There is no guarantee of improvement for cold disks, nested projects, hash/diff workloads or other operating systems.

## Local 0.4.0 observation

The stripped Apple Silicon macOS release binary measured 2,271,312 bytes. Python timed the default wrapper and --processes with both output streams sent to /dev/null. Two warmup pairs preceded each set of alternating measured pairs.

| Workload | Pairs | Default median | Process mode median | Paired median difference |
| --- | ---: | ---: | ---: | ---: |
| /usr/bin/true | 100 | 4.312 ms | 4.305 ms | +0.019 ms |
| Shell waiting for parallel 250 ms and 300 ms sleeps | 10 | 324.129 ms | 323.260 ms | -1.733 ms |

These small differences include scheduling noise. They do not establish a speedup or bound sustained overhead. Process discovery cost varies with thread count, process count and OS support. A separate fan-out smoke test observed 41 concurrent processes including the root.

## Local 0.3.0 observation

The stripped macOS arm64 executable measured 2,203,568 bytes. In a temporary directory containing 1,000 unchanged 4 KiB files, Python timed the release binary running /usr/bin/true with --json and captured streams. Each mode used one warmup and ten measured runs in sequence. Medians include both scans and report generation.

| Mode | End-to-end median |
| --- | ---: |
| No file options | 6.30 ms |
| --files | 14.22 ms |
| --hash | 47.27 ms |
| --diff | 49.98 ms |

The command's own elapsed_ns excludes the scans. These warm-cache observations do not predict cold storage or large trees. The file modes intentionally trade time and memory for optional evidence.

## Local 0.2.0 observation

On the same Apple Silicon host and Rust toolchain as the baseline below, the stripped release binary measured 900,240 bytes. Using /usr/bin/true, ten warmup pairs and 200 alternating pairs per mode produced these measurements.

| Mode | Direct median | Wrapped median | Median paired delta | P95 delta |
| --- | ---: | ---: | ---: | ---: |
| Default | 2.901 ms | 5.629 ms | 2.701 ms | 3.767 ms |
| --low-overhead | 2.676 ms | 5.229 ms | 2.548 ms | 3.642 ms |

The default sampler collected 104 points during a 12-second sleep. Median spacing increased from 104.2 ms to 252.9 ms across the 10-second threshold. A Python workload retained five 8 MiB allocations, wrote each to a temporary file, flushed and synced each write, computed a sum of squares and slept between iterations. The observed macOS write counter reached 40.00 MiB. These are single-host observations. Sustained overhead and wrapper-only memory have not been established.

## Local 0.1.0 observation

On macOS 27.3.1 arm64, Apple M3 Pro, Rust 1.100.1, default workspace release profile, the stripped Mach-O binary measured 814,448 bytes. Python subprocess.run timed each command directly and through whatdid with stdout and stderr sent to /dev/null. Each case used ten warmup pairs and 200 measured pairs with alternating order. Deltas use paired wall times from perf_counter_ns. P95 uses nearest rank.

| Executable | Direct median | Wrapped median | Median delta | P95 delta |
| --- | ---: | ---: | ---: | ---: |
| /usr/bin/true | 2.612 ms | 4.995 ms | 2.303 ms | 3.225 ms |
| true via PATH | 3.475 ms | 5.899 ms | 2.421 ms | 3.171 ms |

These deltas include launch, accounting and rendering. They do not isolate cold startup or predict other hosts.

## Accounting check

The child used Python to touch a byte every 4096 bytes in a bytearray, sum three million squares and call os.stat 100,000 times. It sampled resource.getrusage(RUSAGE_SELF) before printing and exiting. Each cell lists the child sample followed by the final wait4 measurement.

| Allocation | User ms | System ms | Peak RSS bytes |
| --- | ---: | ---: | ---: |
| 0 MiB | 175.986 / 178.460 | 113.140 / 113.320 | 13,926,400 / 13,942,784 |
| 64 MiB | 182.128 / 184.764 | 121.168 / 121.280 | 81,100,800 / 81,117,184 |
| 128 MiB | 179.593 / 181.960 | 119.803 / 119.898 | 148,062,208 / 148,078,592 |

Both readers rely on the same OS accounting. The final measurement includes output and interpreter teardown. This checks units and scope for a single process. It does not establish accuracy for process trees.

## Validation protocol

Unverified release targets are under 10 ms startup overhead, under 10 MB additional memory, under 2% long-task overhead and under 10 MB binary size.

Record OS, CPU, toolchain and build flags. Compare alternating direct and wrapped native no-op runs after warmup, reporting median and P95 deltas over at least 100 trials. Measure wrapper RSS separately from the child. Repeat with a fixed minute-long workload and compare elapsed time ratios. Measure the executable in bytes. Keep stream destinations identical.
