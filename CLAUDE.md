# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

filemar is a file manager for Linux, Windows and macOS, written in Rust (edition 2024, toolchain pinned in
`rust-toolchain.toml`) on GPUI, the UI framework from Zed.

## Commands

```sh
CARGO_BUILD_JOBS=4 make check         # rustfmt, clippy for every crate, translation check: the check for a change
cargo clippy -p <crate> -j4           # one crate only
cargo clippy -p filemar-platform --target x86_64-pc-windows-gnu -j4   # the Windows adapters, from Linux
cargo fmt
cargo run -p filemar-i18n -- update   # re-extract the message ids into filemar.pot and every .po
cargo build -j4                       # the app only (default member), debug
make start ARGS=<folder>              # start the debug build that is there, without building
```

- Clippy is enough to check a change. A debug build takes minutes, so build only when the program is to be started.
- There are no automated tests and none are to be written: the author and the users test by using the app.
- The macOS adapters cannot be checked from Linux (a C dependency needs Apple's compiler). Say so when a change
  touches them. `make app` builds `filemar.app` on a Mac.
- `make help` lists the targets for installing, packaging and releasing. Do not run `make dist`, `publish` or
  `release` unless asked: they change the version or publish.
- Between releases the version in `Cargo.toml` is the next number as a pre-release (`0.1.27-alpha`); the release
  targets maintain it.

### Running the app

Never start it on the user's live desktop, only in a headless sway of your own, with a separate config folder:

```sh
printf 'output HEADLESS-1 resolution 1600x1000\n' > <tmp>/sway.conf
env -u DISPLAY -u WAYLAND_DISPLAY WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 WLR_RENDERER=pixman \
    SWAYSOCK=<tmp>/sway.sock sway -c <tmp>/sway.conf &            # opens the next free socket, e.g. wayland-2
env -u DISPLAY WAYLAND_DISPLAY=wayland-2 FILEMAR_CONFIG_DIR=<tmp>/cfg target/debug/filemar --new-window <folder> &
env -u DISPLAY WAYLAND_DISPLAY=wayland-2 grim <tmp>/shot.png      # screenshot
env -u DISPLAY WAYLAND_DISPLAY=wayland-2 target/tools/vptr 1600 1000 move 550 129 click   # mouse, from `make vptr`
env -u DISPLAY WAYLAND_DISPLAY=wayland-2 wtype -M ctrl -k Right -m ctrl                   # keys
```

`swaymsg seat … cursor` does not work there, as the headless sway has no input devices. `vptr` also takes
`down|up [l|r|m]`, `scroll N` and `sleep MS`. `FILEMAR_TRACE=<file>` logs the timing of start and exit.

## Architecture

A Cargo workspace in `crates/`, layered from the bottom up:

1. `filemar-i18n` (translations), `filemar-fs` (file system domain: listings, operations, archives, search),
   `filemar-term` (terminal emulator), `filemar-audio` (player), `filemar-remote` (SFTP/FTP) and `filemar-core`
   (application model: settings, session, navigation, undo, jobs). No UI and no platform code in any of them.
2. `filemar-platform`: the `Platform` trait, split into areas (icons, clipboard, trash, previews …), with adapters in
   `linux/`, `windows/` and `macos/`; `unix/` and `common/` hold what several share. **OS-specific code lives only
   here**; other crates have no `#[cfg(target_os)]`.
3. `filemar-ui-base` (theme, animation, keys, workers, text painting) and `filemar-view` (the view framework: the list
   core, the view interface and the ports the app implements for the views).
4. `filemar-view-*`: one crate per special view, depending neither on the app nor on each other.
5. `filemar`: the GPUI program that wires everything together.

What spans several of them:

- **Views** provide a `ViewSpec`. The app lists the specs once, in `crates/filemar/src/list/view_states.rs`; a new view
  is registered there. Services such as the audio player reach a view through `ViewHost`.
- **Blocking work** (icons, thumbnails, clipboard, disk space, folder reads) runs on worker threads, never on the UI
  thread. A lookup in the icon cache returns nothing at first and notifies the list when the result arrives.
- **Settings** are written to the file in full, so a changed default reaches new installations only.
- **UI texts** are message ids (`cmd.copy_path`), never literal strings: `t(id)`, `tf!` (placeholders), `tn!`
  (plurals), `tr_mark!` (ids in tables, translated later). A new id needs its text in `en.po` and `de.po` in
  `crates/filemar-i18n/i18n/`.
- **GPUI** is vendored in `3rdparty/GPUI/maynard/` from filemar's fork "maynard". Never edit that copy: change and
  commit in the checkout `../maynard`, then run `make sync-maynard`, which replaces the copy.

## Conventions

- Each module starts with a `//!` comment that explains its role; comments name modules and types, never file paths.
- The `description` in a crate's `Cargo.toml` says what the crate contains and what it must not; keep to it.
- Every `unsafe` block has a `// SAFETY:` comment (clippy warns otherwise).
- Commit each finished phase of a plan in `docs/` on its own, once `make check` is clean.
