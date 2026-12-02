# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

filemar is a fast, lightweight file manager for **Windows and Linux** in Rust (edition 2024, toolchain pinned in
`rust-toolchain.toml`). The UI is **GPUI**, Zed's UI framework, as **maynard**: filemar's fork with Zed's full
history in its own repository (`ssh://git@codeberg.org/dahead/maynard.git`, pushed to `origin` (Codeberg) and
`forgejo` (local backup) after each commit), whose crates `scripts/sync-maynard.sh [--maynard <dir>]
[--rev <commit>]` copies unchanged from a maynard commit into `3rdparty/GPUI/maynard/` (its own small workspace,
excluded from filemar's, used through path dependencies). GPUI changes are made and committed in maynard, then
copied, never edited in the copy. Every feature works on both systems.

## Git

- Remote `ssh://git@codeberg.org/dahead/FileMar.git` (Codeberg). filemar is developed on Windows and Linux; each
  system pulls the other's changes from there.
- Repo-local commit identity `user.email = dahead@mailbox.org`, unsigned (`commit.gpgsign=false`, repo-local).
- Commit every code change and push to both `origin` and `forgejo` (a local backup on the user's Forgejo, where
  maynard lives too) right after each commit.
- Line endings are LF (`.gitattributes`), so the scripts work on Linux.

## Commands

Repository root; on Windows use **PowerShell**, not Git Bash (its `/usr/bin/link` shadows MSVC's `link.exe`).

```sh
cargo build                                   # debug build (keeps a console for eprintln! on Windows)
cargo run --release                           # release build (no console window on Windows)
cargo clippy --workspace --all-targets        # --workspace: without it only filemar and its dependencies
cargo fmt                                     # rustfmt.toml: max_width 120; never --all (it takes 3rdparty/)
cargo run -p filemar-i18n -- update           # extract new message ids into filemar.pot and every .po
cargo run -p filemar-i18n -- status           # how many ids each language has translated
cargo run -p filemar-i18n -- check            # fails on an id without English text; warns: unused ids, no German text
cargo run -p filemar-i18n -- new <code> <name> "<plural forms>"   # new language, copied from English, fuzzy
# cross checks of the platform crate; CARGO_FEATURE_PURE=1 builds blake3 without its C code, which would need the
# other system's C compiler
# Linux code, from Windows (PowerShell):
$env:CARGO_FEATURE_PURE=1; cargo clippy --lib --target x86_64-unknown-linux-gnu -p filemar-platform
# Windows code, from Linux:
CARGO_FEATURE_PURE=1 cargo clippy --target x86_64-pc-windows-msvc -p filemar-platform --no-default-features
```

- There are no tests or benchmarks: they, the self-test and the scripts' test steps were removed on purpose.
- Before every commit: `cargo fmt`, `cargo clippy --workspace --all-targets` without warnings,
  `cargo run -p filemar-i18n -- check` and `cargo build`; then commit and push to `origin` and `forgejo`.
- Workspace lints (`[workspace.lints]`, every crate has `[lints] workspace = true`): `unreachable_pub`.
- The first build compiles GPUI (minutes, several GB in `target/`). `filemar` (GPUI's build script needs the
  Windows SDK) and `filemar-remote` (`ring` needs the Windows C toolchain) cannot be checked for Windows from Linux.
  Feature `mimalloc` (default) needs a C compiler; turn it off for cross checks.
- Linux builds need a C toolchain and X11/Wayland headers (Debian/Ubuntu:
  `build-essential pkg-config libx11-dev libxkbcommon-dev libwayland-dev`). Windows needs MSVC ("Desktop
  development with C++").
- `default-members = ["crates/filemar"]`: `cargo build` / `cargo run` without `-p` mean the app, never the
  `filemar-i18n` tool.
- Every folder under `crates/` must have a `Cargo.toml` (`members = ["crates/*"]`), otherwise every cargo command
  fails.
- Profiles: debug compiles filemar's crates at `opt-level = 1`, dependencies at 3. `release` = thin LTO (own builds);
  `dist` = fat LTO, one codegen unit, only for public releases. `panic = "unwind"` on purpose: a panicking
  icon/thumbnail decoder is caught on its worker thread.
- Release scripts: `scripts/build.sh [--dist [--minor|--no-bump]]` (`build.ps1 -Dist [-Minor|-NoBump]`) builds into
  `publish/`; only `--dist` bumps the patch version in `[workspace.package]` and puts it back if the build fails.
  `scripts/deploy.sh [--build] --notes ".." [--appimage] [--deb]` (`deploy.ps1`) packages a `dist` build into
  `dist/` with the update manifest; `scripts/release.sh [<tag>] [--tag]` makes program + source ZIPs from a commit.
  `python scripts/publish.py --codeberg|--share <dir>` signs and uploads: Claude may run it only with `--dry-run`,
  never publishes, and never creates, reads or uses the private release key (public half: `assets/update-key.pub`,
  compiled in by core `update::signature`).
- Environment: `FILEMAR_CONFIG_DIR` overrides the config folder (`~/.config/filemar`, `%APPDATA%\filemar`),
  `FILEMAR_TRACE=<file>` writes start/exit and timing diagnostics.
- Never launch filemar on the user's desktop; Claude may start it in a separate sway session (headless or nested)
  with its own config folder, for functional checks and for measurements.
- The Linux machine Claude works on is the user's real hardware: Claude measures performance there itself (release
  build, `~/filemar-bench`), in such a sway session rendering on the GPU (headless with `WLR_RENDERER=gles2`, or
  nested). Numbers from the pixman software renderer or from the Windows VM do not count.
- Windows is built, debugged and tested on a Proxmox Windows VM (no GPU: GPUI runs on the WARP software adapter
  there). It is only for building, debugging and functional tests.

## Architecture

The full design is `docs/architecture.md`, open work `docs/todo.md`. In short:

- Crates (dependencies point down): `filemar-i18n` (translation runtime and the `.po` catalogs; no deps) ←
  `filemar-fs` (file system domain: places, listings, Vfs, transfers, archives, compare, search, servers; defines the
  file system and server ports; no UI, no `#[cfg(target_os)]`) ← `filemar-scenes` (the special views' scene models)
  ← `filemar-core` (application model: settings, session, navigation, tags, undo, jobs, launching, update) ←
  `filemar-platform` (the `Platform` trait and the Linux/Windows adapters, the only OS-specific code) and
  `filemar-remote` (SFTP/FTP as fs's `RemoteFs`); `filemar-ui-base` (anim, theme core, keys, format, worker, trace,
  notice, geom, text: the UI base below every widget and view) builds on platform; `filemar-term` (VT emulator)
  stands alone; `filemar` (the GPUI binary) uses them all. A port lives in the crate that calls it.
- The app's modules are layered (base → controls → services → features → `app` window → `windows`/`runner`
  process); a module uses only layers below it.
- A window is `Root` (`app/`): it only composes, renders and routes. It holds aggregates (`Workspace`, `Bars`,
  `SidePanes`, `Transfers`, `Actions`, `Navigator`, `DialogHost`, `WindowLink`) of plain-struct parts. Every call into
  a part (command, key, event, worker result, widget handler) goes through `Root::with_part(<module>::at, …)`, which
  hands it a `WinCx` (window, context, read-only `WinRead`, a queue of `WindowRequest`s) and runs the requests after
  it returns. Each command has an owner (`commands::Owner`, a column of the command table) whose `CommandTarget`
  runs it and says its enabled/checked state.
- A tab's list is `FileList` (`list/`) over `ListCore` and its parts; each view implements `view::ListView` and is
  called only through `FileList::with_view` / `read_view` with a `ViewCx` (the core plus read-only `ListInfo`), its
  `ListRequest`s run afterwards. Item indices kept past a call carry their `IndexStamp` (`ItemRef`).
- Conventions: settings through `Shared::get(cx).settings()` / `Shared::change_settings(cx, |s| ..)`, written off
  the UI thread by `persist.rs`; shortcuts read through `commands/keymap.rs` (user overrides); anything a bar shows
  about a list is part of `FileList::chrome_stamp`; cancellation is `filemar_fs::control::Control` / `Cancelled`, never
  `ErrorKind::Interrupted`; outside paths become `LocalPath::of`, `LocalPath::from_system` only for paths the system
  hands out; virtual tabs use `::` paths (`::Jobs`, `::Compare:<id>`, `::Tag:<name>`); Windows resources come from
  `assets/windows/` (`crates/filemar/build.rs`), the Linux desktop file and icon from `assets/linux/`.

## GPUI rules

- Background threads never touch GPUI state: they send a message and wake a foreground task (`cx.spawn`).
- Every app thread starts in `worker` (`filemar-ui-base`): one-off work through `worker::run` / `run_in` / `run_app` (a named
  thread, its result handed to a `done` on the UI thread as `Option<T>`, `None` when the thread could not start or
  died), `worker::spawn` (no result, a failure is told) or `worker::start` (the handle back); long-lived threads
  through `worker::service`; streams use the list's `Async` pump. Never block GPUI's background executor.
- Logging: `trace::log` (the app's one console write, also into the `FILEMAR_TRACE` log); no `eprintln!` elsewhere.
  The platform's diagnostics reach it through the `DiagnosticSink` installed at the start.
- Shared state lives in GPUI globals (`Shared`, `Keymap`, `Operations`, `Icons`). A process-wide `static` only
  where a worker thread or code before GPUI runs must reach it, or as a UI-thread-only cache read in paint code that
  has no context (written on the UI thread only); each with a comment giving its reason.
- The platform only through `filemar_platform::current()`; no fields or parameters carry it in the app crate.
- Keys are matched as `keys::Key` (`Key::of(keystroke)`), never by GPUI's key strings.
- Animations go through `anim::request_frame` (only while animating), looping indicators through `anim::looping`;
  never `window.request_animation_frame()` or GPUI's `with_animation` directly. "Reduce motion" jumps to the end.
  From event handlers use `window.refresh()`.
- A plain-key shortcut never fires while a text field has focus (`app/keyboard.rs` `typing`).
- Focusable controls are `widgets::focus::Control`s; modal dialogs use `focus::dialog_keys` (Tab stays inside);
  controls in the main window's bars are `.passive()` so a click does not take the list's focus.
- Colors from `theme::palette(..)`, sizes/durations only from `theme::metrics` – no magic numbers in widgets.

## UI texts (i18n)

Code holds only message ids – `area.name`, lowercase with dots (`cmd.copy_path`; `common.` for shared texts) –
never the text; every text, English included, lives in `crates/filemar-i18n/i18n/<code>.po`. Use
`filemar_i18n::t("id")`, `filemar_i18n::tf!("id", a, b)` (`{}` placeholders, filled in order, exactly as many as in
English), `filemar_i18n::tn!("id", n)` for counts (never `if n == 1`), `filemar_i18n::tr_mark!("id")` for labels in
tables. After adding ids: `cargo run -p filemar-i18n -- update`, then give each new id its text in
`en.po` (fallback) and `de.po`; `cargo run -p filemar-i18n -- check` fails while an id has no English text.

## Hard rules

- **Max 600 lines (LOC) per code file** (`.rs`, `.sh`, `.ps1`, `.py`, build scripts, every line counted) for the
  code the user and Claude write for filemar – not for other repositories or third-party code such as `3rdparty/` –
  so such a file is split by responsibility before it reaches the limit.
- **US English only** in code, identifiers, comments, file names, commit messages, logs and UI texts; other
  languages only in `.po` catalogs.
- The name is **filemar** everywhere (crates `filemar-*`, binary, config folder).
- Platform-specific code only in `crates/filemar-platform/src/{windows,linux}/` behind `Platform`.
- **Performance first.** Targets (100k files, release build): first rows < 10 ms, cached folder or tab switch
  < 1 ms, sort < 15 ms, filter per keystroke < 5 ms, frames < 4 ms, watcher batch of 1,000 changes < 5 ms, start
  to usable window < 150 ms. No I/O on the UI thread, no per-item heap allocation in hot paths, sort/filter on
  index vectors, few passes over the data, batch and cache disk access.
- UI/UX work follows the project skill `filemar-ui` (Explorer-like look, Chrome/Firefox-style tabs, functional
  animation only, Fluent 2 dialogs); the SessionStart hook loads it.