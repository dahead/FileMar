# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

# filemar – project rules

filemar is a cross-platform (Windows + Linux) file manager in Rust. The UI moves from **egui** to **GPUI**
(Zed's UI framework, phase 17, decided 2026-11-07): the GPUI app grows in `crates/filemar-gpui` (`gpui` +
`gpui_platform` pinned to one Zed commit in the workspace `Cargo.toml`, like the user's Widow project
`~/RustroverProjects/widow`); the egui app in `crates/filemar` stays the product until the port reaches parity and is
then deleted (stages in `PLAN.md` phase 17). New UI work goes into the GPUI crate. See `PLAN.md` for scope and phases.
FileMan (`..\fileman`, C#/WPF) is a functional reference only – no compatibility with it is required.
**filemar implements every feature in `docs/fileman-features.md`** (FileMan's FEATURES.md, copied into this repo), on
Windows and Linux; the name is always filemar. FileMan is still being developed: when its FEATURES.md changes, copy it
over again (instructions in the file header). Before implementing a feature, check FileMan's **current** source
(`git -C ../fileman log`) instead of relying on the older feature lists in `PLAN.md`.

## Git

- Commit identity for this repo (set repo-local, never globally): `user.email = dahead@mailbox.org`.
- Remote: `ssh://git@codeberg.org/dahead/FileMar.git` (Codeberg). Linux is tested by pulling from there on a Linux machine.
- Line endings LF (`.gitattributes`), so scripts work on Linux.
- Claude commits locally (unsigned, `commit.gpgsign=false` repo-local); the user pushes. Claude never pushes.

## Building

- On Windows build with `cargo` from **PowerShell**, not Git Bash: Git Bash's `/usr/bin/link` shadows the MSVC
  linker (`link.exe`). MSVC comes from VS Professional 2026 ("Desktop development with C++").
- The development machine is a Windows VM used over RDP **without a GPU**: there filemar must run on the CPU
  renderer (wgpu falls back to WARP with ~3.5 fps). Renderers: CPU + GPU with automatic selection, see
  `PLAN.md` §1.1 and `docs/spike.md`. The VM is only for building and functional tests.
- `spike/` is the phase 0 prototype – reference code to port from, not part of the product. It is its own
  standalone workspace: run cargo inside `spike/` (commands in `docs/spike.md` §6);
  it uses `FILEMAR_RENDERER=soft|wgpu`, the product `cpu|gpu`.
- Commands (repository root, PowerShell on Windows):
  ```powershell
  cargo build                                      # debug build (console window kept for eprintln! output)
  cargo test                                       # all tests incl. the 600-line limit
  cargo test -p filemar <test_name>                # single test in one crate
  cargo test -p filemar-core --test loc_limit      # line limit only
  cargo clippy --all-targets; cargo fmt --all      # rustfmt.toml: max_width 120
  $env:FILEMAR_RENDERER="gpu"; cargo run --release # renderer: cpu (default) or gpu
  .\scripts\build.ps1 [-Patch|-NoBump]             # tests, minor version bump, release build into publish\
  .\scripts\bench.ps1 [-SaveBaseline|-AddNew]      # criterion benchmarks vs benchmarks\baseline-<host>.json
  .\scripts\deploy.ps1 [-Build] -Notes "..."         # dist\: ZIP + update manifest; then python scripts\publish.py
  $env:FILEMAR_BENCH="bench.log"; .\target\release\filemar.exe   # self-test, docs/bench-mode.md
  ```
  Linux: same cargo commands, `scripts/build.sh [--patch|--no-bump]`, `scripts/bench.sh [--save-baseline|--add-new]`,
  `scripts/deploy.sh [--build] [--notes ..] [--appimage] [--deb]`, `scripts/release.sh [<tag>] [--tag]` (ZIPs from a git commit;
  users install with `install.sh`). Releases and the update manifest: `docs/releases.md`;
  Claude may run `publish.py --dry-run` but never publishes (same rule as pushing).
  Linux builds need a C toolchain plus X11/Wayland dev headers (see `README.md`).
  Version lives in `[workspace.package]`; the toolchain is pinned in `rust-toolchain.toml` (edition 2024).
- `crates/filemar-gpui` (GPUI port) is its **own workspace** while egui exists (dependency conflict, `PLAN.md`
  phase 17): run cargo inside that folder (`cargo build`, `cargo clippy`, `cargo fmt`); the first build clones Zed
  and takes minutes. It cannot be cross-checked for Windows from Linux – build it on the Windows VM. Headless check:
  `FILEMAR_HEADLESS_BIN=$PWD/crates/filemar-gpui/target/debug/filemar-gpui scripts/headless.sh run --fresh [folder]`.
- Benchmarks (criterion) live in `crates/filemar-core/benches/listing.rs` and
  `crates/filemar-platform/benches/enumerate.rs`; a single one: `cargo bench -p filemar-core --bench listing`.
  `scripts/bench_compare.py` compares results against the baseline.
- **No benchmarks on the Windows VM** (and do not rely on numbers measured there): it is noisy and not
  representative. Benchmarks and performance numbers come from the user's real Windows and Linux hardware.
- Checking the app on Linux without touching the desktop: `scripts/headless.sh` runs filemar in a headless sway
  (own Wayland socket, copied config, single instance off; `FILEMAR_HEADLESS_BIN` picks another binary): `start`,
  `run`, `shot`, `key` (wtype), `click`/`move`/`pointer` (`tools/vpointer`, a standalone virtual-pointer helper), `stop`. Never launch it on the user's desktop.
- Release builds use `windows_subsystem = "windows"` (no console), so `eprintln!` output is invisible there.

## Architecture

- `crates/filemar-core`: pure logic, no UI, no platform code. `tests/loc_limit.rs` is registered as an integration
  test of this crate (`[[test]]` in its `Cargo.toml`) because a virtual workspace root cannot own tests.
- Core conventions: no `#[cfg(target_os)]` – platform differences come in as values/traits: `paths::PathCase`
  (case-insensitive paths on Windows), `naming::NameRules`, `dir_reader::DirReader` (fast native enumeration),
  `file_ops::Trash`. Background work takes a `control::Control` (cancel/pause checkpoints). The file list works on
  `listing::Listing` (string arenas, no per-item allocation) and sorts/filters index vectors (`listing::sort`,
  `listing::filter`); `FileItem::name_key` is a precomputed natural-sort prefix key that must agree with
  `natural_cmp` (test `natural_key_agrees_with_natural_cmp`).
- `crates/filemar-platform`: `Platform` trait (`filemar_platform::current()`); `src/windows/` and `src/linux/` are the
  only places for OS-specific code. Shared code next to them must stay cfg-free (`trash.rs`, `instance.rs`,
  `thumbnail.rs`, `image_util.rs`). Icons/thumbnails/clipboard/locations may block: call them from workers. On Windows
  COM is initialized single-threaded per thread (`util::ensure_com`, same model as the `trash` crate). All Linux
  dependencies are pure Rust, so Linux code can be checked on Windows:
  `cargo clippy --lib --target x86_64-unknown-linux-gnu -p filemar-platform` (`--tests` would also build the
  dev-dependency `criterion`, which needs a Linux C compiler). The other way round, Windows code is checked on Linux
  with `cargo clippy --target x86_64-pc-windows-msvc -p filemar --no-default-features` (no mimalloc: needs a C compiler).
- `crates/filemar`: the binary. No eframe – `runner/` is an own winit event loop (egui-winit input, repaint via an
  `EventLoopProxy` user event, drops all window state in `exiting` to avoid the Linux exit crash) with the automatic
  renderer switch (`renderer_switch.rs`). `render/` holds the `Renderer` trait with `cpu.rs` (crate
  `filemar-egui-software`: the egui_software_backend rasterizer, vendored and parallelized + softbuffer) and
  `gpu.rs` (egui-wgpu; wgpu is used through the `egui_wgpu::wgpu` re-export so versions cannot diverge); renderers take ownership of each `TexturesDelta` (egui debug-asserts that none is dropped unapplied).
  The runner opens any number of windows, each with its own egui context, renderer and `App` (all GPU renderers
  share one wgpu device, `runner/renderer_switch.rs`); `app::Shared` holds
  what all windows share (settings, session, sidebar locations) and the `Request`s a window makes to the runner.
  `app/` is the UI of one window (title bar, menu bar, palette, keyboard, navigation glue), `tabs/` the tabs and
  groups with the animated tab bar and drag & drop, `nav/` the navigation bar (breadcrumbs, subfolder picker),
  `sidebar.rs` the navigation pane, `ops/` the process-wide background file operations (one thread each, the
  "File operations" panel, status bar summary, undo handed back to the starting window), `anim.rs` the
  interruptible ease-out value animation (durations from `theme::metrics`), `network.rs` the network monitor (reachability with a time limit, reconnect), `watch.rs` the folder watcher, `drop.rs` the file drag of a frame and its drop
  targets (`app/dnd.rs` connects it to the platform's native drag & drop, `Platform::attach_dnd`), `list/` the file
  list of one tab (loader, `nav.rs` navigation and the per-tab folder cache, selection, `layout.rs` geometry of all
  views, details/grid painting, pointer, keys, rename, drag), `icons/` the icon/thumbnail/type-name cache with its worker threads, `find/` the search box and quick filter chips,
  `preview/` preview pane and quick look, `dialogs/` properties and batch rename, `archive.rs` ZIP folders,
  `toolbar/` the command bar's buttons and line glyphs (`app/toolbar.rs` places them), `trace.rs` start/exit
  diagnostics (`FILEMAR_TRACE`, exit watchdog, `exit.log`), `update/` the self-update (checking thread, download worker; core `update` holds manifest, unpacking and the
  program swap, `Platform::download` the HTTP part), `bench/` the self-test mode (`FILEMAR_BENCH`),
  `terminal/` embedded shells (session + I/O threads, view with row cache, input, the tab's terminal area; the
  emulator itself is core `terminal`, PTY/ConPTY is `Platform::spawn_shell`), `commands/` the
  command registry (`Cmd` + table; what a command does is in `app/commands.rs`; `keymap.rs` = shortcuts in effect,
  user overrides from the settings – read shortcuts through it, never `Command::default_shortcut`), `prefs/` the
  settings window (pages, search, shortcut editor, about), `theme/` palettes, metrics (all
  sizes/durations) and the UI font.
  `machine.toml` (core `machine`) caches the GPU probe and the UI font; no migration code for any file format.
- UI texts go through core `i18n`: `t("US English text")` or `filemar_core::tf!("{} items", n)`; the English text is
  the key, German lives in `crates/filemar-core/src/i18n/de/*.rs`. Every new visible text needs a German entry.
- egui needs the `default_fonts` feature explicitly (eframe used to enable it) – without it all text renders as boxes.
- Windows resources (icon, PerMonitorV2/long-path manifest) are embedded by `crates/filemar/build.rs` via `winresource`
  from `assets/windows/`; Linux `.desktop` file and icon are in `assets/linux/`.

## Where we are

Check the **Status** table at the top of `PLAN.md` first; it names the next phase (phases 0–16 are done; the
table also lists what is still unverified per platform and open leftovers such as phase 14's share lists). Work one phase at a time and stop
when it is done – the user starts each phase explicitly.

## Hard rules

- **Max 600 lines per code file** (`.rs`, `.ps1`, `.sh`, `.py`, build scripts, …), counting every line including
  comments and blank lines. No exceptions. Split by responsibility into submodules before a file reaches the limit;
  aim for ≤ 400 lines. `tests/loc_limit.rs` enforces this – `cargo test` must pass.
- **US English only** in the project: code, identifiers, types, comments, file and folder names, commit messages,
  log and error texts, UI texts. Other languages only as translation tables (`i18n/<lang>/`).
- The name is **filemar** (crates `filemar-*`, binary `filemar`, config folder `filemar`).
- Platform-specific code only in `crates/filemar-platform/src/{windows,linux}/` behind the `Platform` trait.
- **Performance is the top priority.** Meet the targets in `PLAN.md` §1.4 (e.g. first rows of a 100k-file folder in
  < 10 ms, cached folders < 1 ms, frames < 4 ms). Never do I/O on the UI thread, no per-item heap allocations in hot
  paths, sort/filter on index vectors. Write code that is fast by design: few passes over the data, few
  allocations, read and write files/disk as rarely as possible (batch, cache, avoid repeated stat/open calls). The
  user runs the benchmarks on real hardware; a regression > 10 % there must be fixed.
- UI functions are registered as commands in the command registry; menus, shortcuts and the command palette use it.
- UI/UX rules (Explorer-like look, Chrome/Firefox-style tabs, feedback, functional animation, dialogs, UX principles)
  live in the project skill `.claude/skills/filemar-ui/SKILL.md` – load it before any UI work.
