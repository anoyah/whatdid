# whatdid 0.6.1 engineering audit

Scope covers the v0.1–0.6 roadmap and changelog against the local v0.6.0 tree at 45d32a1 and the corrections in this cycle. The review follows the launch, observation, aggregation and output paths. It does not certify every historical binary or kernel. The pre-existing local empty Windows Drop implementation was excluded from the commit.

## Feature inventory

| Claim | Implementation and checks | Result and boundary |
| --- | --- | --- |
| 0.1 foreground execution, argv, stdin, streams | CLI, runner, Unix posix_spawn, Windows Command. CLI tests exercise raw arguments, no shell fallback, binary input, pipes, early closure, redirects and JSON isolation. | Implemented. In JSON mode both child streams go to stderr. The child still controls its own output. |
| 0.1 status, interrupts, timing and final usage | Unix waitid with WNOWAIT followed by wait4, Windows process handle and accounting APIs. Tests distinguish ordinary exit, signal, launch error and early EOF. | Implemented. Unix group Ctrl+C and directed SIGINT checked. Windows console delivery awaits runtime validation. |
| 0.1 terminal, JSON and CI | report summaries, Unicode width and ASCII rendering, serde and GitHub Actions matrix. Tiny, narrow and wide snapshots, JSON parsing and NO_COLOR checks. | Implemented. CI configuration exists. No hosted run in this cycle. |
| 0.2 CPU, RSS, I/O, trends and low overhead | platform probes, monitor intervals and retention, report rates and sparklines. Missing counters, resets, long histories, measured workload and short commands covered. | Implemented. Default history thins at 512 points. Low overhead skips the sampler and I/O. Very short runs can have no periodic samples. |
| 0.3 roots, ignores, exclusion, links, metadata and bytes | fs Scope and Snapshot. Nested rules, unchanged paths, logical sizes, symlinks, cancellation, deletion, modification, creation and rename tests. | Implemented. Rename is an addition plus deletion. Two snapshots cannot prove who changed a file. |
| 0.3 hashes, diffs, folding and detailed JSON | BLAKE3 streaming, similar text patches, report files and CLI tests for equal timestamps, binary input, clipping and folding. | Implemented. Text retention is 64 KiB per file and 8 MiB per snapshot with a 1 MiB patch budget. No content capture by default. |
| 0.4 tree, overlap, longest spans, totals, --all | libproc, procfs with parent fallback, Tool Help, tracker, timeline and process family tests. | Implemented. Descendant identity uses PID plus birth token. Up to 4,096 identities. Short tasks can escape detection. Incomplete scans cannot prove disappearance. |
| 0.5 HTML summary, time-spaced charts, tree, file filters and patches | report/html, inline SVG and CSS, CLI validation and temporary-file persistence. Tests examine gaps, hostile strings, output conflicts and stream isolation. | Implemented. No script or external fetch required. Print and dark themes inspected in source only. No-clobber creation is tested, crash durability is unverified. |
| 0.6 live charts, tree, events, tabs and controls | LiveSnapshot renderer and CLI workers. Tree and files require their observation flags. Frame tests cover views, clipping and scrolling. Real PTY checks exercise pause and detach. | Fixed command pause, Darwin idle spin and late terminal restoration. Replaced Windows key stub with console record input. Native Windows behavior remains unverified. Non-TTY command mode falls back to a summary. |
| 0.6 independent PID and directory watch | CLI observer, platform process scans, Monitor and EventStream. CLI tests check PID termination, JSON, HTML, unavailable targets and invalid combinations. | Fixed attachment baseline, zombie handling, replacement PID checks and unreported event loss. Metadata polling can skip changes. Earlier events beyond 512 are counted and omitted. |

No production mock measurements, canned benchmark results or display-only resource counters were found. Test fixtures construct artificial samples for deterministic rendering and arithmetic checks. Intervals, limits, thresholds and unit conversions are constants. Observer exit 0 describes completion of observation, not the watched program's status. Persistent history is scheduled for 0.7 and has no database or token retention path here.

## Accounting and cross-checks

| Evidence | Interpretation |
| --- | --- |
| Direct OS accounting | Owned child status, signal and available final CPU and peak RSS use native units converted to ns and bytes. Elapsed time is a monotonic wrapper interval including launch and scheduling. Unix wait accounting may include waited descendants. |
| Samples | Direct RSS, per-process counters, tree membership, observer peak and file states are observations at discrete times. macOS disk bytes, Linux storage bytes and Windows transfer counts have different scope. |
| Derived estimates | CPU percentage is CPU delta divided by wall delta times 100. One busy core is 100%. Rates use retained samples. Spans end at the first reliable missing observation or session end. RSS sums can double-count shared pages. Tree counters can predate attachment. |
| Unavailable | Null fields and gaps represent absent counters. Missing initial watch I/O stays unavailable. No final CPU accounting is claimed for an external PID. Linux tree I/O totals are suppressed because parent counters may already include children. |

On macOS arm64 a Python child allocated 64 MiB, wrote and synced 16 MiB to a temporary file, summed 12 million squares and slept 250 ms. The following readings were taken during this cycle before the final runner extraction. Child getrusage and Darwin proc_pid_rusage V2 were read immediately before output. Final values include teardown. Both instruments share OS data sources.

| Metric | Child native read | whatdid |
| --- | ---: | ---: |
| User CPU ms | 601.146 | 604.400 |
| System CPU ms | 31.334 | 31.820 |
| Peak RSS bytes | 83,804,160 | 83,820,544 |
| Disk read bytes | 1,167,360 | 1,167,360 |
| Disk write bytes | 16,781,312 | 16,781,312 |

Final CPU 636.220 ms over 951.220583 ms gives 66.885%. Nine periodic observations ranged from idle to 102.1%. The final sampled RSS was 83,787,776 bytes. The reported disk write count includes 4,096 bytes beyond the payload. File sizes alone cannot predict kernel counters.

For a shell waiting on two concurrent one-second sleeps, ps at 300 ms and the timeline agreed on all three PIDs and 4,032 KiB combined RSS (4,128,768 bytes). The three observed CPU counters summed to the reported 9,586,749 ns. A second ps lookup after completion found none of those PIDs. This checks one family, not arbitrary detached descendants.

## Engineering and privacy review

### Metadata follow-up

The initial 0.6.1 implementation buffered directory names and held two ordered maps. Each value reserved fields for hashes and patches even in metadata mode. The revised command path streams directory entries, packs complete native path bytes and keeps the baseline in 4,096-row blocks. Comparison checks actual names, sizes and full native modification times. An order change activates an exact sorted index, with no reliance on stable enumeration. Changed sizes reuse row storage. A separate list holds additions. The detailed report is still sorted and complete.

The path reconstruction in `metadata.rs` uses whole encodings captured in the same process. The path bytes and adjacent end offsets never move relative to each other. Sorting permutes only lookup indices. Regression coverage includes reordered names with common prefixes, block boundaries, Unicode, non-UTF-8 Linux deletions, timestamp-only changes, ignore-rule changes on either side, cancellation and JSON size accounting.

Command-only invocations forward the OS argument vector directly. Wrapper flags, invalid options, help and missing commands still use clap. Two 300-trial passes showed a roughly 0.1 ms improvement for a bare command. The low-overhead control changed direction between passes. In the 10,000-modification shell workload the median outside the timed child interval fell from 959.322 to 864.986 ms. A separate three-run Python writer check still showed a higher worst paired delay. Tail variability remains open. See the [measurements](BENCHMARKS.md).

The 100,000-file metadata fixture passed a 10,000,000-byte maximum total RSS check over ten measured runs per case. Unchanged directories peaked at 6,832,128 bytes and 10,000 modifications at 9,125,888 bytes. Hash, patch and live event modes use different storage. Very long paths, many ignored directories, additions and full change lists can exceed that budget. The implementation does not silently discard records to stay under a cap.

### Workspace review

- Eight crates keep platform calls, portable evidence, measurement, execution, file scanning, process tracking, rendering and CLI policy separate. Shared finalization now owns the final probe and reap. Shared scope construction, Linux traversal and key decoding remove duplicate paths. Direct dependency references and target gates were inspected. No unused direct dependency was identified. No dependency was added.
- The live sampler reuses sample vector capacity. The UI releases its mutex before terminal writes. The waiter falls back to synchronous waiting if thread creation fails. Workers stop and join before reap. Large input batches discard their obsolete prefix once. Native directory entry keys avoid repeated component normalization. See [benchmarks](BENCHMARKS.md).
- Reviewed FFI buffers, handle ownership, signal callbacks, terminal restoration and wait ordering. Unix closes owned tty descriptors on failure and drop. Windows owns process and snapshot handles. The remaining String formatting expectation is infallible for the standard String writer. Fixture unwraps are test-only. No exhaustive fault injection or leak detector run was performed.
- Arguments and environment are inherited for execution and excluded from report fields. Executable names, PID, root and relative paths can still identify sensitive work. Hashes can identify known contents. Opt-in diffs can expose old or deleted secrets. Child output and OS process listings remain outside report redaction.
- Terminal renderers escape control characters and directional overrides in labels. HTML escapes paths, names and patches, restricts content with CSP and uses a sibling temporary file with no-clobber persistence. JSON strings require contextual escaping when reused. Temporary files normally clean up on error. Abrupt termination can leave artifacts.

## Verification and residual risks

After the metadata follow-up, macOS arm64 passed formatting, strict workspace Clippy, 84 debug and 84 release tests, and the release build. The offline Rust 1.100 Linux arm64 container passed 88 tests. Strict all-target Clippy passed for Linux x86_64 and arm64, macOS x86_64, Windows GNU x86_64 and Windows MSVC arm64. Cross-compilation does not exercise OS behavior. No push or hosted CI run was performed.

A real directory observer saw 600 creations followed by SIGINT. JSON retained 512 additions, counted 88 dropped events and reported zero scan errors. HTML disclosed the same loss. A separate true invocation completed in 3,009,708 ns with zero samples and 983,040 bytes of final peak RSS. In a controlling PTY the fixed command dashboard emitted zero bytes during a 250 ms pause and restored the screen before the child printed its final line.

Run `make check`, `cargo build --release`, `cargo test --workspace --release` and `python3 scripts/check_tty.py target/release/whatdid` with a controlling terminal. The PTY test uses CI and NO_COLOR, Unicode input, exit 7, real Ctrl+C, pause, resume and detach. The macOS filesystem rejected invalid UTF-8 names with EILSEQ. Native byte arguments and path encoding were checked on macOS and invalid on-disk names were tested on Linux.

- The Windows input and wait paths need a real console test. A program reading the same terminal can compete with live keys. Use ordinary execution for such commands. Without access to a controlling terminal the UI may be display-only. On Windows another reader can drain the console between the wait and read.
- Snapshots are non-atomic. The scanner skips links and validates queued directories, but ancestor replacement between checks and opening a path remains a race. Use trusted roots. Concurrent writes with preserved size and mtime may be missed. The log is bounded while snapshots and event batches scale with tree size.
- Process identity depends on kernel token resolution and visibility. Polling can miss brief children and rapid file transitions. Tree totals are observed lifetime counters. Watch pause skips polling and the next delta may span the pause. A final poll is not guaranteed.
- Sampler startup or probe failure can leave gaps. A blocked filesystem call or terminal write can delay shutdown. Detached descendants are not killed or reaped by this wrapper. No hours-long soak, full stress under resource exhaustion, cold-cache benchmark or native Windows run was performed.
