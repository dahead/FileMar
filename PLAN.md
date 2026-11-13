# filemar – Plan

filemar is a fast, lightweight file manager written in Rust for **Windows and Linux**. Its feature set is modeled on
FileMan 0.17 (`..\fileman`, C#/WPF, ~17,700 lines), used as a functional reference only: **no compatibility** with
FileMan (settings, update channel, command line, names) is required or intended.

**Scope: every feature in [`docs/fileman-features.md`](docs/fileman-features.md)** (FileMan's feature list, FileMan
0.22, copied into this repo) is implemented in filemar, on Windows and Linux. The phases below assign them; features
newer than this plan go into the phase whose area they belong to.

## Status

| Phase | State |
|---|---|
| 0 – Spike | **done** (2026-11-06), results in `docs/spike.md` |
| 1 – Project setup | **done** (2026-11-06) |
| 2 – Core logic | **done** (2026-11-06) |
| 3 – Platform layer | **done** (2026-11-06), Linux verified except clipboard with GNOME/KDE and tray |
| 4 – UI foundation | **done** (2026-11-06), visual check by the user pending |
| 5 – File list | **done** (2026-11-06), check on Windows pending |
| 6 – Tabs, navigation, windows | **done** (2026-11-06), checked on Linux/Hyprland except mouse interaction; Windows pending |
| 7 – File operations UI | **done** (2026-11-06), copy/move are started from phase 8 on (clipboard, drag & drop) |
| 8 – Clipboard, drag & drop, context menu | **done** (2026-11-06), manual tests on Windows and Hyprland pending |
| 9 – Feature tier | **done** (2026-11-06), builds and clippy clean for Linux and Windows; not tested by hand |
| 10 – Embedded terminals | **done** (2026-11-06), Linux checked by screenshot (shell starts, both layouts); Windows (ConPTY) builds, not run |
| 11 – Settings, help, language | **done** (2026-11-06), builds and clippy clean for Linux and Windows; not tested by hand |
| 12 – Updates and packaging | **done** (2026-11-06), update flow checked end to end on Linux (share source, headless); Windows (WinHTTP, ZIP), AppImage, .deb and Codeberg upload not run yet |
| 13 – Further features | **done** (2026-11-06), Linux checked headless; Windows-only parts (signature, version, ACL, network dialogs) clippy clean, not run |
| 14 – Feature list gaps | **done** (2026-11-06) except "This PC" and `\\server` share lists (open, see phase 14); Linux checked headless, Windows-only parts clippy clean, not run |
| 15 – Bugs, polish, virtual folders | **done** (2026-11-07), Linux checked headless; Windows parts (shares, shell thumbnails) clippy clean, not run |
| 16 – Remaining FileMan features | **done** (2026-11-07): close confirmation, groups across windows, folder-tinted tabs, drive labels, Explorer command line, This PC in "Open folders with filemar", Windows preview handlers in quick look, tabs between processes, scroll speed, larger zoom; Linux checked headless, Windows parts clippy clean, not run |
| 17 – GPUI and 100 MB memory limit | GPUI part **done** (2026-11-08): the UI is GPUI, egui and the own runner/renderers are deleted; Linux checked headless; Windows builds and passes every functional self-test (2026-11-09, VM with WARP, debug build). Memory part **done on Linux** (2026-11-08): own memory 12 MB after start, 30 MB at the end of the self-test (was 258 MB private); Windows numbers deferred (user, 2026-11-11): the VM's figures are not usable; Windows is tested later with testers on real hardware |
| 18 – Port losses and FileMan gaps | **done** (2026-11-08), Linux checked headless; Windows parts (DWM border, virtual file drops, restart after a Windows restart, `.lnk` targets, `NotifyAddrChange`) clippy clean, not run; network drives in This PC not checked with a real drive |
| 19 – File manager basics | **done** (2026-11-08), Linux checked headless; Windows parts (Recycle Bin folder, eject, symbolic links, drive watch) clippy clean, not run; eject / mount not checked with a real removable drive, connect to server only with a failing login |
| 20 – Backlog batch (dates, panes, Properties, sidebar sections, dialogs) | **done** (2026-11-08), Linux checked headless; Windows parts (Explorer pins, `ChangeTime`) clippy clean, not run |
| 21 – File operations panel (auto-close, minimize, collapsible cards) | **done** (2026-11-08), Linux checked headless |
| 22 – Plugin API | **in progress** (2026-11-08): crates `filemar-plugin-api` (ABI, SDK) and `filemar-plugin-host` (host process, supervisor with crash / hang recovery) done and tested on Linux; wired into filemar (palette, Tools → Plugins, shortcuts, context menus, turned-off message) and shipped with every package, Settings → Plugins (install, remove, on / off, log, updates), Linux checked headless; API 0.2 for the Git and Blu-ray plugins (status messages, folder events, columns, marks with per-folder data, drive icons, menus per drive kind); API 0.3 with the rest of the decided API (buttons, toolbars, menu bar, status bar items, item icons / overlays, icon / thumbnail / preview / Properties providers, settings pages, dialogs, information, actions incl. file operations, notifications and progress, events, translations), Linux checked headless; the reference plugins Git (moved out of the app) and Blu-ray as separate packages (`plugins/`, `scripts/plugins.py`), Linux checked headless; API 0.4 (sort, group and filter by plugin columns, several marks per item, navigation pane sections, virtual folders) and the File tags plugin (`plugins/tags`), Linux checked headless; API 0.5 (`docs/plugin-api-0.5-plan.md`: addressing any list, tab and window, selections, every file operation with redo, tab / window actions, commands, search, terminals, favorites, preview, status bar progress, cell texts, tinted rows, editable virtual folders) and the Duplicate finder plugin (`plugins/dupes`), checked by the self-test group `plugins` headless on Linux; Windows: `scripts/test.ps1` passes the group on the VM (2026-11-11), memory and performance there deferred to the testers (user, 2026-11-11) |
| 23 – Lean core: features into plugins | **in progress** (2026-11-13): Markdown, code preview and media columns first, then folder compare and Authenticode; filemar's own plugins ship installed but off; Makefile (done); connect to server last, in its own phase |

**Todo for later** (not scheduled, no phase yet):

- **Text viewer plugin** (user, 2026-11-12): when the path of a text file is pasted into the address bar, a new tab
  opens with the file in a read-only text editor; the same for Markdown files.
- **Active tab marked on the left edge** (user, 2026-11-13): the active tab shows its bright bar along its left edge
  instead of along the top (`tabs/paint.rs`; same color as today: the group color, else the accent).
- **Where new tabs open** (user, 2026-11-13): a new setting with three choices – next to the current tab (today's
  behavior, `TabSet::open` inserts after the active tab), always at the left end, always at the right end. Pinned tabs
  stay in front; a reopened closed tab keeps returning to where it was.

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

### 1.1 GUI toolkit: egui – fixed (own runner with CPU rendering, see phase 0)

> **Superseded (phase 17, done 2026-11-08):** the UI is **GPUI** (Zed's UI framework), pinned to one Zed commit like
> the user's Widow project. egui, the own winit runner and both renderers are gone. The text below records the
> original egui decision and the phase 0 measurements.

The UI is built with **egui** – this is decided and not revisited. Linux support rules out a Win32/Direct2D design;
the comparison below documents why egui was chosen over the other cross-platform candidates:

| Criterion | **egui / eframe** | iced | Slint |
|---|---|---|---|
| Virtualized list with 100k rows | `show_rows`, `egui_extras::TableBuilder` – built in | no built-in virtual list, own widget needed | `ListView` virtualized |
| Multiple windows | multi-viewport | yes (since 0.13) | yes |
| Embedded terminal | **`egui_term`** (alacritty_terminal + PTY) exists | `iced_term` exists | none, own work |
| Theming (11 themes) | full control via `Visuals`/`Style` | full control | very good, built-in Fluent style |
| Custom title bar with tabs | yes (`decorations(false)`, `StartDrag`) | yes | yes |
| Accessibility | AccessKit | partial | AccessKit |
| Rendering without a GPU (VM/RDP) | wgpu/WARP: 3.5 fps, glow: does not start; **CPU rasterizer + softbuffer: 135 fps** (phase 0) | same question | own software renderer – strong |
| API stability / ecosystem | mature, large ecosystem | API still changes a lot | stable, declarative `.slint` files |
| License | MIT/Apache | MIT | GPLv3 or royalty-free with attribution |

**Decision: egui**, because virtual lists, multi-window and the terminal widget already exist and the whole UI stays in
Rust (no second language). The immediate-mode model fits a list-heavy app well (only visible rows are built per frame;
repaint only on input/events).

**Rendering (decided after phase 0, see `docs/spike.md`):** filemar does not use eframe. It has its own small
runner (`winit` + `egui-winit`) with **two renderers behind one `Renderer` trait** and automatic selection:

| Renderer | Strength | Measured (100k table, full repaint per frame) |
|---|---|---|
| **CPU**: `egui_software_backend` rasterizer + `softbuffer` (GDI / X11 / Wayland) | starts instantly, works everywhere, no GPU/driver needed | Windows VM over RDP: 7.4 ms/frame, 148 ms to first rows; Linux: 18 ms/frame, **4 ms to first frame** |
| **GPU**: `egui-wgpu` (DX12 / Vulkan / Metal) | far less CPU per frame on a real GPU (high DPI, 4K, laptops on battery) | Linux RTX 4080: 0.9 ms CPU/frame, but **~270 ms to start**; Windows VM (WARP): 282 ms/frame – unusable |

**Automatic mode (default):**
1. Every window starts with the CPU renderer – first content after a few milliseconds.
2. In parallel a background thread creates the wgpu instance/adapter/device.
3. If the adapter is a real GPU (`DiscreteGpu` or `IntegratedGpu`), the window switches to the GPU renderer
   without a visible flicker (same egui context; textures are re-uploaded; the softbuffer surface is replaced by
   a wgpu surface on the same window). Software adapters (`Cpu`: WARP, llvmpipe, SwiftShader) are ignored –
   the window stays on the CPU renderer.
4. The decision is cached per machine (settings), later starts create the GPU device right away but still show
   the first frames with the CPU renderer.

Setting "Rendering: Automatic / GPU / CPU" to override. `FILEMAR_RENDERER=cpu|gpu` for tests and benchmarks.

### 1.2 What changes compared to FileMan because of Linux

| FileMan feature | filemar |
|---|---|
| Embedded conhost windows (HWND reparenting) | real terminal emulator in the app (`egui_term`, ConPTY on Windows, PTY on Linux); shells: pwsh/powershell/cmd or `$SHELL`/bash/zsh/fish |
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
| `egui`, `egui_extras`, `egui-winit`, `winit` | UI and own runner |
| `softbuffer`, `egui_software_backend` (vendored as `crates/filemar-egui-software`, egui 0.37, parallel) | CPU renderer |
| `egui-wgpu`, `wgpu` | GPU renderer (used only when a real GPU is found) |
| `egui_term` | embedded terminals |
| `serde`, `toml`, `serde_json` | settings (`settings.toml`), session (`session.json`) |
| `directories` | config/cache paths (`%APPDATA%\filemar`, `~/.config/filemar`) |
| `notify` | folder watching |
| `trash`, `filetime` | recycle bin / trash incl. restore, timestamps |
| `zip`, `regex`, `sha2`, `rayon`, `memchr`, `image` | ZIP, rename/filter, hashes, parallel search, thumbnails |
| `interprocess` | single instance |
| `ksni` (Linux only), `drag` | tray icon, dragging files out of the app |
| `flate2` | `.tar.gz` update packages (downloads go through the OS: WinHTTP on Windows, `curl`/`wget` on Linux – no TLS stack with C code, see phase 12) |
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
│  └─ filemar/                binary (egui app)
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

- UI thread runs egui; workers send results through channels and call `ctx.request_repaint()`.
- Directory loading in batches on a worker (`std::fs::read_dir`; on Windows `FindFirstFileExW` with large fetch if
  benchmarks show a gain).
- Watching via `notify`, changes merged into the list without losing selection/scroll position.
- Icons/thumbnails: small worker pool (STA on Windows), cache per extension, only visible items, uploaded as egui textures.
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

### Phase 0 – Technology and performance spike (egui) – done, results in `docs/spike.md`
Throw-away prototype, at most a few days, checks:
- Fast enumeration of 100k files (Windows `NtQueryDirectoryFile`, Linux `getdents64` + parallel `statx`) against the
  targets in §1.4; time to first row and full listing measured.
- 100k-row details list in egui: frame times while scrolling, sorting, selecting (< 4 ms per frame).
- Custom title bar with tabs, window dragging/resizing/snap on Windows 11 and on Linux (X11 + Wayland).
- Multiple windows (multi-viewport).
- Rendering in a Windows VM over RDP without a GPU and in a Linux VM (software rendering).
- `egui_term` with pwsh (Windows) and bash (Linux).
- Dragging files out to Explorer/Nautilus (`drag`), files dropped in.
- Windows native context menu opened from the egui window.
- Startup time and binary size; wgpu vs. glow backend per platform.

Result: CPU rendering with an own runner chosen; Windows enumeration via `GetFileInformationByHandleEx`;
targets confirmed on Windows and Linux. Still open from this list (moved to later phases, see `docs/spike.md` §5):
terminal, drag-out, native context menu, title bar, multiple windows.

Original exit criterion: written result in `docs/spike.md` with measured numbers; renderer backend chosen; performance targets in §1.4
confirmed or adjusted with evidence.

### Phase 1 – Project setup
Workspace, `rust-toolchain.toml`, release profile (`lto`, `codegen-units=1`, `strip`), `windows_subsystem = "windows"`,
icon/manifest on Windows (PerMonitorV2, long paths), `.desktop` file on Linux, `tests/loc_limit.rs`,
build scripts (version bump), `.gitignore`, README, `git init` with repo-local identity
(`user.email = dahead@mailbox.org`), remote `origin` → `ssh://git@codeberg.org/dahead/FileMar.git`, `.gitattributes` with LF line
endings (shell scripts must stay runnable on Linux).
`git init`, identity, remote and `.gitattributes` are already done (2026-11-06).

Renderer skeleton: `Renderer` trait (`paint(primitives, textures_delta, pixels_per_point)`, `resize`, `name`) with
`CpuRenderer` (port from `spike/src/bin/list_ui/soft.rs`, incl. the exit fix) and `GpuRenderer` (egui-wgpu);
`FILEMAR_RENDERER=cpu|gpu` selects one; automatic switching comes in phase 4.
Exit: `filemar` opens an empty window on Windows and Linux with both renderers, `cargo test` (incl. the line limit)
passes, the spike benchmarks still run.

Result (2026-11-06): workspace with `filemar-core`, `filemar-platform` and `filemar`; own runner (`runner.rs`) with
`CpuRenderer` and `GpuRenderer` behind `render::Renderer`, CPU is the default until phase 4. Both renderers verified on
the Windows VM (GPU = WARP there). `tests/loc_limit.rs` runs as an integration test of `filemar-core`. Build scripts
`scripts/build.ps1` / `build.sh` (minor bump by default). `deploy.ps1` follows with packaging in phase 12.
Linux (2026-11-06, Arch + Hyprland, Wayland and XWayland): window with both renderers and clean exit verified, after
fixing a debug-build panic (texture deltas were dropped unapplied; renderers now take ownership of the deltas and the
CPU renderer keeps deltas of skipped frames).

### Phase 2 – Core logic (filemar-core) with tests
Settings and session model, `FileItem`, natural sort, filter (`*`/`?`), quick filters, folder colors, batch rename engine
(regex `$1`, `{name}`, `{n}`, `{date}`, `{today}`, case, duplicates, invalid names, swapped names), ZIP browsing/extracting
(zip-slip guard, no overwrite)/compressing, full-text search (parallel, skip binary / > 50 MB / cloud-only), folder sizes,
file operation engine (copy/move/delete/trash, scan, progress, pause, cancel, conflicts), undo stack.

Result (2026-11-06), behavior checked against FileMan 0.19.2:
- `listing` (arena + interned extensions + 16-byte natural sort key per item, 72 bytes/item), `listing::sort`,
  `listing::filter` (text filter + quick filters + top extensions). 100k items on the VM: sort by name 5.9 ms,
  type 4.7 ms, date/size 2.5 ms, filter 0.6–1.4 ms, incremental insert position 0.2 µs.
- `settings` (`settings.toml`), `session` (`session.json`: windows, closed windows, tab sessions, recent folders),
  `history`, `folder_colors`, `store` (atomic writes, `FILEMAR_CONFIG_DIR` override), `ids`.
- `rename` (preview with problems, execution with swaps and case-only changes), `zip_archive` (`archive` since phase 19; browse, extract
  with zip-slip guard and no overwrite, compress), `search` (name and full-text), `folder_sizes`, `file_ops`
  (engine with conflicts through a channel), `undo`.
- Platform hooks the platform layer must provide in phase 3: `dir_reader::DirReader` (fast enumeration with
  Windows attributes, `enter_link` for cloud roots), `file_ops::Trash` (trash + restore), `paths::PathCase`
  and `naming::NameRules` per platform.
- Not done here: limiting folder-size computations to 2 at a time and joining duplicate requests (scheduling
  belongs to the UI worker pool, phase 5); SHA-256 for properties (phase 9).
- Benchmarks: `crates/filemar-core/benches/listing.rs`, `scripts/bench.ps1` / `bench.sh` with a baseline per
  machine in `benchmarks/`. The development VM is noisy (other apps use the CPU): suspected regressions are
  measured again, the fastest run counts.

### Phase 3 – Platform layer
Trait `Platform` with Windows and Linux implementations: icons, thumbnails, trash, open/open with/run as admin,
clipboard file lists (Windows `CF_HDROP` + drop effect; Linux `text/uri-list` + `x-special/gnome-copied-files`),
sidebar locations (Windows: known folders, OneDrive, SharePoint, drives, network; Linux: XDG dirs, bookmarks, mounts),
single instance, autostart, tray. Each implementation with its own tests where possible.

Result (2026-11-06): `filemar_platform::current()` returns the `Platform` of the build target; the app needs no
`#[cfg]`. Windows verified by tests on the VM; Linux is cross-checked from Windows (`cargo clippy --lib
--target x86_64-unknown-linux-gnu -p filemar-platform`, all Linux dependencies are pure Rust) ; `cargo test`
passes on the Linux machine (2026-11-06). Still to check by hand: clipboard with GNOME/KDE, tray.
- Core hooks: `dir_reader()` (Windows `GetFileInformationByHandleEx(FileFullDirectoryInfo)`, no allocation per
  valid UTF-16 name, `enter_link` only for cloud reparse tags; Linux `getdents64` + parallel `statx` in chunks,
  first chunk 1,024 entries), `trash()` (`trash` crate incl. restore; matches the canonical path because the
  recycle bin stores long names, not `SCHULT~1`), `path_case()`, `name_rules()`.
- Icons/type names: Windows `SHGetFileInfo` (16/32 px) and system image lists (48/256 px, jumbo only if the type
  has a real large icon); the shell's icon cache is initialized once before parallel workers use it (concurrent
  first calls return no icon). Linux: shared-mime-info (`globs2`, `subclasses`, icons, localized comments) and
  the icon theme (PNG via `image`, SVG via `resvg`). Per-item icons: `.exe`/`.lnk`/... and folders with
  `desktop.ini` (Windows), `.desktop` files (Linux).
- Thumbnails: Windows `IShellItemImageFactory` (thumbnail only), Linux freedesktop thumbnail cache; both fall back to
  the own decoder (`thumbnail::image_thumbnail`, PNG/JPEG/GIF/BMP/WebP/ICO/TIFF, ≤ 64 MB, ≤ 80 MP).
- Open: Windows `ShellExecuteEx` (no association → "Open with" dialog), `runas`, `SHOpenWithDialog`. Linux
  `xdg-open` (fallback `gio open`); "Open with" lists desktop entries (`mimeapps.list`, `mimeinfo.cache`, parent
  types) and expands `Exec` field codes; run as admin is not offered (`Capabilities`).
- Clipboard file lists: Windows `CF_HDROP` + "Preferred DropEffect" (Explorer compatible); Linux
  `x-special/gnome-copied-files`, `text/uri-list`, `application/x-kde-cutselection`, text – Wayland data-control
  first, X11 (also via XWayland, e.g. GNOME) otherwise; INCR transfers are not supported (not needed for lists).
- Locations: Windows known folders (localized names), OneDrive/SharePoint/Teams from the OneDrive registry (grouped
  by organization like FileMan), drives with label, mapped network drives incl. remembered but disconnected ones
  (no server contact); Linux home + XDG user dirs, GTK bookmarks, `/proc/self/mountinfo` (root, /media, /run/media,
  /mnt, network file systems) and GVFS shares. `disk_space()` for both.
- `instance`: single instance over `interprocess` (Windows named pipe / Linux socket in the private folder `$XDG_RUNTIME_DIR/filemar`, name per user); later instances
  hand over their arguments and get an acknowledgment. Autostart: `HKCU\...\Run` / `~/.config/autostart`.
- Benchmark `crates/filemar-platform/benches/enumerate.rs` (100k folder under `target/bench-data`, created once);
  `scripts/bench.*` run both crates, `--add-new` / `-AddNew` adds new benchmarks without touching the baseline.
  Benchmarks run only on the user's real Windows and Linux hardware, never on the development VM (too noisy).
- Moved on: network reachability checks with time limit and drive state changes (with the sidebar, phase 6),
  native context menu and drag-out (phase 8), properties dialog (phase 9).

### Phase 4 – UI foundation
Own runner with **automatic renderer selection** (CPU first, background wgpu probe, switch to GPU only for a real
GPU, cached decision, setting + env override; verify: no flicker, no lost input, textures re-uploaded), theme system (System/Light/Dark + Graphite, Midnight, Slate, Cyberpunk, Neon, Miami, Sand, Sage),
own title bar, menu bar with all commands, command registry, keyboard handling, reduced-motion mode for software rendering.

Result (2026-11-06):
- Automatic renderer selection (`runner/renderer_switch.rs`): CPU first, wgpu device created on a background thread,
  switch only for a discrete/integrated GPU (Linux RTX 4080: after ~220–300 ms), textures re-uploaded from a
  `TextureMirror` that exists only until the decision. Result cached in `machine.toml` (core `machine`): no-GPU
  machines skip the probe. `FILEMAR_RENDERER=auto|cpu|gpu` overrides the setting.
- Themes (`theme/`): Windows 11 light/dark + FileMan's eight schemes as egui light/dark styles, System follows the OS;
  all sizes/radii/durations in `theme/metrics.rs`. UI font from `Platform::ui_font` (Linux: Iosevka via `fc-match`,
  else the desktop's sans-serif; Windows: Segoe UI Variable), memory-mapped, cached in `machine.toml`.
- Command registry (`commands/`) with every command of FileMan's menu bar; commands of later phases are registered
  with `ready: false` and hidden until implemented. Shortcuts dispatched most-specific first; Alt/F10 toggles the menu
  bar (hidden by default, "Always show menu bar"); command palette Ctrl+Shift+P.
- Own title bar on an undecorated window: drag, double-click maximize, caption buttons, resize at the edges.
- Reduced motion: setting `reduce_motion` (Automatic = CPU renderer without a real GPU); sets egui's animation time.
- Done later (open-items pass after phase 11): Windows DWM shadow (winit `undecorated_shadow` through
  `filemar_platform::window_attributes`) and Windows 11 snap layouts (`Platform::attach_chrome`: a window subclass
  answers `HTMAXBUTTON` over the app's maximize button, reports hover/press, maximizes/restores on release);
  accent color from the OS (`Platform::accent_colors` on a worker: Windows `AccentPalette`, Linux portal
  `org.freedesktop.appearance accent-color` or KDE `kdeglobals`) for System/Light/Dark; settings UI in phase 11.
  Windows part builds and passes clippy, not run yet.

### Phase 5 – File list
Details view (sortable/reorderable/resizable columns, show/hide), List, Tiles, medium/large icons with thumbnails,
all virtualized; selection (click, Ctrl, Shift, rubber band), keyboard navigation, type-ahead in every view,
inline rename (F2), folder colors, cloud status column (Windows).

Result (2026-11-06, checked on Linux/Hyprland):
- `crates/filemar/src/list/`: `FileList` streams the folder from a worker (`loader.rs`: first batch 512 items, then
  16k), sorts/hides on index vectors (re-sort per batch up to 4,096 items, else once at the end), refresh keeps the old
  items on screen until the new listing is complete and restores the selection. Selection by item index
  (`selection.rs`), so it survives sorting.
- Views share one geometry module (`layout.rs`: details rows, column-major list, row-major grid for tiles and icons);
  only visible rows are drawn, everything is computed from the row number. Own painting instead of `TableBuilder`:
  sticky header, Explorer-like hover/selected/pressed states, focus ring only after keyboard use.
- Details: sort by click (new `SortKey::Created`), resize at the borders, reorder by dragging (insertion marker +
  ghost), show/hide via right-click; columns Name, Date modified, Type, Size, Date created, Attributes, Status
  (cloud folders only, from the platform's cloud locations). Settings: `columns`, `column_widths`.
- Mouse: selection on press, Ctrl/Shift, click on a selected item reduces the selection on release (room for
  drag & drop in phase 8), rubber band from empty space (Ctrl toggles) with auto-scroll, double-click opens.
  Keyboard: arrows per layout, Page/Home/End, Shift/Ctrl, Ctrl+Space, Backspace = parent folder, type-ahead
  (repeating a letter cycles). Inline rename (F2) with stem selected, live name check, rename on a worker.
- `crates/filemar/src/icons/`: icon/thumbnail/type-name cache with 3 workers (newest request first), 64-bit hash
  keys (no allocation per lookup), per-folder entries dropped on navigation, at most 400 thumbnail textures.
  Folder colors: recolored folder icon (shading kept), inherited from colored ancestors; command
  Edit → Folder color.
- Commands now ready: Open, Rename, Select all, Invert selection, Copy path, the five views (remembered per folder),
  Hidden items, Show thumbnails (new), Refresh, Parent folder, Folder color (new). Title bar shows the folder path
  until tabs and the address bar arrive (phase 6). Start folder: first command line argument, else home.
- Fixed on the way (phase 3 bug): Linux icon theme lookup used GTK's display name ("Breeze Dark"); it is now
  resolved to the theme folder (`breeze-dark`) through `index.theme`.
- Done later (open-items pass): zoom like FileMan (`Cmd::Zoom`, Ctrl+wheel over the list, Ctrl+Plus/Minus and
  Ctrl+=; core `zoom::step`: List → Details → Tiles → Medium → Large icons, then 64…256 px; egui's own keyboard
  zoom is off); opening more than 16 files asks first ("Open 42 files?"). Watcher, context menu and back/forward
  came in phases 6 and 8.

### Phase 6 – Tabs, navigation, windows
Tabs in the title bar (Ctrl+T/W, Ctrl+Tab, Ctrl+1…9, middle click), tab colors and groups, tab drag between windows,
breadcrumb address bar with subfolder picker, back/forward/up, sidebar, status bar, per-tab list cache, lazy loading of
restored tabs, multiple windows with session restore, reopen closed window, single instance, tray.

Result (2026-11-06):
- Several windows in one process (`runner/`): one egui context, renderer, icon cache and folder watcher per window;
  settings, session, sidebar locations and requests to the runner in `app::Shared`. Settings changes (theme) reach
  every window. Each window probes the GPU on its own (one wgpu device per window).
- Tabs (`tabs/`): one `FileList` per tab, created when the tab is first shown (restored tabs load lazily), so
  switching tabs touches no disk. Tab bar in the title bar: positions and widths animated per tab id (`anim.rs`,
  time-based, interruptible, off with reduced motion), tabs keep their width after closing while the pointer is over
  the bar, close button, middle click, double click on free space = new tab, context menus. Groups: chip (dot for
  unnamed groups, name and count when collapsed), continuous group line, tinted members, click collapses (members
  shrink into the chip), rename, color, new tab in group, ungroup, close, move to new window. Drag & drop: other tabs
  slide aside, the tab joins or leaves groups by where it lands, a group is dragged by its chip; dragged more than
  40 px above or below the bar it detaches – to the window under the pointer or into a new window. Tabs that do not
  fit scroll (wheel, follows the active tab); "List all tabs" (Ctrl+Shift+A) at the right end lists them all.
  Double click on free title bar space maximizes. Commands: Ctrl+T, Ctrl+W, Ctrl+Shift+T, Ctrl+Tab, Ctrl+1…9,
  duplicate, close others / to the right, move to new window.
- Navigation: per-tab history (Alt+Left/Right, Backspace/Alt+Up = parent), navigation bar with breadcrumbs, a
  subfolder picker behind every chevron (read on a worker, virtualized), "…" menu for crumbs that do not fit, edit
  mode (Ctrl+L, click on free space; `~` and relative paths), recent folders (Alt+Down), refresh button.
- Per-tab cache (`list/nav.rs`): the last 8 folders of a tab keep their items, selection and scroll position; back,
  forward and up show them at once and re-read in the background. Reloads (refresh, cache, watcher) collect and sort
  on the worker; the UI thread only swaps the result in.
- Folder watcher (`watch.rs`, `notify`, non-recursive): every folder shown by a tab; changes are debounced (30 ms,
  at most 500 ms), access events ignored. Only the changed entries are read again (`DirReader::stat_names`, on a
  worker) and merged in (core `listing::changes`: name index, updates in place, deleted items marked
  `ATTR_REMOVED`, new ones merged into the sorted order – no re-read, no full sort); a full read only when the folder
  itself changed, events were lost or > 20,000 entries changed. Background tabs reload when shown.
- Navigation pane (`sidebar.rs`): pinned folders, favorites (Ctrl+D), locations by group, collapsible sections,
  highlight of the current folder, pin/unpin, open in new tab/window; width saved per window. Status bar: free space.
- Session: windows with tabs, groups, history, view, geometry and pane width are saved (at most once per second, and
  at exit) and restored; closed windows are kept (File → Reopen closed window). Single instance: later starts hand
  their folder to the running instance (tab in the most recently used window; none = new window). Tray icon with
  minimize to tray, keep running in tray, start minimized (`--autostart`).
- Done later (open-items pass): tabs between windows on Wayland – once a tab drag leaves its window the system
  carries it (`DndWindow::start_tab_drag`, MIME `application/x-filemar-tabs;pid=…`), filemar windows report
  `TabsOver`/`TabsDrop`, a drop nowhere opens a new window (`runner/tab_drag.rs`); live preview: the window under
  the pointer opens a gap where the tabs would land (Wayland through `TabsOver`, Windows/X11 through
  `Request::HoverTabs` and window positions). Checked headless (sway) with two windows. Open: no drag image under
  the pointer while the system carries a tab drag (Wayland drag icon surface). Shared wgpu device came in phase 9.

### Phase 7 – File operations UI
Background operations with the operations window, per-operation progress, pause/resume, cancel, copyable errors;
conflict dialog designed fresh (FileMan open items 16–19): stays in front, source and target side by side,
"identical size" hint, checksum compare button, Replace/Skip/Keep both/for all. Undo (Ctrl+Z).

Result (2026-11-06):
- `crates/filemar/src/ops/`: `Operations` (in `app::Shared`, one for all windows) starts engine operations
  (`file_ops::Operation`, one thread each) with a channel conflict handler and polls them while something runs
  (every 200 ms, no repaint when idle): progress snapshot, transfer rate (smoothed), conflicts, outcome. Finished
  operations hand their undo entry to the window that started them; folder colors follow moved folders.
- "File operations" panel (`ops/panel.rs`, `ops/card.rs`): a floating window inside the app window instead of a
  separate OS window – it can never fall behind the file list. Header with the overall summary and progress, pause /
  resume all, cancel all, copy all errors, remove finished; one card per operation (newest first) with title,
  source/target, progress bar (glides, indeterminate while counting, static with reduced motion), sizes, items,
  rate and time left, current item, pause/resume, cancel, remove. Opens by itself after 1.5 s in the window that
  started the operation, at once for a conflict (taskbar attention if the window is not focused), from the status
  bar entry (summary + small progress bar, warning color while a decision waits, error color for finished errors)
  and Edit → Show file operations.
- Conflicts inline in the card: "“name” already exists in “folder”", new (source) and existing (target) side by
  side with folder, size (exact bytes on hover), date and "larger"/"newer" marks; same size (and date) is stated
  with "Compare contents" – a byte-by-byte comparison on a worker (stops at the first difference, cancelled when
  the conflict is decided) instead of SHA-256; Replace (accent), Skip, Keep both, "Apply to all remaining conflicts".
- Errors per operation: "Show n errors" expands a selectable list ("path: message"), Copy button.
- Commands now ready: Delete (Del, to the trash/Recycle Bin – no question, it can be undone), Delete permanently
  (Shift+Del, confirmation dialog; Enter deletes, Esc cancels, keys do not reach the list meanwhile), Undo (Ctrl+Z,
  per window, at most 50 steps: rename, move, copy, new folder/file, move to trash; runs on a worker, result in the
  status bar, folder colors go back), New folder (Ctrl+Shift+N) and New text document (created with the first free
  name, then selected and renamed), Show file operations. Renaming a colored folder keeps its color.
- Platform: `Capabilities::trash_name` ("Recycle Bin" / "Trash") for the texts.
- Done later (open-items pass): quitting while operations run asks (Ctrl+Q, last window, tray): "Quit when
  finished" (default; the runner quits once none runs), "Cancel and quit", "Keep filemar open". Fixed then (found
  headless): the panel header and the card title rows used bare right-to-left layouts that took the whole height,
  so the panel filled the window and the cards sat at its bottom. Copy/move triggers came in phase 8.

### Phase 8 – Clipboard, drag & drop, context menu
Copy/cut/paste (interoperable with Explorer and Nautilus/Dolphin), drag & drop in/out and inside the app,
lean own context menu (Open – Clipboard – Edit – Organize – Details), Windows: "Show more options" native menu.

Result (2026-11-06, builds and clippy clean for Linux and Windows; nothing tested by hand yet):
- Clipboard (`app/clipboard.rs`): Cut (Ctrl+X), Copy (Ctrl+C), Paste (Ctrl+V) and "Paste into folder" through the
  platform's file lists (Explorer/Nautilus/Dolphin formats), read and written on workers; paste starts a copy or
  move operation, cut items are faded in every window and can be pasted once (the clipboard is emptied, like
  Explorer). Ctrl+C/X/V (and Shift+Del on Windows) reach the commands as keys unless a text field has the keyboard
  (`runner`: egui-winit's clipboard shortcuts are switched per key event) – this also fixes Shift+Del on Windows.
- Context menu (`app/context_menu.rs`) from the command registry: items (Open in bold – Open in new tab – Cut, Copy,
  Paste into folder, Copy path – Rename, Delete – Folder color – Show more options, Properties) and free space
  (View, Sort by, Refresh – Paste, New, Copy path – Favorite). New commands: Sort by (key, ascending/descending),
  Paste into folder, Show more options. Windows: Shift+right-click opens the system menu directly.
- Drag & drop (`drop.rs`, `app/dnd.rs`, `list/drag.rs`): dragging the selection in the list is an egui payload; drop
  targets are folder items, the list background, tabs (hovering 0.6 s shows the tab), sidebar entries and
  breadcrumbs; each asks `drop::offer` and is highlighted. Effect rule like Explorer: Ctrl copies, Shift moves,
  otherwise move on the same drive (longest matching drive/network location) and copy to another; never into a
  dragged folder or its own folder (Ctrl there duplicates). A badge next to the pointer says "Move to Documents ·
  3 items". Escape cancels. Leaving the window hands the drag to the system (`DndWindow::start_drag`); egui gets a
  synthesized button release.
- Platform (`filemar-platform/src/dnd.rs`, `Platform::attach_dnd`, `show_native_menu`): the app answers the system
  drop target with the effect of the frame's target (one frame later). Windows (`windows/dnd/`): own `IDropTarget`
  replaces winit's (position, Ctrl/Shift/Alt, Explorer drag image via `IDropTargetHelper`); a move into filemar
  reports "no effect" to the source so it never deletes the originals (filemar moves them itself); drag out with
  `SHDoDragDrop` and Explorer's own data object on an own OLE thread (`AttachThreadInput`), so the windows keep
  rendering. Native context menu (`windows/context_menu.rs`) on an own STA thread with a hidden owner window
  (`IContextMenu2/3` submenus). Linux/Wayland (`linux/dnd/`): own `wl_data_device`, `wl_seat` and `wl_pointer` on
  winit's connection (`wayland-backend` `client_system`, shared per display, own dispatcher thread); drop in reads
  `text/uri-list` as soon as the drag enters; drag out offers `text/uri-list` + `x-special/gnome-copied-files`.
  X11: drops come through winit (`DroppedFile`, no hover feedback); dragging out is not possible (winit's
  connection holds the pointer grab).
- Done later (open-items pass): the Menu key / Shift+F10 open the context menu at the cursor item; what a paste or
  drop copied or moved is selected in the lists showing the target folder; Windows virtual files (Outlook
  attachments and mails, RDP; `windows/dnd/virtual_files.rs`): `FileGroupDescriptorW` + `FileContents` as memory
  block, stream or storage (.msg) are written to filemar's own temporary folder (`%TEMP%\filemar-<pid>-<random>\virtual-<n>`, removed at exit) on drop or paste and copied from there
  (builds and passes clippy, not run). Still open: X11 drag out (GPUI's X11 backend has no drag source), the manual
  Windows tests and Nautilus/Dolphin on Hyprland; between filemar windows was checked headless.

### Phase 9 – Feature tier
Dual pane, preview pane (text, image, Markdown, JSON; Windows preview handlers optional), quick look, filter (Ctrl+F),
search in subfolders, full-text search, quick filter chips, batch rename dialog with live preview, ZIP as folder,
command palette, properties dialog (with SHA-256 on click).

Result (2026-11-06, builds and clippy clean for Linux and Windows; only a start-up smoke test, nothing tested by hand):
- Shared GPU device (open point of phase 6): one GPU probe per process (`runner/renderer_switch.rs`, `Renderers`);
  all windows share one wgpu device (created from the event loop's display handle, so no window is kept alive by it),
  each window has only its own surface and egui-wgpu renderer; once the GPU is known, new windows start on it.
- Search box (`find/`) at the right end of the navigation bar with three scopes: filter this folder (per keystroke,
  substring or `*`/`?`), search subfolders by name and search file contents (after 250 / 450 ms or Enter); Esc clears,
  Down moves into the list. Ctrl+F, Ctrl+Shift+F, Ctrl+Shift+I. Quick filter chips (kind, size, date modified, file
  type) slide in below the bar while the box is used or a filter is active; active chips show their value and a
  remove button; the summary says "12 of 340 items" / "Searching … 120 results" with Stop.
- Search results (`list/search.rs`): streamed from a worker into the list (hits in batches, folders interned), with
  the "Folder" and, for full-text search, "Match" columns; every item keeps its folder (`FileList::item_path`) so
  open, rename, copy, drag and icons work; leaving the search shows the folder from the list's cache at once.
  Core: content hits carry their metadata; `Column::Folder`/`Column::Match`.
- Preview pane (Alt+P, resizable, width saved) and quick look (Space, arrows move on, Enter opens, Esc/Space close)
  in `preview/`: images (own decoder, size caption), text, JSON (pretty-printed, colored) and Markdown (headings,
  lists, quotes, code); other files show the system thumbnail if there is one. One worker per preview always takes
  the newest request.
- Properties (Alt+Enter, `dialogs/properties.rs`): type, location, size with exact bytes, contents of folders counted
  on a worker, dates, attributes; for one file SHA-256 on click (progress, cancel, copy, compare with a pasted hash).
  SHA-256 is an own implementation in core (`hash.rs`, checked against the FIPS vectors) because `sha2` could not be
  downloaded in this session – replace it with the `sha2` crate if speed matters.
- Batch rename (F2 with several items, Edit → Rename multiple, `dialogs/batch_rename.rs`): find/replace (regex, case,
  all), "Apply to" name/extension/both, pattern with `{name}` `{n}` `{date}` `{today}`, counter, case; live preview
  with problems marked; "Rename 8 items" runs on a worker, one undo step; the options are remembered per window.
- ZIP as folder (`archive.rs`, loader): `.zip` files open like folders (read-only: no rename/delete/new/paste/cut/
  drag, no watcher); opening or copying items inside extracts them to a temporary folder first. Extract here,
  Extract to … (dialog with the target prefilled), Compress to ZIP – on workers, undoable, results selected.
- Quick jump (Ctrl+P): tabs, favorites, pinned and recent folders and all commands; a typed absolute path or `~/…`
  opens with Enter. Ctrl+Shift+P stays commands only.
- Second list (Ctrl+Shift+D, `app/second.rs`): right of the tab's list with its own navigation bar, history and
  context menu; the list clicked last has the focus (accent line) and gets the commands and keys; F5/F6 copy/move
  the selection to the other list's folder (while it is shown F5 is not Refresh); saved per window in the session.
- Done later (open-items pass): nested ZIPs (`archive::resolve_nested`: outer archives extracted to a cache, only
  the innermost stays virtual); dragging ZIP items (extracted on a worker when the drag starts; dropped inside
  filemar or dragged out as copies, waiting for the extraction if needed); search results follow filemar's own
  changes (a rename changes the hit in place, finished operations recheck the hits and remove gone ones, cut hits
  are faded); Tab / Shift+Tab switch between the two lists (taken out of egui's input by the runner, accent line on
  the focused list). Fixed then: any widget with egui focus (e.g. a button reached with Tab) counted as typing and
  disabled Del, F2, Enter, the arrow keys and Ctrl+C/X/V – now only text fields (and shells for the clipboard)
  count. Still open: Windows preview handlers (optional, needs testing on Windows); external changes in searched
  subfolders (only filemar's own operations are followed).

### Phase 10 – Embedded terminals
`egui_term`: shell as tab or split beside/below (resizable), multiple per tab, restart, restored with the session,
default shell toggle (Ctrl+\`); available shells detected per platform.

Result (2026-11-06; `egui_term`/`alacritty_terminal` could not be downloaded (no network), so the terminal is an
own implementation – smaller, and drawn with the same row cache rules as the rest of the UI):
- Emulator in core (`terminal/`): `vtparse` splits the byte stream; grid with scrollback (10,000 lines; a row that
  enters it keeps only its cells up to the last one that is not blank, review 4.7), alternate screen, scroll regions, wide characters, DEC line drawing, SGR with 16/256/
  true colors, cursor shapes, bracketed paste, mouse reporting (1000/1002/1003, SGR 1006), DSR/DA replies, OSC 0/2
  title and OSC 7 working folder. Key, mouse and paste encoding (xterm) in `terminal/input.rs`. No reflow on resize.
- Platform: `Platform::shells()` (Linux: `$SHELL` + `/etc/shells`; Windows: PowerShell 7, Windows PowerShell,
  Command Prompt, Git Bash, WSL) and `spawn_shell()` – Linux PTY via rustix (`setsid` + controlling terminal, hang-up
  of the process group on close), Windows ConPTY (waiter thread closes the console when the shell exits).
- UI (`terminal/`, `app/terminal.rs`): per tab any number of shells below or beside the list (own divider, ratio
  saved), or a shell tab; strip with one pill per shell (title from the shell, close, middle click), "+" (right
  click: choose shell), arrangement and hide buttons. Shells start when first shown, restart in their folder, are
  restored with the session and keep running when their tab moves to another window (parked between windows).
  Keyboard goes to the focused shell except Ctrl+Shift combinations, Ctrl+Tab, Ctrl+` and Alt+F4; Ctrl+C copies a
  selection, else interrupts; Ctrl+V / Ctrl+Shift+V paste; Shift+PageUp/Down and the wheel scroll the history
  (arrow keys in full-screen programs). Selection by drag, double click (word), triple click (line).
- Shell menu: Show shell (Ctrl+`, also by key position on layouts without a backtick key), New shell, New shell tab
  (Ctrl+Shift+`), Open shell / Open shell as tab / Default shell per detected shell, Shells below the list, Shell
  follows folder (`cd` on navigation, not while a full-screen program runs), Restart, Clear scrollback, Move shell to
  new tab, Close shell. Navigating in a shell tab changes the shell's folder.
- Runner: AltGr text on Windows (reported as Ctrl+Alt, dropped by egui-winit) now reaches text fields and shells;
  `ViewportCommand::RequestPaste` is served (clipboard text as a paste event).
- Done later (open-items pass): bold text (drawn twice, one pixel apart – the monospace font has no bold face);
  reflow on resize (`terminal/reflow.rs`: wrapped lines are joined and wrapped again, primary screen only; lines
  that fit keep their rows, history rows may stay shorter than the width, ~1.5 ms for 10,000 lines); "Move shell to
  folder tab" (the tab of its folder, else the neighboring folder tab, else a new one); Windows: "Restart filemar as
  administrator" (session saved, the elevated process waits for this one with `--wait-instance`, tabs come back)
  and "Open shell as other user …" (own console, `runasuser`) – hidden where the platform cannot
  (`commands::set_platform`, `Command::shown`). Windows part builds and passes clippy, not run.

### Phase 11 – Settings, help, language
Settings window (categories + search across pages), editable keyboard shortcuts, autostart with the OS, German translation.

Result (2026-11-06; builds and clippy clean for Linux and Windows, start-up smoke test only):
- Settings window (`prefs/`, Tools → Settings, Ctrl+,): modal with a page list (General, Appearance, Files and
  folders, Shell, Windows and tabs (until 2026-11-13: Windows and tray), Keyboard shortcuts, About filemar) and a search box across all pages – while
  searching, page titles and section headings appear only above matching rows (`prefs/rows.rs`). Changes apply at
  once (no OK/Cancel), every window follows. Themes as preview cards (System half light, half dark); labels of
  choices that are also commands (themes, views, sort keys) come from the registry. Renderer and single instance
  say "after restart"; the tray icon is created / removed live (`runner::sync_tray`).
- Keyboard shortcuts page (also F1): every ready command by menu; click a key cap and press the new keys (Esc
  cancels), conflicts name the other command and can take its shortcut over, letters/digits need Ctrl or Alt;
  reset per command or all; fixed keys (Alt/F10, type-ahead, F5/F6, middle click) listed below. Overrides are stored
  as `settings.shortcuts` (command id = `Debug` of `Cmd`, e.g. `View(Details)` → "ctrl-shift-6", GPUI's keystroke notation since 2026-11-08);
  `commands::keymap` holds the shortcuts in effect for the process, menus/tooltips/palette read it, and shortcut
  texts are localized ("Strg+Umschalt+T"). Help → About opens the About page (version, platform, renderer,
  settings folder).
- Autostart: "Start filemar when you sign in" reads and sets the OS entry on a worker (`prefs/autostart.rs`).
- Language: core `i18n` – `t("English text")` / `tf!("{} of {} items", a, b)`, German tables by area in
  `i18n/de/*.rs` (~500 entries, keyed by the English wording, fallback English), switchable live; "" follows the OS
  (`Platform::ui_language`: Windows display language, Linux `LC_ALL`/`LC_MESSAGES`/`LANGUAGE`/`LANG`). Numbers use
  German separators in German. Fixed at creation (not switched live): tray menu, titles of running operations.
- Done later (open-items pass): "Tab groups" page (the window's groups in bar order: name and color live, order,
  ungroup, close, new group with a tab of the current folder) and "Back up settings" on the about page (export to a
  file, import from one – `Settings::export` / `Settings::import`, tested). Custom commands come with phase 13,
  the updates page with phase 12.
- Also done then: the commands registered since phase 4 but not implemented – Open with … (Windows: system dialog;
  Linux: own dialog with the desktop entries, default first), Run as administrator (Windows), Open in system file
  manager, Calculate folder sizes (sizes appear in the Size column folder by folder, `list/folder_sizes.rs`).

### Phase 12 – Updates and packaging
- Windows: ZIP with `filemar.exe` + SHA-256 manifest, self-update from a share or https (`self_replace`).
- Releases published on Codeberg (`codeberg.org/dahead/FileMar/releases`) as the update source.
- Linux: tarball and AppImage (`.deb` optional via `cargo-deb`); self-update for AppImage/tarball, none for packages.
- Benchmarks/self-tests (`FILEMAR_BENCH`), comparison with FileMan 0.17 (startup, 100k folder, memory).

Result (2026-11-06; Linux: update flow and self-test run headless, Windows code clippy clean only):
- Core `update`: versions, one manifest per target (`filemar-update-<os>-<arch>.json`, packages `zip` / `tarball` /
  `appimage` with size and SHA-256 of package and program), sources (Codeberg's latest release via the Forgejo API
  plus the user's shares / web folders, the newest wins), unpacking (ZIP, own minimal tar reader + `flate2`), swap
  with `<program>.old` and rollback, cleanup at the next start. Tested.
- Platform: `installation()` (Windows: the exe; Linux: `$APPIMAGE`, a tarball folder, or `None` under `/usr`,
  `/nix`, … = package manager), `download()` (WinHTTP with automatic proxy / curl or wget – `ureq` + rustls was
  dropped because `ring` needs a C compiler and would break the cross-target clippy checks), `memory_usage()`.
- App: checking thread (20 s after the start, every 4 h, Help → Check for updates), Settings → Updates (state,
  notes, Update now with progress and cancel, skip version, restart, extra sources), status bar entry in every
  window, Request::InstallUpdate (swap, start with `--wait-instance`, quit); a restart always restores the tabs.
- Packaging (`docs/releases.md`): `scripts/deploy.sh` (tarball, AppImage with appimagetool, `.deb` with cargo-deb),
  `scripts/deploy.ps1` (ZIP), `scripts/publish.py` (Codeberg release via API with `CODEBERG_TOKEN`, or a share;
  packages first, manifest last).
- Self-test `FILEMAR_BENCH=<log>` (`docs/bench-mode.md`): start, 100k folder (new tab, tab cache), sort, filter,
  frames, memory; quits without saving. First Linux numbers: first frame 27 ms, 100k first rows 9.8 ms (cache
  2.9 ms), sort/filter frame ~3.5 ms. Memory is high (219 MB after start, 566 MB with seven 100k tabs) – worth a
  look in phase 13. The comparison with FileMan 0.17 needs a Windows run (procedure in the doc).

### Phase 13 – Further features
Copy path variants, network comfort, compare folders, disk usage treemap, saved tab sessions, Git status, permissions
view, file version/signature (Windows), custom commands, more preview formats, recent files, tab preview, pinned tabs.

Result (2026-11-06; Linux checked in the headless sway, Windows code clippy clean only):
- Copy path as (Edit menu, context menu): name, folder path, quoted (`"…"` on Windows, POSIX quoting on Linux),
  file URI, forward slashes (Windows); core `copy_path`. Copy SHA-256 of the selected files (one: the hash; several:
  `sha256sum` lines).
- Pinned tabs: icon-only, always left, no close button, never in a group, kept by "Close other tabs" / "to the
  right"; tab context menu and Tabs → Pin tab; saved in the session. Tab preview: a hover card with name, path,
  group, and – once read – the item count and the first items.
- Tab sessions (Tabs → Tab sessions …): save the window's tabs under a name; open in a new window, add to the
  window, or replace its tabs (they can be reopened); update, rename, delete with undo.
- Recent files: files opened from filemar are remembered (session), Go → Recent files … (Ctrl+Shift+O) and quick jump.
- Custom commands (Settings → Custom commands, Tools menu, context menu, command palette): core `custom_commands`
  with placeholders filled per argument (`{paths}` alone = one argument per item, no quoting needed), `%VAR%` /
  `$VAR` / `~`, file types, files/folders, once per item, run as administrator (Windows); `Platform::launch`
  (Windows: ShellExecute with PATH/PATHEXT lookup; Linux: spawn, documents/URLs via xdg-open).
- Properties: owner and group; Unix permissions as check boxes (changed on a worker); Windows: access list, version
  resource (file/product version, description, company, copyright) and the Authenticode signature checked offline
  (`Platform::file_details`).
- Git status: `git status --porcelain -z` on a worker after every load, refresh and watcher change (core `git`
  parses it); Git column (M, A, U, D, R, C, !) shown only in repositories, folders show the strongest state below
  them; branch and ahead/behind in the status bar. `Platform::run_capture` runs tools without a console window.
- Compare the two lists (View menu): bars for only here / newer / older / different, same items faded, totals in
  the status bar, Edit → Select differences (then F5 copies them across); recomputed when either list changes.
- Disk usage (Tools): scan on a worker (core `disk_usage`: folders plus the 24 largest files per folder, the rest
  summed), squarified treemap three levels deep, click to zoom, path to go back up, "Show in list".
- Preview: folder contents, ZIP contents, CSV/TSV as aligned tables, hex dump for other binary files, light syntax
  highlighting for source code (comments, strings, numbers, keywords).
- Network comfort: a monitor re-reads the network drives / mounts at start, every 90 s and after changes, checks all
  in parallel with a 2.5 s limit (a hung server never blocks), reconnects remembered drives whose server answers;
  the sidebar grays out unreachable ones with a red mark, opening one shows a message instead of hanging; sidebar
  Reconnect / Disconnect; Windows: Tools → Map / Disconnect network drive (system dialogs).
- Memory (open point of phase 12), measured headless on Linux with the release build: the ~215 MB after start are
  mostly the GPU driver libraries loaded by the GPU probe (Vulkan ICDs incl. Mesa's LLVM, ~260 MB RSS file-backed)
  – unavoidable while the GPU renderer is used; a CPU-only start is ~105 MB RSS. mimalloc holds ~63 MB there with
  only ~17 MB live: purging freed memory at once (`purge_delay = 0`) cuts the end of the self-test from ~560 MB to
  ~465 MB but makes sort/filter frames 25–40 % slower, so it was not taken (performance first).
- Done later (open-items pass, 2026-11-07): the shared GPU device is dropped once no window renders with it
  (`Renderers::release_unused`, checked after the probe switch, opening and closing windows) – e.g. a real GPU whose
  driver cannot present to the compositor's windows (headless sway: Radeon 760M, pixman). The Vulkan ICDs are
  unloaded; RADV's `libLLVM` stays mapped (LLVM cannot be unloaded, ~80 MB clean file pages the kernel can drop).
  Windows hidden in the tray keep the GPU: egui-wgpu's textures have no `COPY_SRC`, so they cannot be read back for
  the CPU renderer.
- `scripts/headless.sh`: `FILEMAR_HEADLESS_BIN` runs another binary (e.g. the release build).

### Phase 14 – Feature list gaps
Everything in `docs/fileman-features.md` that phases 1–13 did not cover yet (audit of 2026-11-06):
- Command toolbar like FileMan's (in the navigation bar row): New ▾ (folder, text document, tab, window), cut, copy,
  paste, rename, delete, Sort ▾, View ▾, custom command buttons, quick filters, favorite and hidden-items toggles,
  shell button with its menu, settings.
- Keyboard: second shortcuts (Ctrl+F4 close tab, Ctrl+E / F3 filter, Ctrl+K quick jump, Alt+D / F4 address bar,
  Ctrl+R refresh), focus cycle with F6 (address bar → filter → sidebar → file list → shell), Shift+F11 cycles
  window → full screen with tab bar → full screen with the current tab only.
- Open and run: open in new window, open file location (search results), open in terminal (Windows Terminal /
  the desktop's terminal emulator), create shortcut (Windows `.lnk`, Linux symbolic link).
- Copy hash / Properties hash: algorithm setting SHA-256, SHA-1, MD5, SHA-384, SHA-512.
- Custom commands optionally as toolbar buttons (with the program's icon), in the command toolbar.
- Sidebar: import pinned folders from the system (Explorer Quick Access on Windows, GTK bookmarks on Linux).
- Replace the system file manager: open folders with filemar by default (setting).
- Window: colored window border, resize grip in the status bar.
- Fast exit (windows disappear at once, shells terminated together, watchdog after 4 s, slow exits logged to
  `exit.log`), `FILEMAR_TRACE=<log>` startup/exit timestamps, `FILEMAR_THEME_SHOTS=<folder>` theme screenshots,
  `FILEMAR_BENCH_ONLY=…` with more self-test scenarios.
- Found later: "This PC" (drives with their state as a folder of its own) and browsing a server's shares
  (`\\server`) – both missing.

Result (2026-11-06; Linux checked in the headless sway, Windows code clippy clean only):
- Command bar (`toolbar/` draws, `app/toolbar.rs` decides): line glyphs that follow the theme, New / Sort / View
  drop-downs from the registry (check marks as in the menus), edit buttons enabled like the commands, custom
  command buttons ("Show as a button in the command bar", program icon or name), quick filter button (keeps the
  chips bar open), favorite and hidden-items toggles, shell button with the Shell menu, settings. New, Sort and
  View drop their labels below 720 px.
- Alt alone opens the menu bar again: the modifier events are walked in order (a quick tap arrives within one
  frame, so the state at the end of the frame never showed it).
- Keyboard: second shortcuts (`commands::ALIASES`, active while the command keeps its default), F6 / Shift+F6
  focus cycle (address bar → filter → navigation pane → list → shell; the navigation pane got keyboard navigation:
  arrows, Page, Home/End, Enter, Esc), Shift+F11 window → full screen → full screen with the current tab only.
- Open in new window, open file location (search results), open in terminal (`Platform::open_terminal`: Windows
  Terminal or PowerShell; `$TERMINAL`, xdg-terminal-exec or a known terminal with its working-folder option),
  create shortcut (`Platform::create_link`: `.lnk` via IShellLink, symbolic link on Linux).
- Hash algorithm setting (SHA-256, SHA-1, MD5, SHA-384, SHA-512) for Copy hash and Properties; SHA-2 from
  RustCrypto `sha2` (CPU SHA instructions) instead of the own implementation, SHA-1 from `sha1_smol`, MD5 `md-5`.
- Settings → Files and folders → Pinned folders: reorder, unpin, import (`Platform::system_pinned_folders`:
  Explorer's Quick access items offering the verb `unpinfromhome`, else all of them; GTK bookmarks).
- Settings → General → "Open folders with filemar" (`Platform::set_default_file_manager`): HKCU Directory/Drive
  shell verb with the previous default kept; `inode/directory` in `mimeapps.list` plus a desktop entry if none is
  installed. Autostart and this switch share `prefs::autostart::OsSwitch`.
- Window frame: Windows 11 DWM border in the active tab's folder color (`WindowChrome::set_border_color`), else a
  1 px border painted by filemar; resize grip in the status bar corner; the status bar moves the window (double
  click maximizes).
- Diagnostics (`trace.rs`, `docs/bench-mode.md`): exit hides the windows first, watchdog after 4 s, slow exits in
  `exit.log`; `FILEMAR_TRACE`; `FILEMAR_THEME_SHOTS` (CPU renderer frame copy, `Renderer::capture_next_frame`);
  `FILEMAR_BENCH_ONLY` with command scenarios and a subfolder search.
- Open: "This PC" and `\\server` share lists need virtual folders whose items are not `folder + name`
  (the list builds every path that way) – a design decision for the next step. Seen on the side: in the light
  themes the Linux folder icons of a light icon theme are hard to see.

### Phase 15 – Bugs, polish, virtual folders
Todo list from the user's report (2026-11-07, Linux) plus the leftovers of phase 14. FileMan (`../fileman`, still at
6d7ce24 – FEATURES.md unchanged) was the reference.

Bugs:
- [x] Thumbnails stopped part-way: thumbnails now have their own queue and worker threads, a panicking request is
  answered with "no image" (release builds unwind instead of abort). Linux creates missing thumbnails with the
  desktop's thumbnailers (`*.thumbnailer`: ffmpegthumbnailer, glycin, gsf-office; 15 s limit) and stores them in the
  shared `~/.cache/thumbnails` with the standard's tags, failures in `fail/filemar-<version>/`; Windows already uses
  the shell's thumbnail cache.
- [x] Mouse back/forward buttons (X1/X2) run Back/Forward (after the panels, so a press over the second list acts
  on it). `tools/vpointer` can press middle/back/forward.
- [x] Space without a selection does nothing (no empty quick look); quick look closes when the selection goes away.
- [x] Second list: both navigation bars share one row (each above its list), own id space; the tab's bar acts on
  the tab's list.
- [x] Moving tab groups: drops follow the pointer (a wide group can go before the first tab), the drag ghost keeps
  the group color, moving to another window keeps a group when all its tabs move (also a group's only tab).
  Tests in `tabs/tests.rs`.

Changes:
- [x] Ctrl+wheel / Ctrl+Plus/Minus zoom the current view (icon size per view in `settings.icon_sizes`: details and
  list 16–48, tiles 32–128, medium 32–64, large 64–256 px; rows and cells grow along). Deliberately different from
  FileMan, which cycles the views.
- [x] Dialogs: `theme::dialog_frame` (outline, shadow, 24 px padding) for every modal.
- [x] Custom commands page: "Add command" and the list first, compact rows, short help and placeholder chips below.
- [x] Tab color: tab menu "Folder color" (FileMan does the same: tabs show their folder's color).
- [x] Tab groups: naming dialog (name + color) when creating and for "Rename group", chip menu "Move group
  left/right".

Open from phase 14:
- [x] "This PC" (`::ThisPC`) and `\\server` share lists: core `virtual_folder`; the platform's DirReader lists them
  with items named so that `folder.join(name)` is the real path (absolute drive root / share below the server).
  Read-only, not watched; Up from a drive root leads to This PC, from a share to its server; breadcrumbs start at
  This PC, which also leads the Drives section. Share lists are Windows only (NetShareEnum).
- [x] Light themes: folder icons checked headless with the user's icon theme – clearly visible, nothing to change.

Still open: the move to *another* window from the chip menu (FileMan: "move to another window"), drive labels in
This PC (items show their root path, e.g. `C:\`), Windows runs of shares and shell thumbnails.


### Phase 16 – Remaining FileMan features
Audit of 2026-11-07: `docs/fileman-features.md` (FileMan still at 6d7ce24, unchanged) against the code. Missing:
- [x] Confirmation before closing many tabs at once (from 3 tabs on – close other tabs, tabs to the right, close
  group): Settings → Windows and tabs → Tabs, **off by default** (user, 2026-11-07).
- [x] Group chip menu: "Move group to window" – a new window or another open window ("Window 2", active tab title);
  a group holding every tab of its window merges the window into the target.
- [x] Settings → Tab groups: the groups of *all* windows in tab bar order (rename, recolor, reorder, move to another /
  new window, ungroup, close); other windows' groups change through `Request::TabCmd`.
- [x] Tabs show the folder color as a tinted background as well (inactive tabs outside groups).
- [x] Drive labels in This PC: Windows "System (C:)", Linux "label (/dev/sda1)" (file system label from
  `/dev/disk/by-label`, else the mount folder name).
- [x] Explorer-style command line (FileMan `Shell/ExplorerArgs.cs`): core `launch` parses and resolves it, for
  the first start and for arguments handed to the running instance (the second process resolves, the running one
  gets `--open <folder> <select>` / `--open-file <file>`). The folder's tab is activated if one shows it, else opened
  at the end; Linux checked headless (`/select`, `::{CLSID}`).
  - [x] `/select,<file>` (also `/select <file>`): open its folder and select the file; a drive root is selected in
    This PC.
  - [x] `/e,`, `/root,`, `/n`, `/separate`, `/idlist` are accepted and ignored (`/idlist`'s `:handle:pid` skipped).
  - [x] `shell:` folders (`Platform::shell_folder`: Windows `SHParseDisplayName`; Linux the XDG user folders).
  - [x] `::{CLSID}`: `::{20D04FE0-3AEA-1069-A2D8-08002B30309D}` (and `shell:MyComputerFolder`) opens This PC.
  - [x] `file:///…` URLs (percent-decoded, `file://server/share` → UNC on Windows).
  - [x] Windows: what filemar cannot show is handed to explorer.exe with the unchanged arguments
    (`Platform::hand_off_command_line`); a file opens with its application.
  - [x] Commas and quotes split like Explorer does (Windows reads the raw command line, `Platform::raw_command_line`).
- [x] "Open folders with filemar" (`windows/default_fm.rs`) also registers `CLSID\{20D04FE0-…}` (This PC, e.g. the
  desktop icon) with `"::{20D04FE0-…}"` as argument, like FileMan. Windows: clippy clean, not run.
- [x] Quick look with Windows preview handlers (FileMan `Interop/PreviewHandlerHost.cs`): types with a registered
  `IPreviewHandler` (PDF, Office, mail, …; looked up like Explorer: extension, ProgID, system file associations,
  perceived type) show in a native child window over quick look's preview area (`Platform::attach_preview_host`,
  `windows/preview_host.rs`). Order as in FileMan: images and known text types stay filemar's own, then the handler.
  The handlers run on an own STA thread with a message loop (out of process first, like Explorer), so starting one
  never blocks the UI; only the newest request is loaded; the window appears once quick look is fully open and the
  list keeps the keyboard focus. The preview pane keeps its own previews. Windows: clippy clean, not run.
- [x] Tabs between separate filemar processes (user, 2026-11-07: yes, built anew in Rust). Every process is a peer
  (`filemar_platform::peers`: own local socket per process id, marker file in `<config>/peers`; `runner::peers` the
  JSON protocol). Other processes' windows are listed in "Move tab to window" (new submenu) / "Move group to window"
  and the settings' group page; a tab drag over another process' window shows the gap there and lands in it
  (window positions known: Windows, X11), or the target takes the tabs from the source (Wayland: the tab MIME type
  names the source process, `DndEvent::TabsOver/TabsDrop { from }`). Processes announce start, exit and window
  changes; undeliverable tabs open in a new window. A process started while another runs (single instance off) is
  not part of the session (like FileMan): one window, the session is neither restored nor saved. Linux checked
  headless (menu move and Wayland drag between two processes); Windows clippy clean, not run.
- [x] Settings → Files and folders → Scroll speed: rows per mouse wheel notch (1–10, default 3 like Explorer; was
  egui's fixed 40 points ≈ 1.4 rows). Touchpads keep scrolling by their own distance.
- [x] Zoom goes further: details/list up to 96 px, tiles 256, medium icons 128, large icons 512 px. The thumbnail
  cache counts in 256 × 256 px units, so large thumbnails cannot take several hundred MB.
- [x] Self-test scenarios FileMan has (user, 2026-11-07, done the same day): `FILEMAR_BENCH_ONLY=fileops, groups,
  sessions, rename, zip, typeahead, network, shell, show, windows, exit` – functional checks with `OK` / `FAILED`
  lines (`bench/check.rs`, `bench/checks/`, `docs/bench-mode.md`). All pass on Linux (headless sway, debug and
  release). They found and fixed: a loaded tab session showed its first tab instead of the saved active one,
  Shift+F10 toggled the menu bar instead of opening the context menu, Esc did not end a type-ahead input,
  systemd-homed's fallback shell was offered as a shell. The network offline checks need a network drive or mount
  (none on the test machine); Windows: clippy clean, not run.

Open items done after the phase (2026-11-07): the shared GPU device is released when no window renders with it
(phase 13 entry), the self-test scenarios above, and the CPU rasterizer vendored as `crates/filemar-egui-software`
and parallelized on an own rayon pool (headless sway, release, CPU renderer, 2560 × 1600: details frame 4.2 → 2.1 ms,
toggling panes 9.8 → 5.0 ms, settings window 11.4 → 7.3 ms; 1600 × 1000: 1.5 → 0.8 ms; identical pixels; memory
at the end of the bench within its spread, 302–352 → 340–348 MB). Benchmarks on the user's hardware pending.

Done before the phase started (user report of 2026-11-07): View → Status bar (hide it), section cards and aligned
help texts in the settings, a visible resize grip, 40 px free title bar left of the tabs, shell tabs without command
bar, shell strip (single shell) and search box (address bar full width), "Reduce motion: Automatic" keeps the
functional animations on software rendering (tab bar at 20 frames/s; egui's menu/collapse effects off).


### Phase 17 – GPUI and a 100 MB memory limit (done on Linux; Windows build and numbers pending)
User decision of 2026-11-07; the GPUI part was started by the user on 2026-11-07 and finished on 2026-11-08.

- [x] **UI toolkit: from egui to GPUI** (2026-11-08). The GPUI app grew in its own crate next to the egui app (own
  cargo workspace during the port: `gpui_web` pins `unicode-properties = "=0.1.3"`, egui needed `^0.1.4`), ported
  by area in parallel (list, tabs/navigation/windows, dialogs/settings, preview/terminals, file operations, then
  search/dual pane, process level, self-test) and then replaced the egui app: it is `crates/filemar` again, in the
  main workspace; `crates/filemar-egui-software`, the winit runner, the CPU/GPU renderers and the
  egui/wgpu/winit/softbuffer dependencies are deleted. Conventions: `docs/gpui-port.md`.
  - GPUI renders through a GPU API only (Linux Vulkan, Windows DirectX 11; software adapters WARP / llvmpipe where
    there is no GPU). The renderer setting (`Settings::renderer`) stays in the file but has no UI.
  - Not checked yet: the Windows build and run (GPUI cannot be cross-checked from Linux; WARP speed on the VM),
    the tray icon, quitting while file operations run, tab drags between processes (X11/Windows only: Wayland has
    no window positions), Windows-only paths (preview handlers, native menu, `start_file_drag`, network dialogs).
  - Differences from the egui app: windows hidden to the tray are closed and reopened with their state (GPUI cannot
    hide a window); no theme screenshot mode (`FILEMAR_THEME_SHOTS`: GPUI cannot capture its frames) and no
    screenshots in the self-test; window geometry in the session is in logical pixels.
  - Platform leftovers from the egui runner removed (2026-11-08, before the Windows build): `Platform::attach_dnd`
    with the Linux `linux/dnd/` module (Wayland data device on winit's connection, X11 stub) and the Windows OLE
    drop target, `Platform::attach_chrome` with the Windows window subclass (snap layouts: GPUI's
    `WindowControlArea::Max` does it; the DWM border color stays in `windows/border.rs`), the peer request
    `TakeDragged` and the status bar's renderer label. `start_file_drag` reports the end through
    `dnd::DragEnded`. To check on Windows: snap layouts on the maximize button, drops from Explorer and Outlook.
  - First release self-test numbers (headless sway on llvmpipe, indicative only): first frame 91 ms, 100k folder
    first rows 46 ms (new tab 20 ms, tab cache 2.2 ms), sort 1.9 ms, filter 2.8 ms, details frame 1.4 ms.
- [x] **Memory: at most 100 MB RAM per instance with minimal settings** (no thumbnails, no effects / animations).
  Done on Linux 2026-11-08 (headless sway, llvmpipe, release, default self-test with 7 tabs of the 100k folder,
  thumbnails on): own memory 12.5 MB after start, 30 MB at the end; private memory (driver included) 86 / 96 MB,
  RSS 343 / 352 MB. Before: private 134 / 308 MB, own memory 87 MB at the end even after the allocator fix.
  Not measured yet: Windows (WARP on the VM is not representative; the user's hardware).
  The egui self-test ended at 300–350 MB (7 tabs with 100k folders). The GPUI self-test (release, 2026-11-08): private
  memory 81–86 MB after start, 258 MB at the end (RSS 337 / 519 MB). Steps:
  - [x] Define the measurement first: scenario (start, a few folders, a 100k folder, tabs; thumbnails off, reduce
    motion on). **The limit is the application's own memory, not the GPU driver** (user, 2026-11-07): the driver's
    libraries and its allocations do not count. Number: the process' private memory (Linux `RssAnon`, Windows
    private working set) without the driver's share, cross-checked with the allocator's bytes in use; add it to the
    self-test as a budget check that fails > 100 MB (and log the full RSS next to it).
    Done in the GPUI self-test (2026-11-08): "Private memory after start / at the end" lines
    (`Platform::private_memory`) with `OK` / `FAILED` against 100 MB, the RSS beside them, and a summary line.
    Refined the same day: the budget line is **own memory** = what mimalloc holds (`allocator::own_memory`; Linux:
    resident pages of its `[anon:mimalloc]` mappings, Windows: its committed memory, exact there). The driver and
    the C libraries use glibc `malloc` / the process heaps and are left out (`mallinfo2` was tried and dropped: its
    arena figure counts untouched reserves and exceeded the private memory). Cross-check: a dhat heap profile
    (feature `dhat-heap`, `scripts/dhat_top.py`) agreed with the figure. The default run stays heavier than the
    scenario (7 tabs of 100k, settings as configured).
  - [x] Find where the memory goes (dhat + smaps, `load` run with 6 tabs of 100k): allocator retention was the
    biggest share – mimalloc purged freed memory only after 1 s, and with THP `always` its arenas were backed by
    2 MiB pages (private 308 MB vs 93 MB live heap). The live heap was ~12 MB per 100k listing (72-byte items,
    two name arenas, order and view vectors), times six tabs; llvmpipe holds ~65 MB of the private memory itself.
  - [x] Cut it: mimalloc purges after 10 ms (`allocator.rs`), no transparent huge pages for the process
    (`Platform::limit_memory`, Linux `PR_SET_THP_DISABLE`); `FileItem` 72 → 56 bytes (one arena: name followed by
    its lowercase form, 16-bit lengths, unused `ext_start` gone); a process-wide budget of 32 MB for listings not on
    screen (`list/budget.rs`: folder caches and background tabs, least recently shown first; a background tab keeps
    folder, selection and scroll position and reads the folder again when shown; self-test `memory`).
  - [x] Keep the performance targets of §1.4: criterion on this Linux machine (no baseline file for it yet) against
    the previous commit: sort ±3 %, filter −6…−20 %, enumerate 100k −13 %; self-test timings unchanged. Windows
    benchmarks: the user's hardware.


### Phase 18 – Port losses and FileMan gaps (done 2026-11-08)
Audit of 2026-11-08: the GPUI app against the egui app (`3692785`) and `docs/fileman-features.md` (FileMan still at
6d7ce24, unchanged). Worked through in the order below (user, 2026-11-08). Windows parts follow FileMan's code and
are tested by the user later; the GPUI crate cannot be built for Windows from Linux. Phase 17's Windows build and
numbers stay open as well.

A. Lost in the GPUI port (the egui app had it):
- [x] Mouse back/forward buttons (X1/X2) run Back/Forward (egui `app/keyboard.rs` `side_buttons`; after the panels,
  so a press over the second list acts on it).
- [x] F2 / Rename with several items opens batch rename (`app/list_glue.rs` only handles one item; context menu and
  command bar hit the same path). Add a self-test that goes through `Cmd::Rename`.
- [x] Settings → Scroll speed (`settings.scroll_lines`) is applied again (`list/canvas.rs` hard-codes 3 lines).
- [x] "Reduce motion: Automatic": detect a software adapter (WARP / llvmpipe), tab bar animations at 20 frames/s
  (`theme::metrics::LOW_FRAME_RATE_INTERVAL`, unused), no menu/transition effects – as the help text promises.
- [x] Open in new window opens the *selected* folders (now the shown folder, `app/commands.rs` comment).
- [x] Custom command buttons in the command bar: program icon, disabled when the command does not apply to the
  selection (egui `custom_applies`).
- [x] Selectable values in Properties (location, sizes, dates, owner) and in operation errors.
- [x] Tooltips: full text of truncated settings labels, path of each tab in "List all tabs".
- [x] Windows: DWM border in the folder color (`Platform::set_window_border_color`, `Capabilities::system_border`),
  dropping virtual files (RDP, Outlook attachments: `Platform::accept_virtual_files` puts a target in front of
  GPUI's, which offers them as `CF_HDROP` paths in a temporary folder and writes them on the drop). Windows: clippy
  clean, not run.
- [x] File operations panel movable and resizable (egui window), not pinned bottom right.
- [x] "Items from several folders cannot be renamed together." when batch rename gets search results from
  several folders (now silently nothing).

B. FileMan features missing or partial:
- [x] Tab sessions save each tab's shells and its current view (`saved_tabs` uses `Tabs::bundle()` without
  `terms.save`; `tab.view` is not updated after a view change – also affects tabs moved to another window).
  Sorting per tab like FileMan (`TabState.SortKey`, null = the default order from the settings).
- [x] Network drives: This PC grays out unreachable drives with the red X and offers Reconnect / Disconnect;
  re-check on network change (`Platform::watch_network`: Linux netlink route socket, Windows `NotifyAddrChange`),
  not only every 90 s. Not checked with a real network drive (none on the test machine); Windows not run.
- [x] Folder color in the address bar; the sidebar's "Folders" section is called "Quick access" like FileMan's.
- [x] Focus cycle with Tab as well as F6 (FileMan `MainWindow.Input.cs`: Tab outside the shell and the rename box).
- [x] Windows: restore the session after a Windows restart ("Restart apps after signing in"):
  `Platform::register_restart` (`RegisterApplicationRestart` with the restart switch, not after crashes or hangs,
  like FileMan); at the end of a Windows session GPUI quits the app without closing the windows one by one, so
  the quit handler saves every window. Windows: clippy clean, not run.
- [x] Document the deliberate differences (PLAN.md §1.2): zoom changes the icon size instead of cycling the views;
  no separate "System" settings page.
- [x] Shortcuts to folders open directly: `Platform::shortcut_target` resolves `.lnk` (Windows, IShellLink) on the
  open worker; a folder target is shown in the list (in new tabs when several files were opened). Windows: clippy
  clean, not run.
- [x] Favorites for files as well, shown as file rows in the sidebar (FileMan does): "Add to favorites" /
  "Remove from favorites" in the item menu and the Favorites menu (selected files and folders; Ctrl+D stays the
  shown folder, like FileMan); files are `settings.favorite_files`, after the favorite folders; a click opens the
  file, its menu has Open, Open file location, Remove from favorites.

### Phase 19 – File manager basics filemar lacks (after phase 18)
Practical, no overkill (audit of 2026-11-08). Done 2026-11-08; Linux checked headless, Windows parts clippy clean,
not run.
- [x] Recycle Bin / Trash as a folder: list, restore, delete permanently, empty (Windows shell Recycle Bin, Linux
  freedesktop trash with `.trashinfo`). `::Trash` (core `virtual_folder`), items from `Platform::trash_items`
  (the `trash` crate) named as they were and carrying the path of their content in the trash (open, preview, copy
  out work); columns "Original location" and "Date deleted"; Restore, Delete permanently (asked), Empty; in the
  navigation pane after This PC and in the Go menu. Linux checked with an isolated `XDG_DATA_HOME`; Windows not run.
- [x] More archives: open and extract `.tar`, `.tar.gz`, `.tar.xz`, `.tar.zst` like ZIP; extract `.7z`. Pure Rust
  readers (`tar`, `flate2`, `lzma-rust2`, `ruzstd`, `sevenz-rust2`); the archive index is cached per archive (size,
  mtime), so moving between folders of a compressed tar does not read it again. The ZIP module is core `archive`.
- [x] Folder tree in the navigation pane (expandable, like Explorer's): a chevron per folder row, Right / Left on
  the keyboard; subfolders read on a worker and cached, re-read when hidden items are switched; at most 500 per
  folder ("… N more").
- [x] Removable drives: eject / safely remove; Linux: mount and unmount volumes (UDisks2 over `zbus`: Unmount, then
  PowerOff or Eject). Windows: lock, dismount, eject (IOCTL sequence). The network monitor also re-reads the drives
  and the mountable volumes, woken by `Platform::watch_volumes` (Linux `POLLPRI` on mountinfo, Windows drive letter
  mask); not mounted volumes are gray rows in the pane that mount on click. Not checked with a real stick (none on
  the test machine); Windows not run.
- [x] Select by pattern (`*.jpg; *.png`) and deselect by pattern (Edit menu, live match count).
- [x] Paste as link (symbolic / hard link; Edit → Paste special), Alt or Ctrl+Shift drag creates a symbolic link.
  Windows symbolic links need Developer Mode or elevation (the error says so).
- [x] Symbolic links visible: overlay arrow (own `ATTR_LINK`: symlinks and junctions, not cloud placeholders),
  link target in Properties, "Open link target".
- [x] Group by (type, date, size) in Details, like Explorer (View → Group by; core `listing::group`, headers in
  the layout geometry, rows stay items).
- [x] Paste clipboard content as a file: Ctrl+V without files saves an image ("Pasted image.png", its format's
  extension) or text ("Pasted text.txt") and starts renaming it.
- [x] Linux: connect to a server (SMB / SFTP / FTP / WebDAV via `gio mount`; Tools → Connect to server). gio's
  user / domain / password questions are answered through its pipes (`LC_ALL=C`); host key questions are reported,
  not accepted. Only the failing login was checked (no test server with a password here).
- [x] Optional: columns "Dimensions" (images, MP4/MOV video) and "Duration" (MP4/MOV/M4A, WAV, FLAC, MP3), read
  from the headers of the painted rows only, on a worker.

### Phase 20 – Backlog: dates, panes, Properties, sidebar sections, dialog polish (done 2026-11-08)

From the backlog, started by the user (items 4–8 and 10–12 of the list of 2026-11-08):

- [x] Date and time setting (Settings → Files and folders → Dates and times): ISO, the UI language's short or long
  format, relative ("5 min ago", "Today 14:33", "Yesterday 14:33"), or a custom chrono/strftime pattern (checked
  while typing, invalid → ISO); seconds on/off; live example. Core `datetime` compiles the format once and holds it
  process-wide (like the language); list columns, Properties, conflict dialog, tab sessions and batch rename
  (`{date}` / `{today}`: the date part, `/ \ :` replaced) use it, rows format into the reused buffer.
- [x] Columns, sorting and grouping by "Date accessed" and "Date changed" (Linux `statx` atime/ctime in the same
  call, Windows `LastAccessTime`/`ChangeTime` from `FILE_FULL_DIR_INFO`; the watcher's single stats read
  `ChangeTime` via `FileBasicInfo`). The times live beside the items (`Listing::times`), so `FileItem` stays 56 bytes;
  costs 16 bytes per item. Group by Created/Accessed/Changed added. Created stays empty where `statx` has no birth
  time.
- [x] Command bar: Navigation pane (Ctrl+B), Preview pane (Alt+P) and Command bar (Ctrl+Shift+B, new
  `Cmd::CommandBar`, `settings.show_command_bar`) as checked toggle buttons; Command bar also in View menu and settings.
- [x] Properties: full path with Copy, all four times, the algorithm named once (row label, button "Calculate"),
  compact rows/permission grid. Several items: summary page first, then one page per item (‹ › and PgUp/PgDn), each
  page read on its own worker (type name, link target, details, folder size), stale results dropped by generation.
- [x] Sidebar sections: order and visibility in `settings.sidebar_sections` (core `sidebar::SectionLayout`); header
  context menu (Move up/down among the shown, non-empty sections, Hide, Sections submenu with check marks) and a list
  in the settings. Windows: Pinned = Explorer's Quick access pins, read live (`sidebar/pins.rs`), pin/unpin via the
  `pintohome` / `unpinfromhome` verbs (`Platform::set_system_pinned`, `Capabilities::system_pins`); Linux: Pinned
  stays filemar's own list, Bookmarks the GTK bookmarks (decided by the user).
- [x] Every modal dialog has a close button (X, `widgets::modal::overlay`) that sends the dialog's own cancel answer
  (same as Esc; batch rename only while not running).
- [x] Menus reserve the check and dot columns for every row once one row uses them (tab list entries flush).
- [x] Shell button: a second click hides the shells of a folder tab (the click had taken the keyboard from the shell,
  so Ctrl+`'s "hide when focused" never applied); checked while shells are visible.
- [x] Shell menus leave out Restart / Clear scrollback / Move / Close shell while they cannot run.

Linux checked headless (Properties pages, X, section menu, date formats, columns, toggles, shell button and menu, tab
list). Windows parts (Explorer pins, `ChangeTime`) clippy clean, not run. Open: relative dates refresh only when the
list repaints.

### Phase 21 – File operations panel: auto-close, minimize, collapsible cards (done 2026-11-08)

- [x] The panel closes by itself `OPS_AUTO_CLOSE` (2 s) after the last operation ends – not after errors, with a
  conflict open, while the pointer is on it (leaving it closes it), or with the setting "Close the file operations
  panel when everything is done" (Files and folders → Items) off.
- [x] Minimize button in the panel's title: only the summary and the overall progress stay; a click on them (or the
  button) expands it again; a new conflict expands it by itself.
- [x] With several operations each card collapses to one line (chevron and title toggle it; small progress bar and
  percent while running, else how it ended) with an animated height (`MOTION_COLLAPSE`, measured body height);
  finished cards without errors collapse by themselves, a pending conflict always shows.
- [x] Properties: the Copy button next to the path is gone (the path is selectable).

Linux checked headless (two parallel copies: auto-close, collapsed finished cards, expand, minimize).

### Phase 22 – Plugin API (in progress, started 2026-11-08)

Third-party plugins extend filemar; optional features move out of the app (Git, see the backlog). The reference
plugins (backlog: File tags, Git, Blu-ray) define what the API must cover. Documentation: `docs/plugins.md`.

Steps:

- [x] Crates `filemar-plugin-api` (public C ABI 0.1 in `abi`, safe Rust SDK: `Plugin`, `Host`, `export_plugin!`,
  panics caught at the boundary) and `filemar-plugin-host` (host binary: `libloading`, one thread per plugin,
  `FmHostApi` with log, commands, context menu items, unregister, storage folder, language; filemar's side
  `client::PluginHost`: starts the host over a local socket with a token (both handed over on its standard input), length-prefixed postcard IPC with a
  build handshake, deadlines per request, crash / hang detection, blame and disable, restart budget; `manifest`
  with `plugin.toml` and the folder scan). Tested: unit tests, the runtime with an SDK plugin linked into the test,
  the real host process with a fault plugin (crash, hang, while loading and in a call). Linux run; Windows clippy
  clean, not run. The culprit of a crash is taken from the requests filemar has in flight (a record kept inside the
  host would die with it); with several plugins in a call each gets a strike, two strikes disable
  (`docs/plugins.md`).
- [x] Wire it into filemar (2026-11-08): plugin folder (`<config>/plugins`, scanned once on a worker) and storage
  (`<config>/plugin-data/<id>`); `Shared::plugins` (`plugins/`: installed plugins and their state, the
  `PluginHost`, started only while a plugin should run, never in the self-test; `registry.rs` the contributions;
  `pump.rs` brings the host's events to the UI thread); commands as `plugin.<id>.<command>` in the command palette,
  Tools → Plugins and the keyboard (a plugin default never takes keys from a built-in command or the user's
  shortcuts; the user's shortcut in `shortcuts` wins); context menu entries for files / folders (extension filter),
  the background, drives and navigation pane entries (`app/plugin_glue.rs`); invocation with folder, selection and
  focused item; a failed command shows the error it logged in the status bar; a plugin that crashed or hung the
  host goes into the settings' `plugins_off` (stays off after a restart) and a dialog offers "Turn it on again";
  per-plugin log (200 lines, in memory). Shipping: `filemar-plugin-host` next to `filemar` in the build scripts,
  Windows ZIP, Linux tarball / release ZIP, AppImage, `.deb` and `install.sh`; the update manifest lists it under
  `companions` and the self-update swaps program and host together (undone if a swap fails halfway). Checked
  headless on Linux with the fault plugin (palette, context menu, failed command, crash, hang, turn on again, Tools
  menu); Windows packaging (deploy.ps1) not run. Open: a successful plugin command shows no feedback until API 0.2
  brings status messages.
- [x] Settings → Plugins (2026-11-08): list with on / off, version, state (running, off, turned off after a crash
  or hang, not compatible, did not start, damaged), details (description, author, web site link, folders,
  commands with shortcuts, log newest first); "Add plugin …" through the system's file dialog (ZIP package or
  `plugin.toml`), unpacked and checked on a worker, then an offer card with author, URL and the full-rights
  warning ("Install" / "Replace version x"); "Remove" to the trash (data kept). Files are swapped with the host
  stopped (`HostEvent::Idle`, `plugins/manage.rs`), filemar keeps running. Updates: `update_url` names a JSON
  with a ZIP per target and its SHA-256 (core `update::plugin`); "Check for updates" (all / one), the setting
  `check_plugin_updates` (check once after the start, status bar message), "Update to x" downloads, verifies and
  swaps. Plugin commands on the keyboard shortcuts page (record, conflicts with built-in and plugin commands,
  reset). Checked headless on Linux (install from ZIP through the GTK file dialog, update, off / on, shortcut,
  crash state, log, remove); Windows not run. `scripts/headless.sh` now runs filemar on a D-Bus session of its
  own, so portals (file dialogs) open in the headless compositor, never on the desktop.
- [x] API 0.2 for the reference plugins Git and Blu-ray (2026-11-08): `show_status` (status bar message of a
  command), `subscribe` with folder events (`FmPluginApi::event`: shown, refreshed, changed by the watcher; a new
  subscriber gets the folders shown at that moment), `register_column` (details view, shown where the plugin has
  data; column menu hide / show, move, width), `register_mark` + `set_folder_data` / `clear_folder_data` (a mark
  per item name for a whole folder: column text in its color with a tooltip, optional name color in every view,
  a status bar text per folder; cached for 256 folders, shared with the lists, no per-row calls),
  `register_icon` (straight RGBA, for drive kinds: navigation pane and This PC), `FmMenuItem::drive_kinds`
  (context menu entries for fixed / removable / optical / network drives). Structs are read up to their `size`,
  so 0.1 plugins keep working (tested with a raw 0.1 plugin). Linux now reports mounted discs as optical drives.
  Starting programs needs no API (plugins have full rights). Tested: runtime with SDK plugins, the real host
  process (folder event answered from the plugin's thread), filemar's registry and folder cache; checked
  headless on Linux with the fault plugin (column with tooltip, green names, status text following watcher
  changes, disc icon in the navigation pane and This PC, drive menu entry, status message). Windows not run.
- [x] API 0.3, the rest of the decided API (2026-11-08, user: "implementiere das alles … keine Migrationen bauen"):
  no compatibility code for older versions any more – while the major is 0 the host and the manifest check accept
  exactly the current minor. UI: `register_button` (command bar after the custom commands, or a toolbar of the
  plugin's own), `register_toolbar` (one row below the command bar, View → Toolbars and the command bar's View ▾ hide
  each: setting `hidden_plugin_toolbars`), `register_menu_bar_item` (File … Help, after filemar's entries),
  `register_status_item` / `set_status_item` (right end of the status bar, a click runs a command), `FmMark::icon` /
  `overlay` (in every view, from the folder data), `register_provider` + `FmPluginApi::provide` (icons per type and
  thumbnails on the icon workers, previews – image or styled document – on the preview workers, Properties sections
  on the dialog's worker; filemar's image cache starts over when icon / thumbnail providers change),
  `register_setting` / `get_setting` / `set_setting` (a settings page per plugin in Settings → Plugins, values in
  the setting `plugin_settings`, `EVENT_SETTING`), `show_dialog` (message, question, text field, choice list; answer
  as `EVENT_DIALOG`). Information: `get_list` / `get_windows` / `get_clipboard` are queries the host forwards to
  filemar and waits for (new IPC messages `Query` / `Reply`, at most 3 s), `get_theme` is kept by the host.
  Actions: `navigate` (current, new tab, new window, second list), `select`, `refresh`, `open`, `set_clipboard`,
  `file_operation` (copy / move / trash through `ops` with panel, conflicts and undo in the window the user works
  in, delete after the user confirmed, rename with undo; `EVENT_OPERATION`), `notify` (cards at the lower right, 6
  s), `progress_start` / `_update` / `_end` / `_cancelled` (a card with Cancel: `EVENT_PROGRESS`). Events:
  selection (once it rests), tab, theme, language (registered texts are translated again), start (after
  subscribing) and exit (`PluginHost::shutdown` waits up to 3 s). Translations (`i18n/<language>.toml`, applied by
  the host to everything registered, `translate`), `app_version`. Providers' answers are calls with data
  (`Provided`, `ProviderClient` usable from any thread). Tested: unit tests, the runtime with an SDK plugin using
  everything (queries answered while it waits), the real host process (queries, a preview, the exit event), filemar's
  registry / notes / settings / providers; checked headless on Linux with the fault plugin, which now uses the whole
  API (toolbar, command bar button, menu bar entry, status item following the selection, overlays, icon / thumbnail /
  preview / Properties providers, settings page with a refused number, the dialog chain, progress with Cancel,
  notification, query, navigate to a new tab, a copy with its result and undo, German texts after switching the
  language, crash and turning it on again). Windows not run.
- [x] The reference plugins Git and Blu-ray (2026-11-08), crates in `plugins/` (workspace members, public API only,
  `plugin.toml` + `i18n/de.toml` each), released as separate packages (user's decision: not shipped inside filemar):
  `scripts/plugins.py build` packs `dist/plugins/<id>-<v>-<target>.zip` + the update file `<id>.json`, `publish`
  uploads them into the Codeberg release `plugins` (the plugins' `update_url`), merging the other machine's targets.
  - Git: moved out of the app – core `git`, `list/git.rs`, `Column::Git` and the branch in the status bar are gone
    (settings skip unknown column names, so an old `"Git"` entry costs nothing else). The plugin: column "Git" with
    the state letter, names colored by state in every view (folders: the most important state below them), status
    bar "Git: main (ahead 1)"; `git status` on the plugin's thread per folder event, piled-up requests merged,
    `GIT_OPTIONAL_LOCKS=0`, stopped after 30 s or on unload, no console window on Windows.
  - Blu-ray: disc icon for optical drives, "Play with mpv" / "Play with VLC" in their context menu for the players
    found (PATH, Flatpak exports, Windows install folders); `BDMV` → `bd://` / `bluray://`, `VIDEO_TS` → `dvd://`.
  Linux checked headless (states, colors, status bar text, the disc icon and menu entry on a real Blu-ray drive;
  playing not started in the test); Windows: clippy clean, not run.
- [x] API 0.4 for File tags (2026-11-08): sorting, grouping and quick filters by a plugin's column (`FmColumn::flags`:
  "Sort by" in Sort ▾ / View → Sort by and a header click, per tab and in the session; "Group by" in View → Group by,
  setting `group_by_plugin`, a group per mark plus "Unspecified"; a quick filter chip per column listing the marks the
  shown items have) – all from the folder data, nothing asked per row (core `listing::custom`, `group::group_with`,
  `QuickFilter::marks`; `list/plugin_order.rs`); several marks per item (a name listed several times; the column shows
  every text in its color); navigation pane sections with entries the plugin sets at any time (`register_sidebar_section`,
  `set_sidebar_entries`; after filemar's sections as one movable block "Plugins", each collapsible and hideable:
  `hidden_plugin_sections`; icon or color dot, tooltip, click / middle click, `MENU_OWN_ENTRIES` in their menu);
  virtual folders `::Plugin:<plugin>/<folder>[/<argument>]` (`register_virtual_folder`; the list's loader asks the
  plugin on its worker – `PROVIDER_FOLDER`, answer `DATA_ITEMS` with full paths and a status text – and reads the
  metadata itself; items keep their real paths: open, Quick look, copy, Properties, "Open file location" – now also in
  the item menu of search results – and plugin commands; read-only like the trash; title, address bar, icon and
  "Folder" column; refreshed by `refresh(<path>)` in every window, a path without argument for every argument, and when
  the plugin registers the folder); `plugin_id` and `Host::virtual_path`. The Git and Blu-ray plugins moved to API 0.4
  (1.1.0; the Git column sorts, groups and filters). Tested: core, the runtime with an SDK plugin, the real host process
  with the fault plugin, filemar's folder data and virtual folder table; checked headless on Linux with the fault
  plugin (two marks per item, sort by its column and back, quick filter chip, group by it, the section with a virtual
  folder and a real folder, the virtual folder with its marks and "Folder" column, refresh when a new folder was shown,
  "Open file location", entry and header menus, hiding and showing the section, the plugin sort restored from the
  session). Windows not run.
- [x] The File tags plugin (2026-11-08), `plugins/tags` (package like Git and Blu-ray): tags stored in the files
  (Linux `user.xdg.tags` through `libc`, Windows an NTFS stream `user.xdg.tags` keeping the modification time),
  "Tags …" in the item menu (a choice of every tag with ✓ / – for all / some of the selection, toggling the picked
  one, or "New tag …" with name and color), the "Tags" column (sort, group, quick filter) and a dot overlay in the
  first tag's color, the navigation pane section "Tags" ("All tagged items" and each tag as virtual folders with the
  "Folder" column; their menu: new, rename, recolor, delete – rename / delete rewrite the files the index knows, with
  a progress card from 200 files), the index (`index.tsv`, a cache that learns from every shown folder and every
  change; listed items are read again and dropped when they lost their tags or are gone), tags found in files added
  in gray, the eight color tags on the first start, and a status bar message for file systems that cannot hold tags.
  Tested: parsing, the store (definitions, index, folder reconciliation, rename, delete), the attribute round trip;
  checked headless on Linux (a tag set by another tool shown, toggling one and several items incl. a folder, the
  "–" / "✓" states, a new tag with its color, "All tagged items" and a tag's view, removing a tag in its view,
  renaming and deleting a tag from the navigation pane, `plugins.py build tags`). Windows (the NTFS stream) clippy
  clean, not run; FAT / exFAT not tried.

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
The reference plugins (backlog) need: context menu entries for items and drives, item marks / row colors in every
view (painted from data the plugin hands over, no per-row calls), list columns, a view of its own (a virtual folder
like the trash), filter and sort entries in the command bar's Sort / quick filter menus while the plugin is
installed and enabled, sidebar entries (locations), starting external programs, and per-plugin storage in the config
folder. A disabled plugin leaves no trace in the UI.

### Backlog (ideas without a phase yet)

- [x] (2026-11-12, code review in `review.md`, stages 0–7 worked off) Review the whole app for errors, bugs and memory leaks: all crates, both platforms. Look especially at
  growing caches and maps (icons, thumbnails, folder cache, compare marks, closed tabs/windows), GPUI
  subscriptions and tasks that outlive their entity, worker threads that never end, handles not closed
  (Windows COM/handles, PTYs), `unwrap`/`expect` reachable from user input, and races between workers and the UI.
  Long-running check: the self-test (`FILEMAR_BENCH`) in a loop, own memory must stay flat; dhat heap profile.
- [ ] Soak test (left over from the review above): the self-test (`FILEMAR_BENCH`) in a loop for hours, own memory
  must stay flat.
- [x] (2026-11-09) Done as below: header menu "Manage …" opens Settings → Pinned, → Favorites (folders and
  files), → Bookmarks (Linux only); per entry show / hide (`Settings::hidden_places`, core `places`), remove with
  Undo, up / down and drag to reorder (not for Explorer's pins), import / export as a text file (core
  `places::{parse_path_list, format_path_list}`). Bookmarks are read and edited through `Platform::bookmarks` /
  `edit_bookmarks` (`linux/bookmarks.rs`, labels and other schemes kept) by `sidebar::SystemBookmarks` on a
  worker. Tested: core and the bookmarks file edits; builds and clippy clean on Linux. Not run: no headless check
  (sway missing on this machine), Windows (Quick access remove / import) not run, Windows clippy not run.
  Original plan: "Manage …" in the header menu of the Pinned, Favorites and Bookmarks sections (today: Move up / down, Hide,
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
- [x] (Phase 22, 2026-11-08) Plugin "File tags" (the example plugin): tag (label) files and folders from the context menu (assign, remove,
  new tag with name and color); a view of all tagged files and folders (virtual folder, also a sidebar entry per tag),
  in which they can be opened, shown in their folder and untagged; filter by tag and sort by tag in the normal command
  bar (Sort ▾, quick filters) while the plugin is installed and enabled; tags shown as colored marks in the lists.
  Decided (user, 2026-11-08): tags are stored in the files themselves as an attribute, so they travel with renames,
  moves and copies – Linux: the extended attribute `user.xdg.tags` (freedesktop convention, comma-separated, shared
  with other tools), Windows: an NTFS alternate data stream. File systems without attributes (FAT/exFAT, some network
  shares) cannot hold tags; the plugin says so instead of failing silently. The view of all tagged items needs an
  index (attributes cannot be searched): the plugin keeps one in its storage folder as a cache, the attributes stay
  the truth. (Superseded: plugins have full rights and read and write the attributes themselves.)
- [x] (Phase 22, 2026-11-08) Git as a plugin: move the Git status (core `git`, `list/git.rs`, the Git column, the branch in the status bar)
  out of the app into a plugin. Inside a repository the items are colored / marked by their state (modified, new,
  ignored, …; folders by the most important state below them). The plugin API needs item marks and colors for this,
  and – since WASM cannot start `git` itself – a host function "run a program and return its output" behind a
  permission the user grants.
- [x] (Phase 22, 2026-11-08) Plugin "Blu-ray" (small helper): shows Blu-ray / optical drives with a disc icon (drives of kind
  `LocationKind::OpticalDrive`, sidebar and This PC) and offers "Play with mpv" / "Play with VLC" in their context
  menu, which starts the program on the drive (`mpv bd:// --bluray-device=<drive>`, `vlc bluray:///<drive>`); only
  the players that are installed are offered.
- [x] Tab titles optionally show the full path instead of the folder name (2026-11-08: Settings → Windows and tabs → Tabs
  "Show the full path in tab titles"; `tabs/title.rs` shortens a path that does not fit in the middle, the folder
  name stays visible; window title and "List all tabs" follow, hover card and palette keep the folder name next to
  the path). Linux checked headless.

### Phase 23 – Lean core: built-in features become plugins (in progress, started 2026-11-13)

Decided by the user (2026-11-13): filemar keeps only the essential features; the rest moves into filemar's own plugins
(`plugins/`), and the code leaves the app. Every feature of `docs/fileman-features.md` stays available – as a plugin.

- [x] (2026-11-13, Linux checked headless) `markdown`: the Markdown preview (headings, lists, quotes, code blocks, inline code, bold) as a preview
  provider; without it filemar shows Markdown as plain text.
- [x] (2026-11-13, Linux checked headless) `code-preview`: syntax highlighting, JSON (pretty-printed, colored), CSV / TSV as a table, hex dumps and the
  contents of ZIP files as preview providers; filemar keeps images, plain text, folder contents, system thumbnails
  and the Windows preview handlers (opening and extracting ZIP files stays in filemar).
- [x] (2026-11-13, Linux checked headless) `media-columns`: the columns "Dimensions" and "Duration" (core `media`), from folder data for the whole folder
  on the plugin's own thread, sent in parts and cached by size and modification time; sortable, groupable.
- [ ] `compare`: folder compare (View → Compare the two lists) as a plugin, together with comparing two files
  (decided by the user, 2026-11-13): with exactly two files selected (in one list, or one in each of the two
  lists), a command "Compare files" (palette, context menu) compares them by checksum (both hashes side by side)
  or byte by byte (stops at the first difference and reports its offset), on the plugin's thread with progress and
  Cancel; different sizes are reported at once without reading. A plugin setting decides whether a dialog comes
  first (checksum and algorithm, or byte by byte) or the files are compared byte by byte right away and only the
  result is shown.
- [ ] Authenticode signature in Properties (Windows) as a plugin (Properties provider).
- [ ] Shipping: every plugin filemar develops is part of filemar's packages – installed and set up, but turned off;
  a setup flag can turn them on.
- [x] (2026-11-13, Linux) A `Makefile` over the Linux scripts: `make build`, `install`, `install-system`, `uninstall`,
  `test`, `quick`, `fmt`, `clippy`, `bench`, `plugins`, `install-plugins`, `deploy`, `release`, `clean`; `make`
  alone lists them. It counts under the 600-line limit.
- [ ] Last, in a phase and session of its own: "Connect to server" (Linux, `gio mount`) as a plugin; needs API 0.7
  with a masked text field in plugin dialogs (approved by the user).
- Stay in filemar: Copy hash (the updater needs `hash.rs`), the search (names and contents).

---

## 4. Risks

| Risk | Countermeasure |
|---|---|
| egui rendering without a GPU (RDP/VM) | Solved in phase 0: CPU renderer (135 fps vs. 3.5 fps with wgpu/WARP). The CPU backend (v0.0.3, egui 0.37 port by a third party) is vendored as `crates/filemar-egui-software` since 2026-11-07. |
| Switching CPU → GPU renderer at runtime is not a standard egui feature | Own runner owns both; prototype it at the start of phase 4; fallback: choose the renderer once at startup from the cached probe result. |
| CPU renderer slower on high-DPI screens (18 ms/frame on Linux) | GPU renderer takes over where a real GPU exists; the CPU rasterizer runs in parallel since 2026-11-07 (frames at 2560 × 1600: 4.2 → 2.1 ms, settings window 11.4 → 7.3 ms). |
| Performance targets missed as features grow | Benchmarks with baseline in every phase (§1.4); > 10 % regression blocks the release. |
| Linux `statx` for 100k files is slower than Windows' single-call listing | Names first (sort by name needs no stat), `statx` in parallel chunks, columns fill progressively. |
| egui looks less "native" than WPF Fluent | Own theme tokens and spacing, custom widgets for tabs/menus where needed. |
| Platform features differ (context menu, previews, OneDrive) | Platform trait with explicit "not supported" results; UI hides unavailable commands. |
| Drag out / file clipboard on Wayland | Tested in phase 0; text/uri-list fallback. |
| 600-line limit leads to scattered code | Module structure planned up front (§2); split by responsibility, not by line count. |
| Linux testing from a Windows machine | Push to Codeberg, pull and test on a real Linux machine (X11 and Wayland); later CI on Codeberg. |
