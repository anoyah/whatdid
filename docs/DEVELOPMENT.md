# Development

For process changes, run the family integration test on each supported OS. Include overlapping branches, a grandchild and a delay before root exit. Check disappearance, recycled PIDs, inaccessible counters, top-three ranking, no argument leakage and alignment at narrow widths. Exercise Linux both with and without /proc thread children files where available.

For filesystem changes, use a temporary directory outside the repository. Test metadata, hashes and diffs with real additions, modifications and removals, nested ignore rules, missing paths and unchanged trees. Check that child stdout and status survive both scans and that no file fields appear without observation. Validate display widths and control-character escaping with synthetic names.

Use stable Rust with rustfmt and clippy. Run `cargo build --locked`, `make check` and `cargo run -- --help`. On Windows run the Cargo commands in the Makefile directly.

Smoke-test a pipeline, JSON parsing, a failing command and Ctrl+C during a long foreground command. Review output at narrow widths and with NO_COLOR. Check release builds separately before reporting performance.

For resource changes, compare a short command and a sustained workload in default and --low-overhead modes. Check monotonic sample times, the 512-point bound, missing counters and interrupted waits. Use a temporary directory for I/O tests. Never assume logical file size equals storage traffic.
