# filemar – Plan

filemar is a fast, lightweight file manager written in Rust for **Windows and Linux**. Its feature set is modeled on
FileMan 0.17 (`..\fileman`, C#/WPF, ~17,700 lines), used as a functional reference only: **no compatibility** with
FileMan (settings, update channel, command line, names) is required or intended.

**Scope: every feature in [`docs/fileman-features.md`](docs/fileman-features.md)** (FileMan's feature list, FileMan
0.22, copied into this repo) is implemented in filemar, on Windows and Linux. The phases below assign them; features
newer than this plan go into the phase whose area they belong to.

## Status

Phases 0–22 and 24 are done (Linux checked, mostly headless); their descriptions were removed from this plan once
done. Phase 24 (2026-11-15) added the 3D landscape view (`ViewMode::Landscape`, core `scape`, `list/scape/`).
Phase 22 (2026-11-15) ported the fixes and features of the git tag `plugin-api-freeze` to `main`, without the plugin
API; its Windows-only parts are checked with clippy for the Windows target only (no Windows build, see below).

Still open from phases 0–22 and 24:
- Windows: filemar has not been built on Windows since the GPUI port (phase 17); the Windows memory numbers are
  missing. The Windows-only parts of phases 3–21 build and pass clippy but were never run by hand (among them DWM
  border, virtual file drops, restart after a Windows restart, `.lnk` targets, `NotifyAddrChange`, Recycle Bin
  folder, eject, symbolic links, drive watch, Explorer pins, `ChangeTime`, signature, version, ACL and network
  dialogs, shares, shell thumbnails, ConPTY terminals, WinHTTP / ZIP updates).
- Linux by hand: clipboard with GNOME / KDE, tray, mouse interaction with tabs, drags with Nautilus / Dolphin on
  Hyprland, eject / mount with a real removable drive, connect to server with a working login, network drives in
  This PC, AppImage and .deb packages, the Codeberg upload; the user's visual check of the UI.
- The 3D landscape: frame times on real hardware (self-test group `landscape`; headless on llvmpipe the median is
  2.7 ms), walking and turning with a real mouse and keyboard (headless only with virtual devices).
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
| Git, compare two lists, paste as link / hard link | not in filemar | the user's decision (2026-11-15): core features only, no featureitis |
| Sidebar sections Pinned, Favorites, Quick access, OneDrive, This PC | one Favorites list (folders and files; Explorer pins and GTK bookmarks can be imported), Quick access, Cloud, Drives, Network (mounts and network drives) | one list the user keeps instead of three |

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
- **Allocator and build.** `mimalloc` as global allocator; public releases with the profile `dist` (`lto = "fat"`, `codegen-units = 1`,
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

### Phase 23: order in the UI

Goal (user, 2026-11-15): filemar is the fastest and best file manager for experts, admins and programmers – fast,
easy to use, every important function in the core, no featureitis. **Features are not removed but put in order**
(only the cuts the user approved below). Every function is reachable consistently over all ways: menu bar, context
menu (where it concerns the item or folder), shortcut and command palette. Unavailable items stay visible and grayed
out; only a submenu that would be empty is hidden. Steps are named a, b, c, … (sub-steps a1, a2, …); each step is
one commit.

- **b. Remove** (approved): "Compare the two lists" and "Select differences" (core `compare`, marks, status text).
- **p. Second list as a full view**: today the second list shares one command bar, filter box and quick filter chips
  with the first list; the bar sits over the left list but acts on whichever list has the focus. Each view gets
  everything it needs – navigation bar, command bar, filter box with chips, refresh button, list. The split view is
  reworked to use the same code as a tab (a tab's view without its tab in the tab bar), so the second list is a
  second tab view in code.
- **q. Columns like Explorer**: the details view's columns always fill the list's width – the name column is the
  master column and takes whatever width is left. The other columns can be sized freely; by default and on a double
  click on their divider they have the smallest width that keeps their text readable (dates, type). Columns can be
  reordered by drag & drop (like Explorer or Mike Lischke's Virtual Treeview).
- **r. Columns context menu in order**: the column header's context menu lists the columns by kind – the default
  columns first, then the media columns, then the cloud sync status.
- **s. Tab drag between windows**: dropping a tab onto the tab bar of another filemar window opens a new window
  instead; the tab must land in the target window at the drop position.
- **t. New defaults**: new tabs always open at the right end, single instance off, full path in tab titles on.
- **u. Cycle with Sort and View buttons**: the mouse wheel and Ctrl+click on the command bar's Sort and View buttons
  switch directly to the next sort column (the direction stays) / view style, cycling through all of them.
- **v. View menu = View button**: the menu bar's View menu starts with exactly the entries of the command bar's View
  button in the same order; the entries only the menu has (zoom, sort and group, folder sizes, always show menu bar,
  theme, full screen, refresh) follow after them. Both act the same where that makes sense functionally and
  technically. Ask the user where it is unclear.
- **w. Tab groups in the settings: pick the window**: the page keeps all it does (name, color, order, move to
  another window, ungroup, close), but there is no way to name another filemar window. It lists all open filemar
  windows (also those of other filemar processes) to pick the window whose groups it shows and the target of "move
  to another window".
- **x. Custom shell**: the settings have no way to add a custom shell (name, program, arguments); add it.
- **y. Shell position from the main window**: a button in the shell pane's header (next to the shell tabs) switches
  the pane's position (click cycles, right click opens a menu), not only the settings.
- **z. Search options**: Settings › Files and folders › Search box shows "recursive" (search subfolders too, the
  default) as a checkbox, not a combo box; the search box itself gets a toggle button inside its edit field for it.
  New option: show search results in the current tab (default) or in a new tab.
- **aa. Default view not respected (bug)**: a new tab opens in the current tab's view instead of the default view
  from the settings.
- **ab. Address bar style**: new Appearance option – breadcrumbs with folder drop-downs (default, as today) or a
  classic address bar with the path as text.
- **ac. Confirm before deleting permanently**: deleting to the recycle bin / trash never asks (no option). Deleting
  permanently (Shift+Del, or where there is no recycle bin) asks first if the new option "Confirm before deleting
  permanently" is on (default on); today folders can be deleted without a question. Confirmations of dangerous
  actions have No / Cancel as the default button.
- **ad. Zoom the side panes**: Ctrl+mouse wheel zooms the navigation pane's tree and the preview pane.
- **ae. Filter in the command bar**: the filter button does not open a new bar below; a click turns the button in
  place into an edit field, with the quick filter chips to its right in the same row.
- **af. Empty Tabs submenu (bug)**: right-clicking a file shows a Tabs submenu in which nothing can be clicked; hide it
  (a submenu that would be empty is hidden).
- **ag. Closing the copy / move dialog**: clicking its "X" closes it at once and shows a short notice that the
  operation goes on in the background and can be cancelled from the status bar.
- **ah. Job queue**: copy / move jobs can be sent to a queue, where they run one after another instead of at the same
  time; queued jobs can be reordered, paused and cancelled. A view opened as a tab shows all jobs (running, waiting,
  done); it opens by a click on the jobs in the status bar, by a shortcut and by a menu entry.
- **o. Consistency audit** (the very last step, after all others; read-only): a table of every command and where it
  is reachable (menu bar, context menu, command bar, shortcut, palette), the gaps, and functions that seem pointless or badly integrated, each with
  a suggestion. Shown to the user; the gaps are closed after the user has seen it.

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
- [ ] File tags: tag (label) files and folders from the context menu (assign, remove, new tag with name and color); a
  view of all tagged files and folders (virtual folder, also a navigation pane entry per tag), in which they can be
  opened, shown in their folder and untagged; filter and sort by tag in the command bar (Sort ▾, quick filters); tags
  shown as colored marks in the lists. Decided (user, 2026-11-08): tags are stored in the files themselves as an
  attribute, so they travel with renames, moves and copies – Linux: the extended attribute `user.xdg.tags`
  (freedesktop convention, comma-separated, shared with other tools), Windows: an NTFS alternate data stream. File
  systems without attributes (FAT/exFAT, some network shares) cannot hold tags; filemar says so instead of failing
  silently. The view of all tagged items needs an index (attributes cannot be searched): filemar keeps one in its
  config folder as a cache, the attributes stay the truth.
- [ ] Blu-ray / DVD: optical drives (`LocationKind::OpticalDrive`, navigation pane and This PC) get a disc icon and
  "Play with mpv" / "Play with VLC" in their context menu, which starts the program on the drive
  (`mpv bd:// --bluray-device=<drive>`, `vlc bluray:///<drive>`; video DVDs via `dvd://`); only installed players are
  offered.

- [ ] Duplicate finder: search the selection or the shown folder for duplicate files (size, then XXH3 of the first
  64 KiB and of the whole file, then a byte comparison; hard links count once), cancellable progress; the result is a
  virtual folder grouped by duplicate group, with "Select duplicates" by a keep rule. In the plugin-API state it was
  the Duplicates plugin (`50aea0c`, `d987658`, `74b0564` in tag `plugin-api-freeze`).
- [ ] Text files and Markdown in a tab of their own: a `.txt` / `.md` path typed into the address bar (or "Open in new
  tab" on such a file) opens a tab with a text editor (editable after "Allow editing", Ctrl+S saves) or the Markdown
  view; a file already open is not opened twice; file tabs hide the side panes (`2c2133c`, `32cab2f`, `7d096a1`).
- [ ] Disk usage as a treemap view of the list area: the shown folder drawn as a treemap, scanned once on several
  threads (`401d462`).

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
