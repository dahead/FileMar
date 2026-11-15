# filemar – Plan

filemar is a fast, lightweight file manager written in Rust for **Windows and Linux**. Its feature set is modeled on
FileMan 0.17 (`..\fileman`, C#/WPF, ~17,700 lines), used as a functional reference only: **no compatibility** with
FileMan (settings, update channel, command line, names) is required or intended.

**Scope: every feature in [`docs/fileman-features.md`](docs/fileman-features.md)** (FileMan's feature list, FileMan
0.22, copied into this repo) is implemented in filemar, on Windows and Linux. The phases below assign them; features
newer than this plan go into the phase whose area they belong to.

## Status

Phases 0–21 are done (Linux checked, mostly headless); their descriptions were removed from this plan once done.
Current phase: **22 – Fixes and features from the plugin-API state, without the plugin API** (in progress since
2026-11-15).

Still open from phases 0–21:
- Windows: filemar has not been built on Windows since the GPUI port (phase 17); the Windows memory numbers are
  missing. The Windows-only parts of phases 3–21 build and pass clippy but were never run by hand (among them DWM
  border, virtual file drops, restart after a Windows restart, `.lnk` targets, `NotifyAddrChange`, Recycle Bin
  folder, eject, symbolic links, drive watch, Explorer pins, `ChangeTime`, signature, version, ACL and network
  dialogs, shares, shell thumbnails, ConPTY terminals, WinHTTP / ZIP updates).
- Linux by hand: clipboard with GNOME / KDE, tray, mouse interaction with tabs, drags with Nautilus / Dolphin on
  Hyprland, eject / mount with a real removable drive, connect to server with a working login, network drives in
  This PC, AppImage and .deb packages, the Codeberg upload; the user's visual check of the UI.
- Known gaps: no drag out on X11 (GPUI's X11 backend has no drag source); no drag image under the pointer while the
  system carries a tab drag on Wayland; external changes in searched subfolders are not followed (only filemar's own
  operations are).

## 0. Project rules (apply to the whole project, now and in the future)

1. **600-line limit per code file.** Every source file (`.rs`, `.ps1`, `.sh`, `.py`, build scripts, …) has at most
   600 lines, counting all lines (code, comments, blank lines). No exceptions – split large modules into
   submodules (`foo/mod.rs` + `foo/bar.rs`), large tables into several files. Enforced by `tests/loc_limit.rs`
   (`cargo test` fails on violations) and by the build scripts. Target size for new files: ≤ 400 lines.
2. **US English only**: code, identifiers, types, comments, file and folder names, commit messages, logs, error texts
   and UI texts. Other languages exist only as translation tables.
3. The name is **filemar** everywhere: crate, binary (`filemar.exe` / `filemar`), config folder, window title.
4. Platform-specific code lives only in `platform/windows/` and `platform/linux/` behind a common trait; the rest of the
   code base has no `#[cfg(target_os)]`.

These rules are also recorded in `CLAUDE.md`.

---

## 1. Key decisions

### 1.1 GUI toolkit: GPUI

The UI is built with **GPUI**, Zed's UI framework (since 2026-11-08; it replaced the first egui UI). `gpui` and
`gpui_platform` (the Linux and Windows backends) are pinned to one Zed commit in the workspace `Cargo.toml`, like the
user's Widow project: GPUI has no stable API and `gpui_platform` is not published on crates.io, so moving the pin means
the same `rev` on both and fixing what `cargo check` reports.

- Rendering: GPUI draws with the GPU (Vulkan / Blade on Linux, DirectX 11 on Windows). It has no CPU renderer; without
  a GPU it runs on the system's software adapter (WARP on Windows, llvmpipe on Linux).
- The file list of a tab is one entity painted on one GPUI canvas; the terminal is a custom element with a row cache.
- Background threads never touch GPUI state: they send a message and wake a foreground task.

### 1.2 What changes compared to FileMan because of Linux

| FileMan feature | filemar |
|---|---|
| Embedded conhost windows (HWND reparenting) | real terminal emulator in the app (own emulator on `vtparse`, ConPTY on Windows, PTY on Linux); shells: pwsh/powershell/cmd or `$SHELL`/bash/zsh/fish |
| `CopyFileEx` file operations | own chunked copy loop (cross-platform, pause/cancel between chunks), timestamps via `filetime` |
| `FileSystemWatcher` | `notify` crate |
| Recycle bin via `SHFileOperation` | `trash` crate (Windows recycle bin, freedesktop trash) |
| Shell icons / thumbnails | Windows: `SHGetFileInfo` / `IShellItemImageFactory`; Linux: freedesktop icon theme + thumbnail cache; fallback: own thumbnails via `image` |
| Full Windows context menu (`IContextMenu`) | Windows only, "Show more options" (native popup on the window handle) |
| Windows preview handlers (Office, PDF, mail) | Windows only, later and optional; own previews (text, image, Markdown, JSON) on both platforms |
| OneDrive/SharePoint sidebar, Explorer integration, network share list, run as admin | Windows only (behind the platform trait); Linux: XDG user dirs, GTK bookmarks, mounts |
| Single instance via mutex + named pipe | `interprocess` local socket (named pipe / Unix socket) |
| Tray icon | Windows: own `Shell_NotifyIconW` on a tray thread; Linux: StatusNotifierItem via `ksni` (GNOME needs the AppIndicator extension) |
| DWM caption colors | own drawn title bar on both platforms |

Deliberate differences from FileMan's behavior (not caused by Linux; `docs/fileman-features.md` stays FileMan's
text):

| FileMan | filemar | Why |
|---|---|---|
| Zoom (Ctrl+wheel, Ctrl+Plus/Minus) cycles the views List – Details – Tiles – medium – large icons | Zoom changes the icon size of the current view (details/list 16–96 px, tiles up to 256, medium up to 128, large up to 512 px); the view is chosen in View | the user's decision (2026-11-07): zooming should not switch the layout |
| Settings page "System" | its contents are on the other pages (Replace Explorer and autostart under General, export/import under About filemar) | fewer pages, each setting where it is looked for |
| Sidebar sections Pinned, Favorites, Quick access, OneDrive, This PC | the same, plus Bookmarks (GTK bookmarks, Linux) and Network (mounts and network drives) | Linux has both kinds of locations |

### 1.3 Crates

| Crate | Use |
|---|---|
| `gpui`, `gpui_platform` (git, pinned Zed commit) | UI, windows, rendering |
| `vtparse`, `unicode-width`, `unicode-segmentation` | embedded terminals (own emulator) |
| `mimalloc` | global allocator (own-memory figure, purge delay) |
| `serde`, `toml`, `serde_json` | settings (`settings.toml`), session (`session.json`) |
| `directories` | config/cache paths (`%APPDATA%\filemar`, `~/.config/filemar`) |
| `notify` | folder watching |
| `trash`, `filetime` | recycle bin / trash incl. restore, timestamps |
| `zip`, `regex`, `sha2`, `rayon`, `memchr`, `image` | ZIP, rename/filter, hashes, parallel search, thumbnails |
| `interprocess` | single instance |
| `ksni` (Linux only), `drag` | tray icon, dragging files out of the app |
| `flate2` | `.tar.gz` update packages (downloads go through the OS: WinHTTP on Windows, `curl`/`wget` on Linux – no TLS stack with C code) |
| `windows` (Windows only) | shell icons, context menu, clipboard file lists, known folders, OneDrive |
| `freedesktop-icons`, `resvg`, `md-5`, `rustix` (Linux only) | icon theme (PNG/SVG), thumbnail cache names, `getdents64`/`statx` |
| `wl-clipboard-rs`, `x11rb` (Linux only) | clipboard file lists (Wayland data-control, X11/XWayland) |

---

### 1.4 Performance is the top priority

filemar must feel instant. Performance targets are requirements, not wishes – every phase measures them and a
regression blocks the release.

**Targets** (100,000 files in one folder, local SSD, warm OS cache, release build):

| Operation | Target |
|---|---|
| First rows visible after opening the folder | **< 10 ms** (measured: 0.5 ms enumeration) |
| Complete listing (all 100k entries with size, dates, attributes) | **< 60 ms** Windows (OS-bound, measured 53 ms), **< 50 ms** Linux |
| Reopening a cached folder / switching tabs | **< 1 ms** |
| Sorting by any column | **< 15 ms** (names: < 10 ms) |
| Filter per keystroke | **< 5 ms** |
| Frame time while scrolling/selecting | **< 4 ms** (240 fps headroom, no dropped frames at 60 Hz) |
| Applying watcher changes (e.g. 1,000 new files) | **< 5 ms**, selection and scroll position kept |
| Memory for the 100k listing | **< 20 MB** |
| App start to first usable window | **< 150 ms** (measured: 148 ms incl. first rows) |

Note: reading 100k directory entries from the file system itself takes tens of milliseconds even when cached
(that is the OS, not filemar). Therefore the listing **streams**: the first batch is shown after a few milliseconds while
the rest arrives, and cached folders open without touching the disk at all. Cold-cache (first access after boot,
network shares) is measured and reported separately; it must never block the UI.

**Techniques:**
- **Directory reading without per-file system calls.**
  Windows: `NtQueryDirectoryFile` with a 1–4 MB buffer (`FileDirectoryInformation`: name, size, times, attributes in one
  call, no short names); `FindFirstFileExW(FindExInfoBasic, FIND_FIRST_EX_LARGE_FETCH)` as fallback.
  Linux: `getdents64` via `rustix` with a large buffer, `d_type` gives file/folder immediately; `statx` (size, times)
  runs in parallel chunks and fills columns progressively – sorting by name never waits for it.
- **Compact data layout, no per-item allocations.** All names of a folder in one string arena (`u32` offsets);
  items as a flat `Vec` of small fixed-size structs (offset, length, size `u64`, mtime `i64`, attributes `u32`,
  extension id `u16`, flags). Extensions interned. Lowercase/natural-sort keys precomputed once per item.
- **Sort and filter on index vectors** (`Vec<u32>`), never moving items; `rayon` `par_sort_unstable_by` above ~20k items;
  filter scans the lowercase arena with `memchr`/SIMD-friendly loops, in parallel for large folders, incremental when
  the filter text only grows.
- **Rendering only what is visible.** `show_rows`/virtual table; formatted size/date strings and text layouts cached
  for visible rows only; icons per extension, per-item icons/thumbnails lazy for visible rows on worker threads;
  repaint only on input or new data.
- **Never block the UI thread.** All I/O (listing, stat, icons, thumbnails, sizes, network) on workers; results arrive
  in batches through channels; stale results (folder changed meanwhile) are dropped via a generation counter.
- **Caching.** Per-tab listing cache (LRU, e.g. 12 folders) kept current by the watcher; subfolder listings for the
  address-bar picker and sidebar prefetched in the background.
- **Watcher merging.** `notify` events debounced (~30 ms), applied as incremental inserts/removals on the sorted
  index (binary search), no full reload.
- **Folders, folder sizes, search.** Recursive walks (folder sizes, subfolder search, full-text search) use the same
  fast enumeration, parallelized per subtree with `rayon`, cancellable at any time.
- **Allocator and build.** `mimalloc` as global allocator; release profile with `lto = "fat"`, `codegen-units = 1`,
  `opt-level = 3`, `panic = "abort"`; optional PGO for release builds.

**Measuring:**
- `criterion` benchmarks in `filemar-core`/`filemar-platform`: enumeration, sort, filter, merge, rename preview
  (generated test folders with 10k / 100k / 1M files).
- Built-in timing (`FILEMAR_TRACE=<file>`) for time-to-first-row, full listing, frame times, startup.
- `scripts/bench.ps1` / `bench.sh` runs all benchmarks and compares against the stored baseline; > 10 % slower fails.

## 2. Architecture

Cargo workspace:

```
filemar/
├─ Cargo.toml                 workspace, version in [workspace.package]
├─ CLAUDE.md                  project rules (600 lines, English)
├─ crates/
│  ├─ filemar-core/           pure logic, no UI, no platform code – fully unit-tested
│  │   settings, session, file_item, sort, filter, quick_filter, batch_rename, archive,
│  │   fulltext, folder_sizes, file_ops (engine), undo, update_manifest, i18n
│  ├─ filemar-platform/       trait `Platform` + windows/ + linux/ implementations
│  │   icons, thumbnails, trash, open/open_with, clipboard (file lists), drag_out, locations (sidebar),
│  │   native_menu (Windows), elevation, autostart, single_instance, tray, shells
│  └─ filemar/                binary (GPUI app)
│      app, commands (registry), theme (11 palettes), frame (title bar + tabs), main_window/*,
│      views/ (details, list, tiles, icons), sidebar, address_bar, status_bar, dual_pane, preview,
│      terminal, dialogs/ (settings, batch rename, file ops, properties, conflict, input), updater, bench
├─ tests/loc_limit.rs         enforces the 600-line rule
├─ assets/                    icon, .desktop file
└─ scripts/                   build.ps1 (Windows), build.sh (Linux), deploy.ps1
```

### 2.1 Central command registry

Every function is a `Command { id, label, default_shortcut, menu_path, is_enabled(ctx), run(ctx) }`. Menu bar, context
menus, buttons, command palette (Ctrl+Shift+P), the shortcut list (F1) and the shortcut settings all read from it, so
**customizable shortcuts** come almost for free.

### 2.2 Threading

- The UI thread runs GPUI; workers send results through channels and wake a foreground task (`cx.spawn`).
- Directory loading in batches on a worker (`std::fs::read_dir`; on Windows `FindFirstFileExW` with large fetch if
  benchmarks show a gain).
- Watching via `notify`, changes merged into the list without losing selection/scroll position.
- Icons/thumbnails: small worker pool (STA on Windows), cache per extension, only visible items, handed to GPUI as images.
- File operations: one thread per operation; pause/cancel/conflict decisions via channels.

### 2.3 Localization

Texts keyed by their English wording: `t!("Copy")`, `tf!("{} items", n)`. German table split by area
(`i18n/de/*.rs`, each < 600 lines); missing entries fall back to English. Language follows the OS, can be overridden.

---

## 3. Phases

Each phase ends with a runnable build on Windows **and** Linux. Development happens on Windows; changes are pushed to
Codeberg (`ssh://git@codeberg.org/dahead/FileMar.git`); the Linux system clones the repo once
(`git clone https://codeberg.org/dahead/FileMar.git`) and then builds and tests each state directly
(`git pull && cargo build --release && cargo test`). Optional later: Forgejo Actions / Woodpecker CI on Codeberg for
automatic Linux builds and the line-limit test.

### Phase 22 – Fixes and features from the plugin-API state, without the plugin API

On 2026-11-15 `main` went back to 61818f2 (end of phase 21): filemar is built **without a plugin API**. The state
with the plugin API is kept as the git tag `plugin-api-freeze` (adbc210, 218 commits after 61818f2). Every bug fix
and feature from there that does not belong to the plugin API itself is ported to `main`, commit by commit, conflicts
resolved by hand, with no plugin hooks. Hashes below are commits of that tag (`git show <hash>`).

Not ported: the plugin API itself (ABI, SDK, plugin host, `plugins/`, plugin self-tests, plugin settings page);
features that exist there only as plugins; the commits that moved features out of filemar into plugins (Markdown
preview, syntax highlighting, media columns, comparing lists, disk usage, connect to server – they stay built in);
plan and review documents; the scripts (`scripts/`, Makefile): filemar keeps its own and updates them where a port
needs it.

**Windows**
- [ ] `ad7d81b` Drop filemar's own manifest: GPUI embeds one, two `RT_MANIFEST` resources fail the link (CVT1100).
- [ ] `8583ff2` + `f9bdd47` Maximize / restore toggles with one click (filemar toggles itself, GPUI's `zoom_window`
  only maximizes on Windows); status bar double click; self-test with real input (`windows/input.rs`, `checks/snap.rs`).
- [ ] `2a62b93` Windows errors as their text instead of an HRESULT ("os error -2147024891"): every conversion goes
  through `win32_error`.
- [ ] `9032f51` A copy onto a file in the way no longer deletes that file (`CopyFileEx` HRESULT → `AlreadyExists`);
  port together with the copy engine `941b65c`, never without it.
- [ ] `09ba43c` Extracting hands back paths without the `\\?\` prefix (lexical zip-slip check).
- [ ] `daa9b05` Batch file arguments double the backslashes before a quote.
- [ ] `670294a` Restoring from the Recycle Bin picks the newest of two items deleted in the same second.
- [ ] `9fe7905` Dragging items from several folders builds the data object from a shell item array.
- [ ] `3adc827` The status bar spans the window again.
- [ ] `c75173e` An open This PC reads the drives again when a drive letter comes or goes (subst).
- [ ] `99ccf8f` Tray options move to General → Startup and background; Start minimized only with the autostart.
- [ ] `6719f94` Long path prefix for file calls, multi-folder drags and opens, virtual drops on a worker, previews
  out of process, drives noticed by `WM_DEVICECHANGE` (review 6.1).
- [ ] `0245236` Windows previews in the preview pane (setting, off by default; hidden while something covers the pane).
- [ ] `e2db685` Own memory on Windows from mimalloc's committed memory, not the process commit charge.

**Review of 2026-11-12, stages 0–6**
- [ ] `7320a66` Rubber band: the saved selection follows the item count (0.3).
- [ ] `658f79b` Text fields: AltGr types, Ctrl+Y stays in the field, long lines scroll (0.4).
- [ ] `f7021e0` F5 / F6 for the second list are keymap commands (0.5); the tab menu's Refresh entry then shows its
  key from the keymap again (`shortcut_label_in`).
- [ ] `5737750` Terminal cd: no injection through folder names, no cd into a running program (0.6).
- [ ] `4b3f63e` + `164819c` Git: a repository's configuration starts no programs; items inside untracked folders are
  marked – applied to filemar's built-in Git (core `git`, `list/git.rs`).
- [ ] `941b65c` Copy engine: same file, replace by temporary name, permissions, links, attributes, reflink (1).
- [ ] `a77383b` Settings: an unknown value costs its field only, atomic save, import asks and keeps a copy (2.1).
- [ ] `c762136` One path for folder changes: tree, picker, drag volumes, thumbnails, selection, eject (2.2).
- [ ] `0d699cc` Archives: unreadable items reported, names differing by case, links and executable bits in tar,
  cancellable listing (2.3).
- [ ] `600b3dc` Failures reach the status bar; xdg-open's exit code; the autostart error stays (2.4).
- [ ] `611c373` Sizes stay on the folder's file system, skip invented sizes, enter cloud folders (2.5).
- [ ] `e03081f` Linux single-instance sockets in the user's private runtime folder, same-user check, time limits for
  silent clients (3.1; without the plugin host part).
- [ ] `8bfd42d` Temporary files in a private folder per process, removed at exit (3.2).
- [ ] `eaf5408` + `dbdaa25` Signed updates (SSH signatures, Ed25519), https only, download size limits (3.3).
- [ ] `9c4c1ed` Batch files get safely quoted arguments; thumbnailers run in a bubblewrap sandbox (3.4).
- [ ] `5bf5b06` The bars are cached views: a change of the list alone repaints only the list (4.1).
- [ ] `0e7e117` Keymap: direct tables both ways (4.2).
- [ ] `d4d0a4d` List work per change, not per frame (4.3).
- [ ] `61cca54` Animations through the frame limiter, looping indicators honor Reduce motion (4.5).
- [ ] `4a2bef7` I/O: trash listed once per undo/restore, cancelled loads stop, statx pool (4.6).
- [ ] `9f25af4` Memory: shared 128 MB decode budget, icon cache counts bytes, lean scrollback, content search in
  64 KB pieces (4.7).
- [ ] `d77005f` Keyboard focus in dialogs and settings (5.1); then `.passive()` again on the Cancel button of
  `app/task_cards.rs`.
- [ ] `c650b9b` Menus by keyboard: F10 / Alt, submenus, tall menus scroll (5.2).
- [ ] `3fb291a` Shortcuts in tooltips and status texts from the keymap; the editor refuses reserved keys (5.3).
- [ ] `845c237` Text field undo, Alt+Left/Right stay Back/Forward, IME caret, modal overlays (5.4).
- [ ] `7f38dd9` Linux file types by name, pattern and content, thumbnails per file time, mimeapps.list, local
  volumes (6.2).
- [ ] `3690000` Smaller points: translated trash texts, whole-sentence templates, draggable scroll bar, sliders,
  folder views, panic-free commands.

**Further fixes and features**
- [ ] `fbd7eb5` Manage Pinned, Favorites and Bookmarks from their header menu (closes the backlog entry).
- [ ] `f87297b` + `ea0172a` + `8dfacb8` Redo (Ctrl+Y, Ctrl+Shift+Z); file operations as jobs; archive writers tar,
  tar.gz, tar.xz, tar.zst with levels 0–9 and byte progress; Compress, Extract and links as tasks with undo; undo of
  attribute changes (`Platform::attributes`); restore from and empty the trash as tasks.
- [ ] `75c2719` tar.xz caps its dictionary at the input size; German entry of the folder tree's "… {} more".
- [ ] `9f4ebe7` Linux reports mounted discs (udf / iso9660, `/dev/sr*`) as optical drives.
- [ ] `fa8fd47` Files dragged in from other programs are copied unless Shift is held.
- [ ] `6aabd12` Real folders with an archive ending (`backup.zip/`) are writable, take drops and are watched.
- [ ] `a6ac9f1` Preview, hashes and thumbnails refuse named pipes and devices.
- [ ] `491f22e` A terminal's input is written on its own thread (a paste no longer blocks).
- [ ] `dd94d4e` Calculated folder sizes and an inline rename survive reloads.
- [ ] `ff283bc` The address bar takes "This PC" and keeps virtual folder paths such as `::Trash`.
- [ ] `d2d0a8a` A file's path typed into the address bar shows its folder with the file selected.
- [ ] `9ff30a2` Subfolder picker and address completion read only subfolder names on their own thread.
- [ ] `351f8f9` Name search per folder and name, thumbnailers awaited through a pidfd, network monitor, watcher
  counts each changed name once.
- [ ] `751416c` Esc in an open menu of the menu bar closes it like Explorer.
- [ ] `245cb06` Case-only renames on FAT/exFAT/NTFS under Linux, copies keep owner and set-id bits, ZIPs store links,
  read errors skip one file, hard links counted once, the terminal keeps accents.
- [ ] `aab3087` The command bar spans the whole window again.
- [ ] `e23d779` + `bb89f5a` File operations as slim cards at the bottom of the list with Pause / Resume / Cancel; a
  folder copied into itself is refused before it starts; Refresh inside the address bar.
- [ ] `682df7c` The settings page list is one Tab stop walked with Up / Down / Home / End.
- [ ] `c6e88f7` The terminal keeps combining marks and ZWJ emoji sequences.
- [ ] `c6bb2eb` Freed memory goes back to the OS 300 ms after the last frame.
- [ ] `50aa9e0` UI texts in built-in gettext catalogs (`de.po`) with plurals, dates and number marks per language.
- [ ] `1e37cd3` Self-test: progress while creating the 100k folder, results per group.
- [ ] `d29a8bc` Release builds with thin LTO; fat LTO only in a `dist` profile for public releases.
- [ ] `6b32a8e` + `fd1206a` README for users.

### Backlog (ideas without a phase yet)

- [ ] Compare two selected files: with exactly two files selected (in one list, or one in each of the two lists),
  a command "Compare files" (registry, context menu, Edit or Tools menu) opens a dialog that compares them by
  checksum (algorithm as in Properties, core `hash`; both hashes shown side by side) and, if the user asks for
  it, byte by byte (core `file_ops::same_content`, stops at the first difference; could also report its offset).
  Runs on a worker with progress and Cancel; different sizes are reported at once without reading. Open
  question: always show the dialog, or compare right away and show only the result (setting or a checkbox).
- [ ] Review the whole app for errors, bugs and memory leaks: all crates, both platforms. Look especially at
  growing caches and maps (icons, thumbnails, folder cache, compare marks, closed tabs/windows), GPUI
  subscriptions and tasks that outlive their entity, worker threads that never end, handles not closed
  (Windows COM/handles, PTYs), `unwrap`/`expect` reachable from user input, and races between workers and the UI.
  Long-running check: the self-test (`FILEMAR_BENCH`) in a loop, own memory must stay flat; dhat heap profile.
- [ ] Plugin API: third-party plugins extend filemar; optional features move out of the app (Git, see below).
  Decided (user, 2026-11-08):
  - filemar publishes a documented, versioned API; the example plugins (below) use only that public API, with no
    access to filemar's internals.
  - A plugin is a native `.dll` (Windows) / `.so` (Linux) with a C ABI (Rust has no stable ABI). A Rust SDK crate wraps
    it; any language with a C ABI works. Plugins have full rights – everything the user can do, including the OS APIs
    (files, permissions, registry, processes, network). No permission system; the install dialog warns once that a
    plugin runs with the user's rights and shows its author and URL.
  - One plugin host process (`filemar-plugin-host`) loads all plugins and handles the API and the exchange with
    filemar over IPC (pipe / Unix socket). Each plugin gets its own thread in the host; every request from filemar
    has a timeout and filemar never waits for a plugin on the UI thread. **A plugin crash never crashes filemar**: a
    native crash cannot be caught inside the host, so the host dies and filemar restarts it at once. Before every
    call the host records which plugin is running, so after a crash (or a hang that forces a restart) the culprit is
    known: that plugin is disabled, the user sees a message naming it and decides what to do (Settings → Plugins),
    and everything it added to filemar (buttons, toolbars, columns, menu entries, marks, views …) is removed. The
    other plugins come back with the restarted host. Later option: run a single plugin in a process of its own.
  - Registration model (like VS Code): when loaded, a plugin registers what it contributes (`register_*` calls) and
    subscribes to the events it needs; it can add and remove contributions at run time. filemar only asks a plugin
    about what it registered, so a plugin costs nothing where it contributes nothing. New abilities come as new
    `register_*` functions in a new minor API version.
  - The API works per folder / per request, never per row: filemar asks once (e.g. "marks for these names in this
    folder"), caches the answer and paints from the cache, so the frame and listing targets (§1.4) hold. The host's
    memory is outside filemar's own 100 MB but must stay small.
  - API versioning: the plugin API is semver'd (minor = additions, old plugins keep working; major = breaking, the
    host keeps the previous major for a while); the manifest names the API version a plugin needs, and a plugin
    that needs a newer filemar is not loaded ("needs filemar ≥ x.y"). The IPC between filemar and the host is
    internal (both ship together; a handshake checks they are the same build), e.g. length-prefixed postcard.
  - Managing plugins: Settings → Plugins. Installed plugins live in filemar's plugin folder (in the config folder;
    one subfolder per plugin with the library and a manifest: id, name, version, author, description, URL, update
    URL, API version, platforms). The page lists every plugin with version, author, description and URL (link), and
    lets the user add one (from a file), delete, enable and disable it. Updates: a setting "Check for plugin updates
    at start" (optional, off by default) and the buttons "Check all" and "Check" (selected plugin); an update shows
    the newest version and installs it on request (verified download, then swap; the host reloads the plugin
    without a filemar restart).
  - What the API offers (user, 2026-11-08): buttons in the command bar, toolbars of their own with buttons, list
    columns, icons (own icons for buttons and entries; icons / overlays for items), context menu entries (items,
    folder background, drives, sidebar), and information about the selected files and folders and the current path.
    Also decided (user, 2026-11-08: "everything must be in"):
    - UI: commands in the command registry (shortcuts, command palette, menu bar – every button is a command, as in
      the app), menu bar entries, sidebar sections and entries, status bar items (e.g. the Git branch), row marks /
      colors in every view, a preview pane / quick look provider per file type (e.g. Markdown), a tab in the
      Properties dialog, sort keys, group-by and quick filters (e.g. by tag), thumbnail / icon providers per file
      type, virtual folders (a view of the plugin's own items, e.g. all tagged files; later: file systems such as
      FTP), a settings page per plugin, and simple dialogs (message, question, text input, choice list) – all
      declarative, since plugins cannot draw GPUI themselves.
    - Information: all items of the shown folder (name, size, times, attributes), the focused item, the open tabs
      and windows, the second list, filemar's language and theme (colors) so plugins fit in.
    - Actions: navigate (path, new tab, new window), select items, refresh, open files, the clipboard, file
      operations through filemar's engine (copy / move / delete / rename with progress, conflicts and undo), status
      messages, notifications, progress with cancel for long work.
    - Events: folder loaded / changed, selection changed, files changed (watcher), tab switched, theme or language
      changed, app start and exit.
    - Infrastructure: per-plugin storage and settings, translations (plugins ship their own; filemar tells the
      language), logging (shown in the plugin's details), API version query.
  The three plugins below are the reference cases; the API must cover what they need: context menu entries for
  items and drives, item marks / row colors in every view (painted from data the plugin hands over, no per-row
  calls), list columns, a view of its own (a virtual folder like the trash), filter and sort entries in the command
  bar's Sort / quick filter menus while the plugin is installed and enabled, sidebar entries (locations), starting
  external programs, and per-plugin storage in the config folder. A disabled plugin leaves no trace in the UI.
- [ ] "Manage …" in the header menu of the Pinned, Favorites and Bookmarks sections (today: Move up / down, Hide,
  Sections ▸): opens the settings on that list's page – Settings → Pinned, → Favorites, → Bookmarks (one page or
  section per list; today only Linux has a Pinned list under Files and folders). Each page lists the entries with
  show/hide per entry (shown in the navigation pane or not, kept in the list), delete, move up / down (drag to
  reorder as well), and import / export (a plain text file, one path per line; import adds what is missing and
  skips duplicates).
  - Favorites: filemar's own list, folders and files.
  - Pinned: Linux – filemar's own list (import from the GTK bookmarks stays); Windows – Explorer's Quick access
    pins: delete = unpin; the order is Explorer's (reordering only if Explorer allows it from outside, else the
    buttons are not shown); export works, import pins each folder.
  - Bookmarks (Linux): the GTK bookmarks file (`~/.config/gtk-3.0/bookmarks`), edited in place so Nautilus and the
    GTK file dialog see the same list; show/hide is filemar's own (the file has no such flag).
- [ ] Plugin "File tags" (the example plugin): tag (label) files and folders from the context menu (assign, remove,
  new tag with name and color); a view of all tagged files and folders (virtual folder, also a sidebar entry per tag),
  in which they can be opened, shown in their folder and untagged; filter by tag and sort by tag in the normal command
  bar (Sort ▾, quick filters) while the plugin is installed and enabled; tags shown as colored marks in the lists.
  Decided (user, 2026-11-08): tags are stored in the files themselves as an attribute, so they travel with renames,
  moves and copies – Linux: the extended attribute `user.xdg.tags` (freedesktop convention, comma-separated, shared
  with other tools), Windows: an NTFS alternate data stream. File systems without attributes (FAT/exFAT, some network
  shares) cannot hold tags; the plugin says so instead of failing silently. The view of all tagged items needs an
  index (attributes cannot be searched): the plugin keeps one in its storage folder as a cache, the attributes stay
  the truth. Reading and writing attributes is a host function behind a permission.
- [ ] Git as a plugin: move the Git status (core `git`, `list/git.rs`, the Git column, the branch in the status bar)
  out of the app into a plugin. Inside a repository the items are colored / marked by their state (modified, new,
  ignored, …; folders by the most important state below them). The plugin API needs item marks and colors for this,
  and – since WASM cannot start `git` itself – a host function "run a program and return its output" behind a
  permission the user grants.
- [ ] Plugin "Blu-ray" (small helper): shows Blu-ray / optical drives with a disc icon (drives of kind
  `LocationKind::OpticalDrive`, sidebar and This PC) and offers "Play with mpv" / "Play with VLC" in their context
  menu, which starts the program on the drive (`mpv bd:// --bluray-device=<drive>`, `vlc bluray:///<drive>`); only
  the players that are installed are offered.

---

## 4. Risks

| Risk | Countermeasure |
|---|---|
| GPUI has no stable API and is pinned to one Zed commit | Move the pin of `gpui` and `gpui_platform` together and on purpose; `cargo check` lists the breaks. |
| No GPU (VM / RDP) | GPUI runs on the software adapter (WARP, llvmpipe); the VM is used for building and functional tests only, never for performance numbers. |
| Performance targets missed as features grow | Benchmarks with baseline in every phase (§1.4); > 10 % regression blocks the release. |
| Linux `statx` for 100k files is slower than Windows' single-call listing | Names first (sort by name needs no stat), `statx` in parallel chunks, columns fill progressively. |
| Platform features differ (context menu, previews, OneDrive) | Platform trait with explicit "not supported" results; UI hides unavailable commands. |
| Drag out / file clipboard on Wayland | text/uri-list fallback; no drag out on X11 (GPUI's X11 backend has no drag source). |
| 600-line limit leads to scattered code | Module structure planned up front (§2); split by responsibility, not by line count. |
| Linux testing from a Windows machine | Push to Codeberg, pull and test on a real Linux machine (X11 and Wayland); later CI on Codeberg. |
