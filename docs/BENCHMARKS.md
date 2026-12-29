# Performance goals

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
