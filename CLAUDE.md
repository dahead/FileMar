# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

# filemar – project rules

filemar is a cross-platform (Windows + Linux) file manager in Rust. The UI is **GPUI** (Zed's UI framework; phase 17
replaced egui with it, 2026-11-08): `gpui` + `gpui_platform` are pinned to one Zed commit in the workspace
`Cargo.toml`, like the user's Widow project `~/RustroverProjects/widow` (GPUI has no stable API: move the pin on both
at once, `cargo check` lists the breaks). `PLAN.md` holds the open phases and the backlog.
filemar stands on its own: there is no reference program; every feature works on Windows and Linux.

## Git

- Commit identity for this repo (set repo-local, never globally): `user.email = dahead@mailbox.org`.
- Remote: `ssh://git@codeberg.org/dahead/FileMar.git` (Codeberg). Linux is tested by pulling from there on a Linux machine.
- Line endings LF (`.gitattributes`), so scripts work on Linux.
- Claude commits every change (unsigned, `commit.gpgsign=false` repo-local) and pushes to `origin` right after each commit.

## Building

- On Windows build with `cargo` from **PowerShell**, not Git Bash: Git Bash's `/usr/bin/link` shadows the MSVC
  linker (`link.exe`). MSVC comes from VS Professional 2026 ("Desktop development with C++").
- The development machine is a Windows VM used over RDP **without a GPU**: GPUI renders with DirectX 11 and runs on
  the WARP software adapter there (GPUI has no CPU renderer). The VM is only for building and functional tests.
  The first build clones Zed's repository and compiles GPUI (minutes, several GB under `target/`). GPUI cannot be
  cross-checked for Windows from Linux (its build script needs a Windows resource compiler): build it on the VM.
- Commands (repository root, PowerShell on Windows):
  ```powershell
  cargo build                                      # debug build (console window kept for eprintln! output)
  cargo test                                       # all tests incl. the 600-line limit
  cargo test -p filemar <test_name>                # single test in one crate
  cargo test -p filemar-core --test loc_limit      # line limit only
  cargo clippy --all-targets; cargo fmt --all      # rustfmt.toml: max_width 120
  cargo run -p filemar-i18n -- update              # new UI texts into filemar.pot and every <code>.po
  cargo run --release                              # release build (no console window)
  .\scripts\build.ps1 [-Dist [-Minor|-NoBump]]     # tests, release build into publish\; -Dist: public build with a
                                                   # patch version bump (+0.0.1), put back when the build fails
  .\scripts\bench.ps1 [-SaveBaseline|-AddNew]      # criterion benchmarks vs benchmarks\baseline-<host>.json
  .\scripts\deploy.ps1 [-Build] -Notes "..."         # dist\: ZIP + update manifest; then python scripts\publish.py
  .\scripts\release.ps1 [-Ref <tag>] [-Tag]          # dist\: program + source ZIP from a git commit (clean export)
  .\scripts\install.ps1 [-System] [-Uninstall]       # install publish\filemar.exe (Start menu, PATH, Installed apps)
  $env:FILEMAR_BENCH="bench.log"; .\target\release\filemar.exe   # self-test, docs/bench-mode.md
  ```
  Linux: same cargo commands, `scripts/build.sh [--dist [--minor|--no-bump]]`, `scripts/bench.sh [--save-baseline|--add-new]`,
  `scripts/deploy.sh [--build] [--notes ..] [--appimage] [--deb]`, `scripts/release.sh [<tag>] [--tag]` (ZIPs from a git commit;
  users install with `install.sh`). Releases and the update manifest: `docs/releases.md`;
  Claude may run `publish.py --dry-run` but never publishes. Updates are signed with the release key
  (`scripts/signing.py`, public half in `assets/update-key.pub`); Claude never creates, reads or uses the private key.
  Linux builds need a C toolchain plus X11/Wayland dev headers (Debian/Ubuntu:
  `build-essential pkg-config libx11-dev libxkbcommon-dev libwayland-dev`).
  Profile `release` is thin LTO (our builds and tests); `dist` (fat LTO, one codegen unit, one core) is only for
  public releases: `build --dist` / `-Dist`, which `deploy` uses and requires, and `release.sh`.
  Version lives in `[workspace.package]`; the toolchain is pinned in `rust-toolchain.toml` (edition 2024).
- The workspace uses `members = ["crates/*"]`: any folder under `crates/` without a `Cargo.toml` makes every cargo
  command fail ("failed to load manifest for workspace member").
- Profiles: debug builds compile filemar's own crates at `opt-level = 1` and all dependencies at 3. Release keeps
  `panic = "unwind"` on purpose, so a panicking icon/thumbnail decoder is caught on its worker thread instead of ending
  the program.
- Benchmarks (criterion) live in `crates/filemar-core/benches/listing.rs` and
  `crates/filemar-platform/benches/enumerate.rs`; a single one: `cargo bench -p filemar-core --bench listing`.
  `scripts/bench_compare.py` compares results against the baseline.
- **No benchmarks on the Windows VM** (and do not rely on numbers measured there): it is noisy and not
  representative. Benchmarks and performance numbers come from the user's real Linux hardware (there is no real Windows
  hardware, only VMs).
- Checking the app on Linux without touching the desktop: `scripts/headless.sh` runs filemar in a headless sway
  (own Wayland socket, copied config, single instance off; `FILEMAR_HEADLESS_BIN` picks another binary): `start`,
  `run`, `shot`, `key` (wtype), `click`/`move`/`pointer` (`tools/vpointer`, a standalone virtual-pointer helper), `stop`. Never launch it on the user's desktop.
- Release builds use `windows_subsystem = "windows"` (no console), so `eprintln!` output is invisible there.

## Architecture

- `crates/filemar-core`: pure logic, no UI, no platform code. The repository-root `tests/loc_limit.rs` is registered
  as an integration test of this crate (`[[test]]` with `path = "../../tests/loc_limit.rs"` in its `Cargo.toml`)
  because a virtual workspace root cannot own tests; so is `tests/i18n_catalogs.rs` (catalogs agree with the
  source, English and German complete, placeholder counts match).
- `crates/filemar-i18n` (no dependencies): gettext catalogs (`po`), plural rules, the message id extractor for
  `t` / `tf!` / `tn!` / `tr_mark!`, and the `filemar-i18n` tool (`update`, `check`, `status`, `new`). Core's build
  script uses it to check and embed `crates/filemar-core/i18n/*.po`.
- Core conventions: no `#[cfg(target_os)]` – platform differences come in as values/traits: `paths::PathCase`
  (case-insensitive paths on Windows), `naming::NameRules`, `dir_reader::DirReader` (fast native enumeration),
  `file_ops::Trash`. Background work takes a `control::Control` (cancel/pause checkpoints). The file list works on
  `listing::Listing` (string arenas, no per-item allocation) and sorts/filters index vectors (`listing::sort`,
  `listing::filter`); `FileItem::name_key` is a precomputed natural-sort prefix key that must agree with
  `natural_cmp` (test `natural_key_agrees_with_natural_cmp`).
- `crates/filemar-platform`: `Platform` trait (`filemar_platform::current()`); `src/windows/` and `src/linux/` are the
  only places for OS-specific code. Shared code next to them must stay cfg-free (`trash.rs`, `instance.rs`,
  `thumbnail.rs`, `image_util.rs`). `local_socket` is the one socket between filemar's processes (Linux: path
  sockets in the user's runtime folder, same user only), `temp::dir()` the private temporary folder of this process
  (removed at exit) – never write into the shared temp folder directly. Icons/thumbnails/clipboard/locations may block: call them from workers. On Windows
  COM is initialized single-threaded per thread (`util::ensure_com`, same model as the `trash` crate). All Linux
  dependencies are pure Rust, so Linux code can be checked on Windows:
  `cargo clippy --lib --target x86_64-unknown-linux-gnu -p filemar-platform` (`--tests` would also build the
  dev-dependency `criterion`, which needs a Linux C compiler). The other way round, Windows code of the platform crate
  is checked on Linux with `cargo clippy --target x86_64-pc-windows-msvc -p filemar-platform` (not `-p filemar`:
  GPUI's Windows build script needs the Windows SDK).
- `crates/filemar-remote`: SFTP (`russh`, `russh-sftp` on a two-thread tokio runtime), FTP / FTPS (`suppaftp`,
  rustls) as core `remote::RemoteFs`; `hub()` is the process-wide pool (one connection per server, logins, host
  keys, passwords in memory only). Its tests start a user-mode `sshd` (skipped without one); FTP runs with
  `FILEMAR_TEST_FTP=host:port`. It cannot be cross-checked for Windows from Linux (`ring` needs the Windows C
  toolchain). Paths of server folders (`sftp://user@host:port/path`) travel through filemar as `PathBuf`s; core
  `remote::is_remote` tells them apart: local-only features check it (`FileList::has_local_items`).
- `crates/filemar`: the binary, a GPUI application (`gpui_platform::application()`). Conventions of the GPUI code are
  in `docs/gpui-port.md` (shared state, palette, texts, widgets, workers waking the UI). `shared.rs` is the
  `Shared` global (settings, session, locations, shells, updater, network monitor); `windows/` the registry of open
  windows and the session saving; `runner/` process level (single instance, tray, peers = windows of other filemar
  processes, exit and restart); `launch.rs` the command line. `app/` is one window (`Root`: layout, title bar, menu
  bar, palette, command bar, keyboard, dialogs host, navigation glue; what a command does is `app/commands.rs`,
  enabled/checked state `app/command_state.rs`), `tabs/` the tabs and groups with the animated tab bar and drag &
  drop, `nav/` the navigation bar (breadcrumbs, subfolder picker, address completion), `sidebar/` the navigation
  pane, `find/` the search box and quick filter chips, `list/` the file list of one tab (an entity painted on one
  GPUI canvas: loader, `nav.rs` navigation and the folder cache, selection, `layout.rs` geometry of all views,
  pointer, keys, rename, drag, `look.rs` the folder's look remembered per folder (core `folder_view`: view, zoom, sort,
  grouping, columns), `scape/` the 3D landscape view – its geometry, camera and subfolder scan are core
  `scape`), `icons/` the icon/thumbnail/type-name cache (GPUI images, worker threads),
  `watch.rs` the folder watcher, `persist.rs` saving settings and session on background threads (only the newest
  state is written), `archive.rs` archives (ZIP, tar.*) as read-only folders, `ops/` the process-wide background file operations (panel, conflicts, undo; `queue.rs` the automatic job queue per drive, rules in core `job_queue`), `jobs/` the jobs view (a tab
  with the path `::Jobs` and no file list, like a shell tab),
  `drop.rs` drag & drop (GPUI drags inside filemar, `ExternalPaths` from other apps, `Platform::start_file_drag`
  for drags out on Windows), `preview/` preview pane and quick look, `terminal/` embedded shells (custom element
  with a row cache; the emulator is core `terminal`, PTY/ConPTY `Platform::spawn_shell`), `dialogs/` properties,
  batch rename, disk usage and the other dialogs, `prefs/` the settings window, `widgets/` shared controls (text
  field, menus, buttons, drop-down, slider, …, `pen.rs` line icons), `toolbar/` the command bar's buttons and
  glyphs, `commands/` the command registry (`Cmd` + table; `keymap.rs` = shortcuts in effect, user overrides from the
  settings – read shortcuts through it, never `Command::default_shortcut`; `key.rs` keys and shortcuts with GPUI's
  key names; the settings store shortcuts in GPUI's keystroke notation, "ctrl-shift-t"), `anim.rs` the interruptible ease-out animation, `network.rs` the
  network monitor (also re-reads the cloud folders when the sync clients' configuration changed), `sync/` rsync sync
  pairs at run time (core `cloud` holds the model, parsers and server addresses), `update/` the self-update, `bench/` the self-test (`FILEMAR_BENCH`, incl. the 100 MB own-memory
  budget), `trace.rs` start/exit diagnostics (`FILEMAR_TRACE`), `allocator.rs` the global allocator (mimalloc, purge
  delay, own-memory figure, optional dhat heap profile), `compared.rs` the results of "Compare files" (core
  `compare_files`; kept with their job, shown as the tab `::Compare:<id>` by `list/compare_view.rs`), `theme/` palettes, metrics (all sizes/durations),
  monospace font. `machine.toml` (core `machine`) caches the UI font family; no migration code for any file format.
- UI texts go through core `i18n` (gettext catalogs). The code holds only short message ids – `area.name`, lowercase
  words with dots, e.g. `cmd.copy_path`, `common.cancel` (`common.` for texts used in several areas) – never the
  text; every text, US English included, lives in the catalogs. `t("prefs.language")`,
  `filemar_core::tf!("common.x_of_y", a, b)`, counts with `filemar_core::tn!("common.items", n)` (one plural id, its
  forms in the catalogs; never `if n == 1`), labels in tables with `tr_mark!("…")` (translated where shown with
  `t(label)`; the platform crate has its own `tr_mark!`). Placeholders are `{}`, filled in order; a `tf!` / `tn!`
  must fill exactly as many as the English text has. Languages are `crates/filemar-core/i18n/<code>.po`, English is
  `en.po` (the fallback for missing texts); built in as sorted static tables (a new file is a new language,
  `cargo run -p filemar-i18n -- new <code> <name> "<plural forms>"` starts it from English marked fuzzy); dates and
  number marks come from them too. After adding ids run `cargo run -p filemar-i18n -- update` (rewrites
  `filemar.pot` and every `.po`), then give every new id its text in `en.po` and `de.po` – `cargo test`
  (`i18n_catalogs`) fails until all is done.
- GPUI: background threads never touch GPUI state – they send a message and wake a foreground task (`cx.spawn`);
  `window.request_animation_frame()` only while painting (from event handlers use `window.refresh()`); a plain-key
  shortcut never fires while a text field has the focus (`app/keyboard.rs` `typing`).
- Windows resources (icon, version info) are embedded by `crates/filemar/build.rs` via `winresource`
  from `assets/windows/`; Linux `.desktop` file and icon are in `assets/linux/`.

## Where we are

Check the **Status** section at the top of `PLAN.md` first. Phases 0–29 are done and their descriptions are removed
from the plan. Phase 22 (done) ported the fixes and features of the git tag `plugin-api-freeze` (a discarded state
with a plugin API) to `main`, never the plugin API itself; there is no plugin API and none is to be rebuilt. The
Status section also lists what is still open (checks by hand on Linux).
Work one phase at a time and stop when it is done – the user starts each phase explicitly.

## Hard rules

- **Max 600 lines per code file** (`.rs`, `.ps1`, `.sh`, `.py`, build scripts, …), counting every line including
  comments and blank lines. No exceptions. Split by responsibility into submodules before a file reaches the limit;
  aim for ≤ 400 lines. `tests/loc_limit.rs` enforces this – `cargo test` must pass.
- **US English only** in the project: code, identifiers, types, comments, file and folder names, commit messages,
  log and error texts, UI texts. Other languages only as translation catalogs (`i18n/<code>.po`).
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
