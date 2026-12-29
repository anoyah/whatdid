# Maintaining whatdid

**DevTools for your terminal.** Understand what happens when you run a command.

- Organize product work around Resource Analysis, Filesystem Impact, Execution Timeline and Visual Reports. Keep whatdid as the working name until a pre-release naming review.
- Follow ROADMAP.md for release scope. Keep terminal, JSON, future standalone HTML and TUI views grounded in the same portable measurements. Document counter units, observation scope, gaps and attribution limits. Never imply causation from a snapshot.
- Keep sampling bounded, local and interruptible. Test missing counters and short-lived commands as well as sustained workloads. Preserve the low-overhead execution path.

- Use stable Rust, edition 2024. Keep source, comments and primary docs in English. Keep the Chinese README aligned.
- Keep CLI parsing and stream policy at the boundary. Core contains portable types only. Runner owns execution, platform owns OS APIs, report owns presentation. Add crates only for working features.
- Preserve argv as OS strings, inherited input, pipeline semantics, exit status and privacy. Never invoke an implicit shell or persist arguments or environment. Represent missing metrics explicitly.
- Explain the invariants of every unsafe block. Avoid background services, elevated permissions and runtime network dependencies.
- Prefer apply_patch for manual edits. Explain review and undo implications before scripted rewrites. Preserve unrelated work.
- Run make check and smoke-test real commands. Cover behavior changes with unit and CLI tests, review snapshots and run CI on macOS, Linux and Windows. Report untested platforms honestly.
- Use SemVer and one workspace version. Commit Cargo.lock. Document breaking CLI and JSON changes and maintain dual licensing. Do not tag, publish or push without authorization.
- Update ROADMAP.md, CHANGELOG.md and docs/STATUS.md after each development cycle. Update usage, architecture and benchmark notes when affected. Record measurements separately from goals.
