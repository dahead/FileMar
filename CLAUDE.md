# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

filemar is a GPUI-based file manager for Windows and Linux (Rust 2024, toolchain pinned to 1.100.0 in
`rust-toolchain.toml`).

## Commands

```sh
cargo build                       # the app only (default-members = crates/filemar); debug = opt-level 1, deps at 3
cargo run -- [folder]             # explorer.exe-like command line, single instance; --new-window for a new window
cargo build --workspace           # every crate, incl. the filemar-i18n tool
cargo clippy --workspace          # lint (clippy + rustfmt come with the pinned toolchain)
cargo clippy -p filemar-platform --target x86_64-pc-windows-gnu -j4   # lints the Windows adapters from Linux
cargo fmt                         # rustfmt.toml: max_width 120, use_small_heuristics "Max"

cargo run -p filemar-i18n -- check    # fails on ids used without English text, broken catalogs, placeholder mismatch
cargo run -p filemar-i18n -- update   # re-extract message ids: rewrites filemar.pot and every <code>.po
cargo run -p filemar-i18n -- status   # translated texts per language
```

Useful env vars at run time: `FILEMAR_CONFIG_DIR=<dir>` (separate config/session folder, handy for testing without
touching the real session), `FILEMAR_TRACE=<file>` (start/exit timing). `FILEMAR_BUILD` overrides the build
number stamped by `crates/filemar/build.rs` (otherwise taken from git).

**Run the app only in a headless sway, never on the user's live desktop** (a Hyprland session on `wayland-1`). Start
a compositor of your own, run filemar on its socket with a separate config folder, and look at it with `grim`:

```sh
printf 'output HEADLESS-1 resolution 1600x1000\n' > <tmp>/sway.conf
env -u DISPLAY -u WAYLAND_DISPLAY WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
    SWAYSOCK=<tmp>/sway.sock sway -c <tmp>/sway.conf &          # creates the next free socket, e.g. wayland-2
env -u DISPLAY WAYLAND_DISPLAY=wayland-2 FILEMAR_CONFIG_DIR=<tmp>/cfg target/debug/filemar --new-window <folder> &
env -u DISPLAY WAYLAND_DISPLAY=wayland-2 grim <tmp>/shot.png  # screenshot
env -u DISPLAY WAYLAND_DISPLAY=wayland-2 target/tools/vptr 1600 1000 move 550 129 click   # mouse (make vptr)
env -u DISPLAY WAYLAND_DISPLAY=wayland-2 wtype -M ctrl -k Right -m ctrl                    # keys
```

The headless sway has no input devices, so `swaymsg seat … cursor` reaches no client: the mouse goes through `vptr`
(a virtual pointer: `move X Y`, `click|down|up [l|r|m]`, `scroll N`, `sleep MS`, coordinates in output pixels).

Build, install and release go through the `Makefile` (Linux; `make help` lists targets and variables):
`make start` (starts `target/debug/filemar` as it is, without building – so after a change run `cargo build -j4`
once it is clippy-clean, and the user can start it right away),
`make build` (profile `release`, thin LTO, into `publish/`), `make dist` (profile `dist`, fat LTO; sets the release
version in `[workspace.package]` first, `BUMP=patch|minor|none`), `make install` / `make uninstall`, `make package`
(tarball, AppImage, `DEB=1`, update manifest into `dist/`), `make publish` (signs the manifests with the release key
and uploads to GitHub, or `SHARE=<dir>`), `make release`, `make app` and `make app-package` (on a Mac only:
`filemar.app`, signed ad hoc, and its release ZIP with manifest; the work is in `tools/macos/bundle.sh`, which must
run with bash 3.2 and BSD tools), `make sync-maynard`, `make clean`, `make check`, `make icons` (renders the program
icon's PNG, ICO and ICNS from the SVGs in `assets/icon/`; needs `resvg`), `make vptr` (the virtual mouse for the
headless sway, into `target/tools/vptr`). Do not run
version-bumping or publishing targets unless asked. Update manifests must be signed with a key from
`assets/update-key.pub`, otherwise filemar refuses the update.

Versions: a release is `major.minor.patch`. Between two releases `[workspace.package]` holds the next number as a
pre-release (`0.1.23-alpha`), so a build after a release does not pass for it: after a GitHub release `make publish`
sets it (`PRE=alpha|beta`, default `alpha`) and it is committed; `make dist` removes the suffix again for the release
(`BUMP=patch`), or goes on to the next minor version (`BUMP=minor`). The update check counts a pre-release as older
than the release of its number.

## Architecture

Cargo workspace, all crates in `crates/` (`members = ["crates/*"]`); `3rdparty/` is excluded. Layering, bottom up:

- `filemar-i18n` – translation runtime (no deps). UI texts are **message ids** (`area.name`, e.g. `cmd.copy_path`),
  never literal strings: `t(id)`, `tf!` (placeholders), `tn!` (plurals), `tr_mark!` (ids in tables translated later).
  The texts, English included, live in `crates/filemar-i18n/i18n/*.po`; the build script validates and embeds them.
  A new id needs an entry in `en.po` (and `de.po`) – run the `update`/`check` commands above.
- `filemar-fs` – file system domain (listings, VFS, file ops, archives, compare, rename, search, folder trees). No
  UI, no platform code.
- `filemar-term` – terminal emulator (VT bytes → cell grid). No UI.
- `filemar-core` – application model (settings, session, navigation, tags, undo, jobs, launch, update). No UI, no
  platform code.
- `filemar-audio` – the program's one audio player (rodio: symphonia decodes, cpal plays), a track's tags and cover
  (lofty), its waveform with the cache on disk and the spectrum of what sounds (rustfft). No UI, no platform code;
  the app hangs the player in as a service the views reach through `ViewHost::audio()`.
- `filemar-remote` – SFTP/FTP/FTPS (russh, suppaftp, tokio) behind `filemar_fs::server::RemoteFs`; used via
  `filemar_remote::hub()`.
- `filemar-platform` – the `Platform` trait with `linux/`, `windows/` and `macos/` adapters (macOS: a first start, much
  still answers "not supported"); `unix/` holds what the adapters for Unix systems share. **All OS-specific code lives
  here; the rest of the code base has no `#[cfg(target_os)]`.** Anything that may block (icons, thumbnails,
  clipboard, disk space) runs on worker threads, never the UI thread.
- `filemar-ui-base` – UI base: animation, theme core, keys, formatting, workers, text painting.
- `filemar-view` – view framework: the list core views read/change, the view interface (`view_roles`,
  `view_mouse`, `view_cx`), ports the app implements (`view_host`, `list_facts`), shared parts (`rows`, `paint`…),
  and the view `registry` (each view provides a `ViewSpec`; the app lists the specs once, see
  `crates/filemar/src/list/view_states.rs`).
- `filemar-view-*` – one crate per special view (audio, calendar, columns, fps, library, metro, office, plat, scape,
  space, timeline, video), each depending only on the layers above, not on the app or on each other. Each keeps its UI-free model
  (layout, rules, physics, scans, settings records) in its own `model` module.
- `filemar` – the GPUI application binary that wires everything together (`app/`, `list/`, `tabs/`, `sidebar/`,
  `dialogs/`, `ops/`, `update/`, …).

GPUI is the UI framework from Zed (its own repository `zed-industries/gpui`, remote `gpui` in maynard), vendored as
the fork "maynard" in `3rdparty/GPUI/maynard/`: GPUI's history with filemar's own commits on top. **Never edit that
copy by hand**: changes are made and committed in the separate maynard repo (`../maynard`), then copied over with
`make sync-maynard`. The first build compiles GPUI (minutes, several GB in `target/`).

## Conventions

- There are no automated tests and none are to be written: the author and the users test the app by using it.
- Commit as soon as a phase is finished (a step or part of a plan in `docs/`, once it builds and clippy and fmt are
  clean): one commit per phase, never several finished phases left uncommitted in the working tree.
- Each module starts with a `//!` doc comment explaining its role (comments name modules and types, never file
  paths); crate descriptions in `Cargo.toml` state what the crate does and does not contain (e.g. "no UI, no platform code") – keep those boundaries.
