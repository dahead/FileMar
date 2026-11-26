# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

filemar is a fast, lightweight file manager for **Windows and Linux** in Rust (edition 2024, toolchain pinned in
`rust-toolchain.toml`). The UI is **GPUI**, Zed's UI framework, as **maynard**: filemar's fork with Zed's full
history in its own repository (`ssh://git@codeberg.org/dahead/maynard.git`, pushed to `origin` (Codeberg) and
`forgejo` (local backup) after each commit), whose 23 crates `scripts/sync-maynard.sh [--maynard <dir>] [--rev <commit>]` copies
unchanged from a maynard commit into `3rdparty/GPUI/maynard/` (its own small workspace, excluded from filemar's,
used through path dependencies). GPUI changes are made and committed in maynard, then copied, never edited in the
copy. Every feature works on both systems.

## Git

- Remote `ssh://git@codeberg.org/dahead/FileMar.git` (Codeberg). filemar is developed on Windows and Linux; each
  system pulls the other's changes from there.
- Repo-local commit identity `user.email = dahead@mailbox.org`, unsigned (`commit.gpgsign=false`, repo-local).
- Commit every change and push to both `origin` and `forgejo` (a local backup on the user's Forgejo, where maynard
  lives too) right after each commit.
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
cargo run -p filemar-i18n -- new <code> <name> "<plural forms>"   # new language, copied from English, fuzzy
# cross checks of the platform crate
cargo clippy --lib --target x86_64-unknown-linux-gnu -p filemar-platform   # Linux code, from Windows
cargo clippy --target x86_64-pc-windows-msvc -p filemar-platform           # Windows code, from Linux
```

- There are no tests, benchmarks or self-test mode (all removed on 2026-11-20).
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
- Never launch filemar on the user's desktop. Performance numbers come only from the user's real Linux hardware,
  never from the Windows VM.
- Windows is built, debugged and tested on a Proxmox Windows VM (no GPU: GPUI runs on the WARP software adapter
  there). It is only for building, debugging and functional tests.

## Architecture

Crates under `crates/`:

- `filemar-core`: pure logic, no UI, no `#[cfg(target_os)]`. Platform differences come in as values/traits:
  `paths::PathCase` (case-insensitive paths on Windows), `naming::NameRules`, `dir_reader::DirReader` (native
  enumeration), `file_ops::Trash`. Background work takes a `control::Control` (cancel/pause checkpoints). Folders
  are `listing::Listing` (names in string arenas, flat fixed-size items, no per-item allocation); sorting and
  filtering work on index vectors (`listing::sort`, `listing::filter`). `FileItem::name_key` is a precomputed
  natural-sort prefix key that must agree with `natural_cmp`. Also holds the models of compare, archives, search,
  rename, tags, cloud/rsync, remote paths, the job queue rules, undo, the terminal emulator, the 3D landscape
  (`scape`), the timeline's skyline (`timeline`), settings/session stores and i18n. No migration code for any file
  format.
- `filemar-i18n` (no dependencies): gettext `.po` parsing, plural rules, the message id extractor and the
  `filemar-i18n` tool. Core's `build.rs` uses it to check and embed `crates/filemar-core/i18n/*.po`.
- `filemar-platform`: the `Platform` trait (`filemar_platform::current()`). `src/windows/` and `src/linux/` are the
  **only** places for OS-specific code; shared files next to them stay cfg-free. `local_socket` is the one socket
  between filemar processes; `temp::dir()` is the process's private temp folder – never write into the shared temp
  folder directly. Icons, thumbnails, clipboard and locations may block: call them from workers. Windows COM is
  single-threaded per thread (`util::ensure_com`). Linux dependencies are pure Rust.
- `filemar-remote`: SFTP (`russh`/`russh-sftp` on a two-thread tokio runtime) and FTP/FTPS (`suppaftp`, rustls)
  as core `remote::RemoteFs`; `hub()` is the process-wide pool (one connection per server, passwords in memory
  only). Server paths (`sftp://user@host:port/path`) travel as `PathBuf`s; core `remote::is_remote` tells them
  apart, and local-only features must check it.
- `filemar`: the GPUI binary.
  - `shared.rs` – the `Shared` GPUI global (settings, session, locations, shells, updater, network): read with
    `Shared::get(cx)`, change with `cx.update_global::<Shared, _>(..)` then `s.save_settings()`. `persist.rs`
    saves on background threads (only the newest state is written).
  - `app/` – one window, `Root`: layout, bars, menus, palette, keyboard, dialog host. What a command does is
    `Root::run_command` in `app/commands.rs`; enabled/checked state is `app/command_state.rs`. GPUI renders `Root`
    every frame, so the bars are cached views (`app/parts.rs`) rebuilt only when `Root` is notified or the window
    refreshes; anything a bar shows about a list must be part of `FileList::chrome_stamp`.
  - `commands/` – the command registry (`Cmd` + table). Menus, shortcuts, palette and tooltips read from it; every
    UI function is a command there. Read shortcuts through `keymap.rs` (user overrides), never
    `Command::default_shortcut`. Settings store shortcuts in GPUI notation (`"ctrl-shift-t"`).
  - `list/` – `FileList`, one entity per tab painted on one canvas (loader, navigation + folder cache, selection,
    `layout.rs` geometry, rename, drag, `look.rs` the tab's look and saved folder views via core `folder_view`,
    `scape/` 3D view, `timeline/` skyline view). It emits `ListEvent`s that `Root` subscribes to.
  - `tabs/` tabs, groups and split pairs with the animated tab bar; `windows/` open windows and session saving;
    `runner/` single instance, tray, peers (other filemar processes), exit/restart; `ops/` background file
    operations, conflicts, undo and the per-drive job queue; `jobs/` the jobs tab (`::Jobs`); `terminal/` embedded
    shells (emulator in core, PTY/ConPTY via `Platform::spawn_shell`); `icons/` icon/thumbnail cache on workers;
    `widgets/` shared controls (`TextInput`, buttons, `menu::PopupMenu`, `Tooltip`, `focus::Control`); `theme/`
    palettes and `theme::metrics` (all sizes and durations); `anim.rs` the interruptible ease-out animation.
  - Virtual tabs use `::` paths: `::Jobs`, `::Compare:<id>`, `::Tag:<name>`.
- Windows resources (icon, version info) are embedded by `crates/filemar/build.rs` from `assets/windows/`; the
  Linux `.desktop` file and icon are in `assets/linux/`.

## GPUI rules

- Background threads never touch GPUI state: they send a message and wake a foreground task (`cx.spawn`).
- Animations go through `anim::request_frame` (only while animating), looping indicators through `anim::looping`;
  never `window.request_animation_frame()` or GPUI's `with_animation` directly. "Reduce motion" jumps to the end.
  From event handlers use `window.refresh()`.
- A plain-key shortcut never fires while a text field has focus (`app/keyboard.rs` `typing`).
- Focusable controls are `widgets::focus::Control`s; modal dialogs use `focus::dialog_keys` (Tab stays inside);
  controls in the main window's bars are `.passive()` so a click does not take the list's focus.
- Colors from `theme::palette(..)`, sizes/durations only from `theme::metrics` – no magic numbers in widgets.

## UI texts (i18n)

Code holds only message ids – `area.name`, lowercase with dots (`cmd.copy_path`; `common.` for shared texts) –
never the text; every text, English included, lives in `crates/filemar-core/i18n/<code>.po`. Use
`t("id")`, `filemar_core::tf!("id", a, b)` (`{}` placeholders, filled in order, exactly as many as in English),
`filemar_core::tn!("id", n)` for counts (never `if n == 1`), `tr_mark!("id")` for labels in tables (the platform
crate has its own). After adding ids: `cargo run -p filemar-i18n -- update`, then give each new id its text in
`en.po` (fallback) and `de.po`.

## Hard rules

- **Max 600 lines (LOC) per code file** (`.rs`, `.sh`, `.ps1`, `.py`, build scripts, every line counted) for the
  code the user and Claude write for filemar – not for other repositories or third-party code such as `3rdparty/` –
  so such a file is split by responsibility before it reaches the limit, aiming for ≤ 400.
- **US English only** in code, identifiers, comments, file names, commit messages, logs and UI texts; other
  languages only in `.po` catalogs.
- The name is **filemar** everywhere (crates `filemar-*`, binary, config folder).
- Platform-specific code only in `crates/filemar-platform/src/{windows,linux}/` behind `Platform`.
- **Performance first.** Targets (100k files, release build): first rows < 10 ms, cached folder or tab switch
  < 1 ms, sort < 15 ms, filter per keystroke < 5 ms, frames < 4 ms, watcher batch of 1,000 changes < 5 ms, start to usable window < 150 ms. No I/O on
  the UI thread, no per-item heap allocation in hot paths, sort/filter on index vectors, few passes over the data,
  batch and cache disk access.
- **Order, not removal**: features are put in order, never removed without the user's approval. Every function is
  reachable via menu bar, context menu (where it concerns an item or folder), shortcut and command palette; the
  menu bar's menus and the context menus leave out what cannot run right now (`widgets::menu::prune` in
  `Root::open_menu` and `menu_entries`, with `MenuEntry::note` for lines that only inform), while toolbars gray it
  out.
- UI/UX work follows the project skill `filemar-ui` (Explorer-like look, Chrome/Firefox-style tabs, functional
  animation only, Fluent 2 dialogs); the SessionStart hook loads it.

## Remember

Each thing to remember is one sentence here, never a Claude memory file and never a reference to another file.

- The version in `[workspace.package]` (now 0.1.12) stays as it is until the user asks for a new one.
- The build number in Settings → About is the commit count plus the short hash (`crates/filemar/build.rs`, from git
  or `FILEMAR_BUILD`), so it rises with every commit and needs no manual bump.
- The startup trace marks (`main.rs`: "shared state ready", "updater started", "system accent read", "window
  services ready", "windows opened"; `Root::new`: "first window and renderer created"; `open_window`: "first window
  built"; `list/receive.rs`: "first rows received", "first folder read"; `trace.rs`: `mark_once`, `traced` and the
  `on_next_frame` "first frame on screen" in `first_frame`) are commented out and get switched on again only for a
  startup measurement, then commented out again.
- Private information of the user (hosts, addresses, logins, paths on their machines) never goes into the repository
  but into the gitignored `CLAUDE.local.md`, while the user's email address in the repository is fine.
- maynard's changes so far (2026-11-20, first frame on screen from ~106 ms to ~63 ms and 52 MB less memory on the
  user's Linux machine) are a Vulkan-only start of `gpui_wgpu` (OpenGL only as fallback) and SPIR-V that
  `gpui_wgpu/build.rs` compiles from the WGSL shaders and Vulkan loads directly (`PASSTHROUGH_SHADERS`), which holds
  only while every bind group layout in `wgpu_renderer.rs` keeps its bindings 0..n without gaps.
- On Windows (2026-11-20, measured on the VM with its display awake, so only as a breakdown) the first present went from
  ~266 ms to ~220 ms through `gpui_windows` loading the system fonts on a worker and taking them at the first font
  selection, creating the drag image helper on first use and painting without waiting for the vsync thread, plus filemar
  creating the tray icon after the first frame and delay-loading 15 system DLLs (`crates/filemar/build.rs`), while what
  is left is mostly Windows' own work showing and focusing the first window (~40 ms in `SetWindowPlacement`, most of it
  `WM_ACTIVATE` setting up input methods), ~15 ms of DLL loading before `main` and WARP rendering.
- The user decided against two further Windows startup ideas: showing the first window without activating it (and
  activating it after the first frame), and creating it maximized instead of placing it with `SetWindowPlacement`.
- Todo: when a `.sha256` or `.md5` file whose name matches another file (`foo.iso.sha256` for `foo.iso`) is in the
  folder, the context menu and the File menu offer to verify that file against it, and without such a file they
  offer to compute its hash instead.
- The shelf (core `shelf`, `crate::shelf`, `app/shelf.rs`) collects files from several folders for one copy or move,
  is one per process saved in the session, opens at the user's choice of 2026-11-23 as a flyout from its command bar
  button with a count (a drop zone slides in while files are dragged) or is pinned below the preview pane in the
  right column (`app/side_column.rs`), and empties after a copy as after a move.
- Saved searches (core `saved_search`, `list/saved_view.rs`, `app/saved_searches.rs`, dialog
  `dialogs/saved_search.rs`) are a folder plus criteria of their own (name, file types, content, kind, size,
  date modified, also relative like the last 7 days) checked while walking, open as the virtual tab
  `::Search:<name>` that searches live again whenever it is shown or refreshed, while the quick filters and the
  search box only filter the results there; the user chose on 2026-11-26 a navigation pane section, the Go menu and
  the palette, the folder as the one needed field with the folder's name (`-1`, `-2` …) as the default name, editing
  through the dialog, undo for deleting and editing, and no saved view look.
- Todo: the Properties dialog, which already changes the mode bits of one item (Linux, SFTP), also changes them for
  several items (a dash where only some have a bit) and optionally for a folder's whole contents as a job, offers
  read-only and hidden as check boxes through core `file_ops::set_attributes` (undoable), and changes the group and
  the owner (Linux, SFTP; the owner needs root through pkexec).
- The user decided against a global indexed instant search over all drives (like Everything or plocate) for good.
- The user rejected a saved scan database for the FSN view (commit 48cce9a, reverted) as old-fashioned: filemar scans
  and searches live, without saved scan or index files.
- Todo: files that belong together are shown as one stack entry with a count that unfolds into its files, such as the
  same stem with different extensions (`photo.raw`, `photo.jpg`, `photo.xmp`, a video with its subtitles) and
  versions of one name (`report_v1`, `report_final`, `report_final2`, the newest in front).
- Todo: folders that unfold in place in the views, simple in the details view as a tree with an expander per folder
  row, while for every other view it still has to be worked out whether and how (icons, tiles, the data views).
- Todo: the new views (3D landscape, FSN, timeline, metro map, FPS, platformer, icicle, treemap, sunburst, calendar
  heatmap, library) follow the theme (light, dark, named themes, accent through `theme::palette`) as far as their
  look allows.
- Todo (user, 2026-11-26): the special views' key settings (FPS and platformer key sections, now on the View
  settings page) move to the Keyboard shortcuts page.
- Todo (user, 2026-11-26): the Theme submenu leaves the View menu, the theme is chosen in the settings only (with the
  user's approval as an exception to "every function in the menu bar").
- Bug (user, 2026-11-26): Edit → Show file operations is always in the menu but shows nothing while the window has
  no file operation, so it has to be left out of the menu (`widgets::menu::prune`) whenever there is nothing to show.
- Todo (user, 2026-11-26): the View settings page lists the general view settings, sorting, columns and then "Dates
  and times", and the special views (3D landscape, FSN, timeline, FPS, platformer …) come last, set apart by a
  separator or another heading color, or on a settings page of their own.
- Bug (user, 2026-11-26): the navigation pane's Saved searches section stays hidden while there is no saved search
  (`Sidebar::push_section` drops empty sections), so its header menu with "New saved search" cannot be reached and
  the user finds no saved searches anywhere besides Go → New saved search; it has to be visible while empty, with a
  way to create one.
- A tab keeps its look (view, zoom, sort, grouping, columns) while it browses, even on a double click into a folder,
  and only a folder whose look the user saved with the save button left of the favorite star opens with its own (the
  old automatic per-folder remembering is gone at the user's wish).
- Timeline folders are drawn as folder silhouettes (body plus tab) in Explorer's folder yellow or the user's folder
  color, so they stand apart from the files' plain blocks.
- The timeline view (`ViewMode::Timeline`, core `timeline::skyline`, `list/timeline/`) is a skyline under a clear
  starry sky (no fog) from deep night over the oldest towers to dawn over the newest, on a plain ground holding the
  axis labels (darker under weekend days and night hours), horizontal or vertical, one tower per date with items
  and no gaps, one muted segment per item tinted by class and as tall as the logarithm of its size (a folder: of its
  entry count), a tower cut at the reference height fading into the sky, a tooltip per segment and a double click
  into the folder's own timeline; it has no on-screen unit switch (the user wants no controls breaking the
  immersion) but scales itself, the unit and the pitch fitted to the folder and the plain wheel zooming through the
  units around the pointer (Shift+wheel scrolls), and at the user's wish the units have no menu or palette
  commands either.
- The user rejected the timeline's water reflection, its ripple animation and break marks on single segments as
  useless, and wants segment heights to show the files' sizes.
- The timeline is the one exception to functional-only animation: its transitions (time travel with flash, light
  streaks and towers growing from the horizon; hover glow) may be decorative, but never run while idle and are left
  out with reduced motion, and at the user's wish no lightning bolt strikes when a folder opens.
- The user wants no fan, cover-flow or other Apple-style stack look in the timeline.
- The user rejected the continuous zoomable timeline axis (per-region clusters, gap markers, overview strip, commit
  c0d1d37) as ugly, so it was reverted to the first time lane version.
- The 3D FPS view (`ViewMode::Fps`, core `fps`, `list/fps/`) follows the user's spec with their choices of
  2026-11-22: its tagger only toggles the selection (never trashes), it has no sound for now (an audio stack would
  need native platform code, as the Linux dependencies stay pure Rust), and mouse look uses maynard's pointer lock
  (`Window::lock_pointer`, `PointerMotionEvent`) with drag-to-look where the system cannot capture the pointer.
- The FPS view's rooms (core `fps::layout`, heights per cell drawn by `list/fps/world.rs`) step down from a landing
  through a hall with the files on terraces in zones by kind beside an aisle to a gallery of subfolder doors, so
  deeper folders lie lower, and at the user's choice of 2026-11-22 the left button fires one of four weapons switched
  with the wheel or 1–4 (hand, selector, beam gun, grabber; no color-tag weapon) with the second task on
  Shift/Ctrl/Alt, while the right button stays the context menu.
- maynard also has `Window::paint_image_pixelated` (nearest-neighbor sampling via the polychrome sprite's
  `pixelated` flag in the WGSL and HLSL shaders), which the FPS view uses for its small CPU-rendered world image.
- maynard also has `Window::with_rotated_text` (glyphs turned on the GPU through the mono sprites' transformation,
  without subpixel antialiasing), which the library view uses through `Painter::line_up` for names on book spines.
- The platformer view follows the user's spec of 2026-11-23: subfolders are houses on a terrace behind the files
  (↑ enters a house, E opens a file, one highlighted target), files stand on pedestals as high as their fixed size
  class (below 100 KB, 1 MB, 10 MB, 1 GB, more) with one-tile steps between, related files form stacks (core
  `stack`), a bell that only a jump straight up from the file's own pedestal rings toggles its selection (core
  `plat::reach` checks every level in debug builds), themes follow the folder's kind with hysteresis, nothing harms
  the player, and all art is original (no question-mark blocks, coins on hit or pipes).
- Throwing away in the platformer view only ever moves files to the system trash (undoable), asks above 50 files or
  1 GB counted recursively, and where the trash cannot take them it deletes nothing and points to the classic view;
  the user declined unit tests for its reachability check on 2026-11-23.
- Clippy cross checks of the platform crate for Windows from Linux need `CARGO_FEATURE_PURE=1`, so blake3 builds
  without a C compiler for that target.
