# Distribution & Packaging

`whatdid` is not yet published to public package registries. This document describes the prepared distribution templates and release workflow for v0.9.0 onward.

## Lean build (without bundled SQLite)

The default build enables SQLite history (`default = ["history"]`). For minimal CI or container binaries (~40% smaller on macOS arm64):

```sh
cargo build --release --locked --no-default-features -p whatdid-cli
```

## Shell completions

Generate completions dynamically from the CLI flags:

```sh
whatdid --completions bash > ~/.local/share/bash-completion/completions/whatdid
whatdid --completions zsh > "${fpath[1]}/_whatdid"
whatdid --completions fish > ~/.config/fish/completions/whatdid.fish
whatdid --completions powershell > whatdid.ps1
whatdid --completions elvish > whatdid.elv
```

## JSON Schema (Draft 2020-12)

Export schemas for CI validation or editor tooling:

```sh
whatdid --schema report > report.schema.json
whatdid --schema benchmark > benchmark.schema.json
whatdid --schema history > history.schema.json
whatdid --schema session > session.schema.json
```

## Package managers (templates)

- **GitHub Releases**: [`.github/workflows/release.yml`](../.github/workflows/release.yml) builds stripped release binaries and SHA-256 checksums for macOS (`arm64`, `x86_64`), Linux (`x86_64`, `arm64`) and Windows (`x86_64`, `arm64`) when a `v*` tag is pushed.
- **Homebrew**: [`packaging/homebrew/whatdid.rb`](../packaging/homebrew/whatdid.rb) formula template. Replace SHA-256 placeholders from `SHA256SUMS.txt` on release.
- **Scoop**: [`packaging/scoop/whatdid.json`](../packaging/scoop/whatdid.json) manifest template with `autoupdate` configuration.
- **crates.io**: Workspace metadata (`description`, `license`, `keywords`, `categories`, `readme`) is prepared in `crates/whatdid-cli/Cargo.toml`. Before the first publish, complete the naming review noted in [`ROADMAP.md`](../ROADMAP.md) and confirm the repository URL.
