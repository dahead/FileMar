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
cargo run -p filemar-arch -- check            # architecture rules (crates/filemar-arch/rules.txt) against the baseline
cargo run -p filemar-arch -- baseline         # rewrite the baseline after findings went away (it never raises a count)
cargo run -p filemar-arch -- baseline --accept "<reason>"   # re-keyed findings only: refuses a rising total, logs the use
cargo run -p filemar-arch -- report           # sizes, spread impls, cycles, the largest types
cargo build --release -p filemar-timing && scripts/sandbox.sh -- target/release/filemar-timing run   # list timings
target/release/filemar-timing compare --before b1.tsv .. --after a1.tsv ..   # paired (ABBA); exit 1: > 5 % slower
# --total: against M7's start, 10 % (5 % for the target cases); cases under --floor (0.1 ms) never fail
# cross checks of the platform crate; CARGO_FEATURE_PURE=1 builds blake3 without its C code, which would need the
# other system's C compiler
# Linux code, from Windows (PowerShell):
$env:CARGO_FEATURE_PURE=1; cargo clippy --lib --target x86_64-unknown-linux-gnu -p filemar-platform
# Windows code, from Linux:
CARGO_FEATURE_PURE=1 cargo clippy --target x86_64-pc-windows-msvc -p filemar-platform --no-default-features
```

- There are no tests or benchmarks: they, the self-test and the scripts' test steps were removed on purpose.
  The gate before every commit is `scripts/gate.sh` (Linux): clippy on the workspace with `-D warnings`, the rustfmt
  check of every crate, `filemar-i18n -- check`, `filemar-arch -- check` and a build, stopping at the first failure;
  `scripts/gate.sh "<message>"` then commits what is staged and pushes to `origin` and `forgejo`, only when all
  passed. A finding the arch check reports as lowered goes out of the baseline in the same commit (`-- baseline`).
- Workspace lints (`[workspace.lints]`, every crate has `[lints] workspace = true`): `unreachable_pub`,
  `clippy::multiple_inherent_impl`, `partial_pub_fields`, `allow_attributes_without_reason`, `print_stderr`. Every
  `#[allow]`/`#[expect]` gives a `reason`; modules not migrated yet allow the others with
  `reason = "migrated in Mx"`, naming the migration step that removes the allow.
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
- Never launch filemar on the user's desktop. Every filemar binary, harness or timing run Claude starts on Linux
  goes through `scripts/sandbox.sh -- <command>`: HOME, the XDG folders, TMPDIR and `FILEMAR_CONFIG_DIR` in a temp
  folder, no display, no D-Bus, logging stubs first on PATH for every opener, browser, terminal, elevation, desktop
  database and network tool filemar starts by name (add a stub there when filemar learns to start a new one); it
  fails (exit 3) when the real `mimeapps.list`, autostart entries, desktop entries, GTK bookmarks or filemar settings
  changed. Performance numbers come only from the user's real Linux hardware, never from the Windows VM.
- Windows is built, debugged and tested on a Proxmox Windows VM (no GPU: GPUI runs on the WARP software adapter
  there). It is only for building, debugging and functional tests.

## Architecture

Crates under `crates/`:

- `filemar-fs`: the file system domain, pure logic, no UI, no `#[cfg(target_os)]`, no application model (settings,
  session). Its top-level modules are contexts, each a facade re-exporting its API over private children, in layer
  order: `ids`; `control`, `path`; `listing`; `search`, `usage`, `vfs`; `server`; `transfer`; `archive`, `compare`,
  `rename`. Platform differences come in as values/ports: `path::PathCase` (case-insensitive paths on Windows),
  `path::NameRules`, `listing::DirReader` (native enumeration), `vfs::Files`, `transfer::Trash`,
  `server::RemoteFs`. Background work takes a `control::Control` (cancel/pause checkpoints);
  cancellation is `Control` and `control::Cancelled` (in an `io::Error` as `Cancelled.into()`, found with
  `Cancelled::is`; partial counts say `Completion::Stopped`), never `ErrorKind::Interrupted`, which means EINTR.
  File operations (copy, move, delete, local and on servers) run on one engine, `transfer/file_ops/engine/`, over
  `vfs::Vfs` (`LocalFs` on the platform's `Files`, whose fast copy paths it calls when both sides are local;
  `server::RemoteVfs` on `RemoteFs`); `OpRequest` holds `path::ItemPath`s parsed once at `ops::start_transfer`.
  Folders are `listing::Listing` (names in string arenas, flat fixed-size items, no per-item allocation); sorting and
  filtering work on index vectors (`listing::sort_indices`, `listing::Filter`). `FileItem::name_key` is a precomputed
  natural-sort prefix key that must agree with `natural_cmp`. Also holds archives, compare (folders and files),
  search and saved searches, rename, disk usage, folder sizes, hashes, media details, server addresses and paths, the
  job queue rules. `path::Place`: a list's or tab's path with its kind parsed once, one setter per holder
  (`ListCore::set_folder`, `Tab::set_path`). The `Platform` trait takes `path::LocalPath`: `LocalPath::of` for
  outside input (typed, settings, session), `LocalPath::from_system` only where the system hands out the path.
- `filemar-core`: the application model over filemar-fs, no UI, no `#[cfg(target_os)]`: settings/session stores,
  navigation (favorites, history, recent folders), tags, folder colors, undo, jobs, cloud/rsync, shells and launching
  (`launch`), update; `Settings`/`Session` embed the scene preferences of filemar-scenes. No migration code for any
  file format.
- `filemar-scenes` (over filemar-fs only): the scene models of the special views, no UI: the 3D landscape (`scape`,
  with the `RootEntries` port the app implements), the timeline's skyline (`timeline`), metro, first person (`fps`),
  platformer (`plat`), space, calendar, library, and each view's saved preferences as plain records. Folder colors
  and tags come in from the app as data.
- `filemar-arch` (tool, `syn`): the architecture check; `rules.txt` holds the limits, crate edges, the app's layers,
  allowed statics and thread places, exceptions and clean areas; `baseline.txt` the findings that existed when it was
  written (`<kind> <key> <count>`).
- `filemar-timing` (tool, fs and scenes only): the timing harness of the list's hot paths and the views' table
  builds over synthetic in-memory listings (10k, 100k, 1M items); before and after a change run alternately, ABBA,
  and a case's change is the median of the pairs' ratios, since the laptop drifts by more than 5 % over minutes.
- `filemar-i18n` (no dependencies): the translation runtime every crate uses (`t`, `tf!`, `tn!`, `tr_mark!`,
  `Language`, plural rules); its `build.rs` checks and embeds the catalogs `crates/filemar-i18n/i18n/*.po`. The
  gettext model (`src/gettext/`, also included by `build.rs`) and the extractor (`src/tool/`) belong only to the
  `filemar-i18n` tool binary.
- `filemar-term` (`vtparse`, Unicode width and composition only): the VT/xterm emulator without UI (`Term`, its
  `Screen`, `Writer` and `Host`; keys and mouse to bytes).
- `filemar-platform`: the `Platform` trait (`filemar_platform::current()`): the services every area needs
  (`path_case`, `dir_reader`, `files`, …) and one accessor per area trait in `src/areas/` (`trash_bin()`,
  `icons()`, `launcher()`, `clipboard()`, `places()`, `network()`, `items()`, `system()`, `shells()`); optional
  features are `Option<&dyn …>` (`volumes()`, `previews()`, `launcher().elevation()`), never a flag plus an
  `Unsupported` default. UI-thread functions (drag, native menu, window chrome, preview host) are `WindowChrome`,
  reached only through `filemar_platform::ui_thread()`. Programs start through one `LaunchRequest`. `src/windows/`
  and `src/linux/` are the **only** places for OS-specific code; shared files next to them stay cfg-free. `local_socket` is the one socket
  between filemar processes; `temp::dir()` is the process's private temp folder – never write into the shared temp
  folder directly. Icons, thumbnails, clipboard and locations may block: call them from workers. Windows COM is
  single-threaded per thread (`util::ensure_com`). Linux dependencies are pure Rust.
- `filemar-remote`: SFTP (`russh`/`russh-sftp` on a two-thread tokio runtime) and FTP/FTPS (`suppaftp`, rustls)
  as fs `server::RemoteFs`; `hub()` is the process-wide pool (one connection per server, passwords in memory
  only). Server paths (`sftp://user@host:port/path`) travel as `PathBuf`s; a place's kind tells them apart, and
  local-only features take a `LocalPath`, which a server path never becomes.
- `filemar`: the GPUI binary.
  - `shared.rs` – the `Shared` GPUI global (settings, session, locations, shells, updater, network), private
    fields: read with `Shared::get(cx).settings()` / `.session()`, change with `Shared::change_settings(cx, |s| ..)`
    (or `change_settings_if` when the closure says whether anything changed) and `Shared::change_session`;
    `update_global::<Shared` only in `shared.rs`. Settings are written half a second after a change, once for a
    burst, by `persist.rs`'s saver threads (only the newest state is written); never on the UI thread.
  - `app/` – one window, `Root`: layout, bars, menus, palette, keyboard, dialog host. What a command does is
    `Root::run_command` in `app/commands.rs`; enabled/checked state is `app/command_state.rs`. GPUI renders `Root`
    every frame, so the bars are cached views (`app/parts.rs`) rebuilt only when `Root` is notified or the window
    refreshes; anything a bar shows about a list must be part of `FileList::chrome_stamp`.
  - `commands/` – the command registry (`Cmd` + table). Menus, shortcuts, palette and tooltips read from it; every
    UI function is a command there. Read shortcuts through `commands/keymap.rs` (user overrides), never
    `Command::default_shortcut`. Settings store shortcuts in GPUI notation (`"ctrl-shift-t"`).
  - `list/` – `FileList`, one entity per tab painted on one canvas (loader, navigation + folder cache, selection,
    `layout.rs` geometry, rename, drag, `look.rs` the tab's look and saved folder views via core `folder_view`,
    `scape/` 3D view, `timeline/` skyline view). It emits `ListEvent`s that `Root` subscribes to. Each view
    implements `view::ListView` on its state in `view_states::ViewStates`; every call into a view goes through
    `FileList::with_view`/`with_views`/`read_view`, which hand it a `ViewCx` (the mutable `core::ListCore` plus the
    read-only `list_info::ListInfo`) and run the `ListRequest`s it made afterwards. View code never gets the
    `FileList`; only the classic views' rows and metro's departures board are painted by the list itself.
    Item indices are fs `listing::ItemIx` (tables by item: `ItemVec`), rows stay `usize`. An index kept past
    the current call carries the `content::IndexStamp` it was made for: one item as an `ItemRef`, read through
    `ListCore::resolve`; a worker's batch or a table with one stamp, applied or read only if `ListCore::accepts`.
  - `tabs/` tabs, groups and split pairs with the animated tab bar; `window_list` the open windows'
    registry and the `Process` port (what a window asks of the process, implemented by `runner/`); `windows/`
    opening windows, the session's windows, the window side of lower services' callbacks;
    `runner/` single instance, tray, peers (other filemar processes), exit/restart; `ops/` background file
    operations, conflicts, undo and the per-drive job queue; `jobs/` the jobs tab (`::Jobs`); `terminal/` embedded
    shells (emulator in filemar-term, PTY/ConPTY via `Platform::spawn_shell`); `icons/` icon/thumbnail cache on workers;
    `widgets/` shared controls (`TextInput`, buttons, `menu::PopupMenu`, `Tooltip`, `focus::Control`); `theme/`
    palettes and `theme::metrics` (all sizes and durations); `anim.rs` the interruptible ease-out animation.
  - `nav/` the navigation bar (address breadcrumbs, folder picker, typed paths); `sidebar/` the navigation pane;
    `find/` search box, filter field and quick filter chips; `prefs/` the settings window (instant-apply pages);
    `dialogs/` modal dialogs; `preview/` preview pane and quick look; `shelf/` the session-wide shelf,
    `shelf_view/` the shelf as a window shows it; `sync/`
    rsync pairs; `update/` self-update.
  - Virtual tabs use `::` paths: `::Jobs`, `::Compare:<id>`, `::Tag:<name>`.
- Windows resources (icon, version info) are embedded by `crates/filemar/build.rs` from `assets/windows/`; the
  Linux `.desktop` file and icon are in `assets/linux/`.

## GPUI rules

- Background threads never touch GPUI state: they send a message and wake a foreground task (`cx.spawn`).
- Every app thread starts in `worker.rs`: one-off work through `worker::run` / `run_in` / `run_app` (a named
  thread, its result handed to a `done` on the UI thread as `Option<T>`, `None` when the thread could not start or
  died), `worker::spawn` (no result, a failure is told) or `worker::start` (the handle back); long-lived threads
  through `worker::service`; streams use the list's `Async` pump. Never block GPUI's background executor.
- Logging: `trace::log` (the app's one console write, also into the `FILEMAR_TRACE` log); no `eprintln!` elsewhere.
  The platform's diagnostics reach it through the `DiagnosticSink` installed at the start.
- Shared state lives in GPUI globals (`Shared`, `Keymap`, `Operations`, `Icons`). A process-wide `static` only
  where a worker thread or code before GPUI runs must reach it, or as a UI-thread-only cache read in paint code that
  has no context (written on the UI thread only); each is on the arch check's `static` allow list with its reason.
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
  so such a file is split by responsibility before it reaches the limit, aiming for ≤ 400.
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