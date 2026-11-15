# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

# filemar – project rules

filemar is a cross-platform (Windows + Linux) file manager in Rust. The UI is **GPUI** (Zed's UI framework):
`gpui` + `gpui_platform` are pinned to one Zed commit in the workspace `Cargo.toml`, like the user's Widow project
`~/RustroverProjects/widow` (GPUI has no stable API: move the pin on both at once, `cargo check` lists the breaks).
`TODO.md` holds the open work (plugins, bugs, tests). FileMan (`..\fileman`, C#/WPF) was the functional model; no
compatibility with it is required.

## Git

- Commit identity for this repo (set repo-local, never globally): `user.email = dahead@mailbox.org`.
- Remote: `ssh://git@codeberg.org/dahead/FileMar.git` (Codeberg). Linux is tested by pulling from there on a Linux machine.
- Line endings LF (`.gitattributes`), so scripts work on Linux.
- Claude commits (unsigned, `commit.gpgsign=false` repo-local) and pushes to `origin` after each commit, so the Windows VM can pull it.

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
  cargo run --release -p filemar                   # release build (no console window); `cargo build` also builds filemar-plugin-host
  .\scripts\build.ps1 [-Dist]                      # release build (thin LTO) into publish\ only: no tests, no version change
  .\scripts\test.ps1 [-Pull] [-Release] [-Quick]    # after a pull: fmt, clippy, tests, build, self-test, summary
  .\scripts\windows-checks.ps1 [-Pull] [-Skip tests,install,manual] [-Topic ..]  # every Windows check in turn (the three below)
  .\scripts\check-install.ps1 [-Binary ..] [-System] [-Remove]  # install.ps1 end to end; filemar stays installed
  .\scripts\manual-checks.ps1 [-Topic ..] [-Resume last] [-List]  # checks by hand (list: manual-checks.psd1), answers in target\manual-checks\
  .\scripts\install.ps1 [-System] [-Uninstall]      # install publish\ (or a release ZIP) for the user / all users
  .\scripts\bench.ps1 [-SaveBaseline|-AddNew]      # criterion benchmarks vs benchmarks\baseline-<host>.json
  .\scripts\deploy.ps1 -Notes "..."                 # packs publish\ (built with -Dist) into dist\: ZIP + update manifest; then python scripts\publish.py
  $env:FILEMAR_BENCH="bench.log"; .\target\release\filemar.exe   # self-test, docs/bench-mode.md
  ```
  Linux: same cargo commands; the `Makefile` wraps the Linux scripts (`make` lists the targets: `build`, `install`,
  `test`, `quick`, `plugins`, `install-plugins`, `deploy`, `release`, `bench`, …; options via `ARGS="..."`),
  `scripts/build.sh [--dist]`, `scripts/test.sh [--pull] [--release] [--quick]` (self-test in the headless sway), `scripts/bench.sh [--save-baseline|--add-new]`,
  `scripts/deploy.sh [--notes ..] [--appimage] [--deb]`, `scripts/release.sh [<tag>] [--tag]` (ZIPs from a git commit;
  users install with `install.sh`). Releases and the update manifest: `docs/releases.md`;
  Claude may run `publish.py --dry-run` but never publishes a release. Updates are signed with the
  release key (`scripts/signing.py`, public half in `assets/update-key.pub`); Claude never creates, reads or uses
  the private key.
  filemar's own plugins (`plugins/`): `python scripts/plugins.py build [--install DIR] [ID ...]` packs them into
  `dist/plugins/`, `python scripts/plugins.py publish --codeberg --dry-run` (again: never without `--dry-run`).
  Linux builds need a C toolchain plus X11/Wayland dev headers (see `README.md`).
  Cargo profiles: `release` (thin LTO, all cores) for our own builds, tests and benchmarks; `dist` (fat LTO, one
  codegen unit, one core, much slower) only for public releases: `build.sh --dist` / `build.ps1 -Dist`, `release.sh`,
  `plugins.py build`; `deploy.*` refuses a `publish/` that was not built with it.
  Version lives in `[workspace.package]` and is changed by hand only – no script ever bumps it; the toolchain is pinned in `rust-toolchain.toml` (edition 2024).
- Benchmarks (criterion) live in `crates/filemar-core/benches/listing.rs`,
  `crates/filemar-platform/benches/enumerate.rs` and `crates/filemar-plugin-host/benches/nodes.rs` (nodes of
  plugins); a single one: `cargo bench -p filemar-core --bench listing`.
  `scripts/bench_compare.py` compares results against the baseline.
- **No benchmarks on the Windows VM** (and do not rely on numbers measured there): it is noisy and not
  representative. Benchmarks and performance numbers come from the user's real Windows and Linux hardware.
- Checking the app on Linux without touching the desktop: `scripts/headless.sh` runs filemar in a headless sway
  (own Wayland socket and D-Bus session – desktop portals such as the file dialog open in the headless sway –,
  copied config, single instance off; `FILEMAR_HEADLESS_BIN` picks another binary): `start`,
  `run`, `shot`, `key` (wtype), `click`/`move`/`pointer` (`tools/vpointer`, a standalone virtual-pointer helper), `stop`. Never launch it on the user's desktop.
- Release builds use `windows_subsystem = "windows"` (no console), so `eprintln!` output is invisible there.

## Architecture

- `crates/filemar-core`: pure logic, no UI, no platform code. `tests/loc_limit.rs` is registered as an integration
  test of this crate (`[[test]]` in its `Cargo.toml`) because a virtual workspace root cannot own tests; so is
  `tests/i18n_catalogs.rs` (catalogs agree with the source, German complete).
- `crates/filemar-i18n` (no dependencies): gettext catalogs (`po`), plural rules, the text extractor for `t` / `tf!` /
  `tn!` / `tr_mark!`, and the `filemar-i18n` tool (`update`, `check`, `status`, `new`). Core's build script uses it
  to check and embed `crates/filemar-core/i18n/*.po`; the plugin host reads plugin catalogs with it.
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
  GPUI's Windows build script needs the Windows SDK); `scripts/test.sh --cross` also checks its Windows tests (with
  clang-cl, llvm-lib and a stand-in `<malloc.h>` for the dev-dependency `alloca`).
- `crates/filemar-plugin-api` (public plugin API: C ABI in `abi`, Rust SDK; no dependencies) and
  `crates/filemar-plugin-host` (the `filemar-plugin-host` process that loads plugin libraries, plus filemar's side
  `client::PluginHost` with crash / hang recovery, `manifest`, the internal postcard IPC `protocol`), documented in
  `docs/plugins.md`. Changing the ABI means bumping `API_MINOR` (additions; plugins of older minors down to
  `API_MINOR_MIN` keep running unchanged) or `API_MAJOR`; changing the IPC messages means bumping
  `PROTOCOL_REVISION`. API design rules: one call per purpose (no two calls that do the same; one logic for real and
  plugin entries); one type per purpose (no field that counts only for some `kind`; a request fixes the type of its
  answer); an answer holds only what its request asked for; the general API knows nodes, node types and fields the
  plugin defines – nothing in it presumes files (files are a definition set the SDK ships); nothing in filemar touches
  the disk with the path of a node. `cargo test -p filemar-plugin-host` builds `tests/fault-plugin` (its own
  workspace) into `target/tmp`.
- `plugins/<name>/`: filemar's own plugins (`git`, `bluray`, `tags`, `dupes`, `disk-usage`, …), workspace members built as `cdylib` against the public
  API only, each with `plugin.toml` (its version and API version – raise `api` only when the plugin uses something new) and
  `i18n/de.po` (their German texts live there, not in core `i18n`). They ship inside filemar's packages
  (`publish/plugins/`, installed into the program's plugin folder, off until turned on – `install.sh
  --enable-plugins` / `install.ps1 -EnablePlugins` turns them on) and are also released as separate packages for
  updates (`docs/plugins.md`). Git support is only this plugin; filemar itself has no Git code.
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
  pointer, keys, rename, drag), `icons/` the icon/thumbnail/type-name cache (GPUI images, worker threads),
  `watch.rs` the folder watcher, `ops/` the process-wide background file operations (panel, conflicts, undo),
  `drop.rs` drag & drop (GPUI drags inside filemar, `ExternalPaths` from other apps, `Platform::start_file_drag`
  for drags out on Windows), `preview/` preview pane and quick look, `terminal/` embedded shells (custom element
  with a row cache; the emulator is core `terminal`, PTY/ConPTY `Platform::spawn_shell`), `dialogs/` properties,
  batch rename and the other dialogs, `prefs/` the settings window, `widgets/` shared controls (text
  field, menus, buttons, drop-down, slider, …, `pen.rs` line icons), `toolbar/` the command bar's buttons and
  glyphs, `commands/` the command registry (`Cmd` + table; `keymap.rs` = shortcuts in effect, user overrides from the
  settings – read shortcuts through it, never `Command::default_shortcut`; `key.rs` keys and shortcuts with GPUI's
  key names; the settings store shortcuts in GPUI's keystroke notation, "ctrl-shift-t"), `anim.rs` the interruptible ease-out animation, `network.rs` the
  network monitor, `update/` the self-update, `plugins/` the installed plugins, their host and contributions,
  installing / updating them (`docs/plugins.md`; Settings → Plugins is `prefs/plugins.rs`), `bench/` the self-test (`FILEMAR_BENCH`, incl. the 100 MB own-memory
  budget), `trace.rs` start/exit diagnostics (`FILEMAR_TRACE`), `allocator.rs` the global allocator (mimalloc, purge
  delay, own-memory figure, optional dhat heap profile), `theme/` palettes, metrics (all sizes/durations),
  monospace font. `machine.toml` (core `machine`) caches the UI font family; no migration code for any file format.
- UI texts go through core `i18n` (gettext catalogs, the US English text is the key): `t("US English text")`,
  `filemar_core::tf!("{} of {}", a, b)`, counts with `filemar_core::tn!("{} item", "{} items", n)` (never
  `if n == 1`), labels in tables with `tr_mark!("…")` (translated where shown with `t(label)`; the platform crate has
  its own `tr_mark!`). Languages are `crates/filemar-core/i18n/<code>.po`, built in (a new file is a new language,
  `cargo run -p filemar-i18n -- new <code> <name> "<plural forms>"`); dates and number marks come from them too.
  After adding texts run `cargo run -p filemar-i18n -- update` (rewrites `filemar.pot` and every `.po`), then give
  every new text its German in `de.po` – `cargo test` (`i18n_catalogs`) fails until both are done.
- GPUI: background threads never touch GPUI state – they send a message and wake a foreground task (`cx.spawn`);
  `window.request_animation_frame()` only while painting (from event handlers use `window.refresh()`); a plain-key
  shortcut never fires while a text field has the focus (`app/keyboard.rs` `typing`).
- Windows resources (icon, version info) are embedded by `crates/filemar/build.rs` via `winresource`
  from `assets/windows/`; Linux `.desktop` file and icon are in `assets/linux/`.

## Open work

`TODO.md` lists only open work: when something is done, delete its line (git keeps the history) instead of marking
it done. Work on what the user starts and stop when it is done.

## Hard rules

- **Max 600 lines per code file** (`.rs`, `.ps1`, `.sh`, `.py`, build scripts, …), counting every line including
  comments and blank lines. No exceptions. Split by responsibility into submodules before a file reaches the limit;
  aim for ≤ 400 lines. `tests/loc_limit.rs` enforces this – `cargo test` must pass.
- **English only** in the project: code, identifiers, types, comments, file and folder names, commit messages,
  log and error texts, UI texts. Other languages only as translation catalogs (`i18n/<code>.po`).
- The name is **filemar** (crates `filemar-*`, binary `filemar`, config folder `filemar`).
- Platform-specific code only in `crates/filemar-platform/src/{windows,linux}/` behind the `Platform` trait.
- **Performance is the top priority.** Meet the performance targets below. Never do I/O on the UI thread, no per-item
  heap allocations in hot paths, sort/filter on index vectors. Write code that is fast by design: few passes over the
  data, few allocations, read and write files/disk as rarely as possible (batch, cache, avoid repeated stat/open
  calls). The user runs the benchmarks on real hardware; a regression > 10 % there must be fixed. Features that cost
  performance are off by default (e.g. "Show thumbnails", "Shell follows folder", Windows previews in the preview
  pane); self-test checks turn them on first.
- UI functions are registered as commands in the command registry; menus, shortcuts and the command palette use it.
- UI/UX rules (Explorer-like look, Chrome/Firefox-style tabs, feedback, functional animation, dialogs, UX principles)
  live in the project skill `.claude/skills/filemar-ui/SKILL.md` – load it before any UI work.

## Performance targets

Requirements, not wishes. 100,000 files in one folder, local SSD, warm OS cache, release build:

| Operation | Target |
|---|---|
| First rows visible after opening the folder | **< 10 ms** |
| Complete listing (all 100k entries with size, dates, attributes) | **< 60 ms** Windows, **< 50 ms** Linux |
| Reopening a cached folder / switching tabs | **< 1 ms** |
| Sorting by any column | **< 15 ms** (names: < 10 ms) |
| Filter per keystroke | **< 5 ms** |
| Frame time while scrolling / selecting | **< 4 ms** |
| Applying watcher changes (e.g. 1,000 new files) | **< 5 ms**, selection and scroll position kept |
| Memory for the 100k listing | **< 20 MB** |
| App start to first usable window | **< 150 ms** |
| filemar's own memory (self-test, incl. the 100k root) | **≤ 100 MB** |

The listing streams (first batch after a few milliseconds, cached folders without touching the disk); cold caches and
network shares are measured separately and never block the UI. Measured with criterion (`scripts/bench.sh` /
`bench.ps1` against `benchmarks/baseline-<host>.json`) and the self-test (`FILEMAR_BENCH`).
