# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

filemar is a GPUI-based file manager for Windows and Linux (Rust 2024, toolchain pinned to 1.98.0 in
`rust-toolchain.toml`). The user-facing README is `publish/README.md` (copied into release packages).

## Commands

```sh
cargo build                       # the app only (default-members = crates/filemar); debug = opt-level 1, deps at 3
cargo run -- [folder]             # explorer.exe-like command line, single instance; --new-window for a new window
cargo build --workspace           # every crate, incl. the filemar-i18n tool
cargo clippy --workspace          # lint (clippy + rustfmt come with the pinned toolchain)
cargo fmt                         # rustfmt.toml: max_width 120, use_small_heuristics "Max"
cargo test -p <crate> <name>      # single test (there are currently no #[test]s in the tree)

cargo run -p filemar-i18n -- check    # fails on ids used without English text, broken catalogs, placeholder mismatch
cargo run -p filemar-i18n -- update   # re-extract message ids: rewrites filemar.pot and every <code>.po
cargo run -p filemar-i18n -- status   # translated texts per language
```

Useful env vars at run time: `FILEMAR_CONFIG_DIR=<dir>` (separate config/session folder, handy for testing without
touching the real session), `FILEMAR_TRACE=<file>` (start/exit timing). `FILEMAR_BUILD` overrides the build
number stamped by `crates/filemar/build.rs` (otherwise taken from git).

Release scripts (bash + PowerShell twins in `scripts/`): `build.sh` (profile `release`, thin LTO, into `publish/`;
`--dist` = fat-LTO public build that bumps the patch version in `[workspace.package]`), `deploy.sh` (packages into
`dist/`), `publish.py` (Codeberg release / share, signs the update manifest via `signing.py`), `release.sh`,
`clean.sh`. Do not run version-bumping or publishing scripts unless asked.

## Architecture

Cargo workspace, all crates in `crates/` (`members = ["crates/*"]`); `3rdparty/` is excluded. Layering, bottom up:

- `filemar-i18n` – translation runtime (no deps). UI texts are **message ids** (`area.name`, e.g. `cmd.copy_path`),
  never literal strings: `t(id)`, `tf!` (placeholders), `tn!` (plurals), `tr_mark!` (ids in tables translated later).
  The texts, English included, live in `crates/filemar-i18n/i18n/*.po`; the build script validates and embeds them.
  A new id needs an entry in `en.po` (and `de.po`) – run the `update`/`check` commands above.
- `filemar-fs` – file system domain (listings, VFS, file ops, archives, compare, rename, search). No UI, no platform code.
- `filemar-term` – terminal emulator (VT bytes → cell grid). No UI.
- `filemar-scenes` – scene models of the special views. No UI.
- `filemar-core` – application model (settings, session, navigation, tags, undo, jobs, launch, update). No UI, no
  platform code.
- `filemar-remote` – SFTP/FTP/FTPS (russh, suppaftp, tokio) behind `filemar_fs::server::RemoteFs`; used via
  `filemar_remote::hub()`.
- `filemar-platform` – the `Platform` trait with `linux/` and `windows/` adapters. **All OS-specific code lives
  here; the rest of the code base has no `#[cfg(target_os)]`.** Anything that may block (icons, thumbnails,
  clipboard, disk space) runs on worker threads, never the UI thread.
- `filemar-ui-base` – UI base: animation, theme core, keys, formatting, workers, text painting.
- `filemar-view` – view framework: the list core views read/change, the view interface (`view_roles`,
  `view_mouse`, `view_cx`), ports the app implements (`view_host`, `list_facts`), shared parts (`rows`, `paint`…),
  and the view `registry` (each view provides a `ViewSpec`; the app lists the specs once, see
  `crates/filemar/src/list/view_states.rs`).
- `filemar-view-*` – one crate per special view (calendar, fps, library, metro, plat, scape, space, timeline), each
  depending only on the layers above, not on the app or on each other.
- `filemar` – the GPUI application binary that wires everything together (`app/`, `list/`, `tabs/`, `sidebar/`,
  `dialogs/`, `ops/`, `update/`, …).

GPUI is Zed's UI framework, vendored as the fork "maynard" in `3rdparty/GPUI/maynard/`. **Never edit that copy by
hand**: changes are made and committed in the separate maynard repo (default `../maynard`), then copied over with
`scripts/sync-maynard.sh [--rev <commit>]`. The first build compiles GPUI (minutes, several GB in `target/`).

## Conventions

- Workspace lint `unreachable_pub = "warn"`; every crate opts in with `[lints] workspace = true`. Shared deps go in
  `[workspace.dependencies]`.
- Each module starts with a `//!` doc comment explaining its role; crate descriptions in `Cargo.toml` state what the
  crate does and does not contain (e.g. "no UI, no platform code") – keep those boundaries.
- Release panics use `unwind` on purpose: decoder panics are caught on their worker (`icons/worker.rs`).
- Line endings are LF everywhere (`.gitattributes`), including `.ps1`.
- `CLAUDE.local.md` and `review.zip` are git-ignored private files.
