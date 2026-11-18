# filemar – Plan

filemar is a fast, lightweight file manager written in Rust for **Windows and Linux**. Its feature set is modeled on
FileMan 0.17 (`..\fileman`, C#/WPF, ~17,700 lines), used as a functional reference only: **no compatibility** with
FileMan (settings, update channel, command line, names) is required or intended.

**Scope: every feature in [`docs/fileman-features.md`](docs/fileman-features.md)** (FileMan's feature list, FileMan
0.22, copied into this repo) is implemented in filemar, on Windows and Linux. The phases below assign them; features
newer than this plan go into the phase whose area they belong to.

## Status

Phases 0–22 and 24–26 are done (Linux checked, mostly headless); their descriptions were removed from this plan
once done. Phase 24 (2026-11-15) added the 3D landscape view (`ViewMode::Landscape`, core `scape`, `list/scape/`).
Phase 25 (2026-11-15) added file tags like Finder's (core `tags`: stored in the files as `user.xdg.tags`, Windows an
NTFS stream of that name; the tag index `tags.json` in the config folder; `list/tags.rs`, `list/tag_view.rs`,
`app/tagging.rs`, `prefs/tags.rs`; the tag view is the virtual folder `::Tag:<name>`).
Phase 26 (2026-11-17) gave places their own icons (`PlaceIcon`, `Platform::place_icon`, `places.rs`, `icons/place_glyph.rs`):
navigation pane, the drives in This PC, places inside a folder, tabs and the address bar.
Phase 22 (2026-11-15) ported the fixes and features of the git tag `plugin-api-freeze` to `main`, without the plugin
API; its Windows-only parts are checked with clippy for the Windows target only (no Windows build, see below).

Still open from phases 0–22 and 24–26:
- Windows: since 2026-11-17 filemar builds on Windows again after the GPUI port (phase 17), `build.ps1` with all
  tests passing (profile release, 28.9 MB); not run by hand yet, the Windows memory numbers are missing. The Windows-only parts of phases 3–21 build and pass clippy but were never run by hand (among them DWM
  border, virtual file drops, restart after a Windows restart, `.lnk` targets, `NotifyAddrChange`, Recycle Bin
  folder, eject, symbolic links, drive watch, Explorer pins, `ChangeTime`, signature, version, ACL and network
  dialogs, shares, shell thumbnails, ConPTY terminals, WinHTTP / ZIP updates).
- Linux by hand: clipboard with GNOME / KDE, tray, mouse interaction with tabs, drags with Nautilus / Dolphin on
  Hyprland, eject / mount with a real removable drive, connect to server with a working login, network drives in
  This PC, AppImage and .deb packages, the Codeberg upload; the user's visual check of the UI.
- The 3D landscape: walking and turning with a real mouse and keyboard (headless only with virtual devices). Frame
  times on real hardware (2026-11-17, Linux, AMD Radeon 860M, radv, group `landscape`): median 2.2–3.0 ms, max
  4.5–5.1 ms (was 6.6–9.0 ms before small blocks became one primitive and the scene stopped copying every item).
  The maximum is the switch frame, still over the 4 ms target: GPUI's two scene buffers grow in the first two
  frames with 4,096 blocks, and text is shaped for the first time.
- File tags: the Windows stream (reading, writing, copies of folders) was never run; renaming and deleting items in
  a tag view are not offered (open their folder); tags written by other tools reach the tag index only when filemar
  shows their folder.
- Place icons: Windows checked by hand (2026-11-17); Linux was checked headless with Adwaita only (no other icon
  theme installed, so the own glyphs were not seen).
- Known gaps: no drag out on X11 (GPUI's X11 backend has no drag source; user decision 2026-11-18: not planned for
  now, no GPUI fork); no drag image under the pointer while the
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
| Single instance via mutex + named pipe | own local socket: a named pipe of this user (Windows), a Unix socket in the user's runtime folder (Linux) |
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

- **ah. Job queue**: copy / move jobs can be sent to a queue, where they run one after another instead of at the same
  time; queued jobs can be reordered, paused and cancelled. A view opened as a tab shows all jobs (running, waiting,
  done); it opens by a click on the jobs in the status bar, by a shortcut and by a menu entry.
- **o. Consistency audit** (the very last step, after all others; read-only): a table of every command and where it
  is reachable (menu bar, context menu, command bar, shortcut, palette), the gaps, and functions that seem pointless or badly integrated, each with
  a suggestion. Shown to the user; the gaps are closed after the user has seen it.

### Phase 27: cloud and remote locations

Goal (user, 2026-11-17; scope 2026-11-18): the complete integration of cloud providers and remote locations, in
code and UI, on Linux **and** Windows. filemar speaks no cloud protocol itself: it shows the folders that sync
clients and mounts put on the disk (as with OneDrive today), so file operations, watching and thumbnails work
unchanged; rclone and rsync are run as external programs. filemar stores no login (passwords are only handed on to
the system or to rclone for one call). Every function exists on both systems; where it needs a program that is not
installed (rclone, WinFsp, rsync) its commands stay visible and grayed out, and the settings say what is missing.

Decisions (user, 2026-11-18): no GIO for now (GNOME Online Accounts' Google Drive mount shows file IDs as names;
it stays in the network section as today, and the Cloud settings page recommends rclone for Google Drive); mounting
rclone remotes is part of this phase; rsync on Windows too; entries can be hidden per provider and per account.

Today: OneDrive and SharePoint/Teams libraries on Windows (registry, grouped by organization), the Status column
(Cloud Files API attributes), one `PlaceIcon::Cloud`; on Linux the Cloud section is empty and rclone mounts are in
Network. All locations are read once at start (`shared.rs`, `OnceLock`); only drives and network locations are
followed by the network monitor.

**Model (core, no I/O; new module `cloud/`, split by responsibility).**
- `CloudProvider` (Copy): OneDrive, GoogleDrive, Nextcloud, OwnCloud, Dropbox, ICloud, Box, Rclone, Rsync, Other.
  An rclone remote is mapped to a provider when it is read (`drive` → GoogleDrive, `onedrive` → OneDrive, `webdav`
  with `vendor = nextcloud` / `owncloud` → Nextcloud / OwnCloud, `dropbox`, `box`; else Rclone); "via rclone" shows
  in its tooltip.
- `CloudId`: a stable id per account/entry for hiding and actions (`onedrive:<account>`, `syncroot:<id>`,
  `nextcloud:<user>@<server>`, `dropbox:<personal|business>`, `rclone:<remote>`, `rsync:<pair id>`).
- `CloudSettings` (`Settings.cloud`; the struct lives in `cloud/`, `settings.rs` is at 589 lines): hidden providers,
  hidden accounts; rclone: program path (empty: found in PATH), mount folder, show remotes that are not connected,
  remotes connected at start; rsync: program path, the sync pairs (id, name, local folder, remote `user@host:/path`,
  direction upload/download, `--delete`, excludes). The last run of each pair (time, result) is state: session.
- Parsers with tests: `nextcloud.cfg` / `owncloud.cfg` (accounts and their `localPath`s), Dropbox `info.json`,
  `rclone.conf` (remotes and types; an encrypted file falls back to `rclone listremotes` on the worker), rsync
  `--info=progress2` lines, rsync `--itemize-changes` (dry-run counts), merging entries without duplicates by path.

**Platform.**
- `LocationKind::Cloud(CloudProvider)`, `PlaceIcon::Cloud(CloudProvider)`; `Location` gets `cloud: Option<CloudId>`
  and `sync_state: bool` (the Status column shows only where this is set: Cloud Files API folders, not rclone or
  Linux Nextcloud, which have no such attributes).
- Icons: Windows asks the folder's shell icon as today (clients set their own), stock folder icon as fallback;
  Linux theme names per provider (`folder-gdrive`, `folder-nextcloud`, `folder-dropbox`, `folder-onedrive`, …, then
  `folder-cloud`); own glyphs per provider in `icons/place_glyph.rs` where neither has one; rsync a folder with
  sync arrows.
- Sync clients, shared cfg-free code (`cloud_clients.rs`, config folders from `dirs`): Nextcloud / ownCloud, Dropbox.
  Windows also (`windows/sync_roots.rs`): the Cloud Files API sync roots
  (`HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager`: path, display name, provider from
  the id; layout to be checked on real Windows), Google Drive for desktop's streaming drive (volume label "Google
  Drive"); the OneDrive reading stays for its account grouping.
- rclone: remotes (`$RCLONE_CONFIG`, else Linux `~/.config/rclone/rclone.conf`, Windows
  `%APPDATA%\rclone\rclone.conf`); mounted state: Linux `fuse.rclone` in mountinfo (moves from Network to Cloud),
  Windows the mount points filemar uses plus drives whose file system is rclone's (check on real Windows).
  `Platform::mount_rclone(remote, at)`: Linux `rclone mount <remote>: <at> --daemon --vfs-cache-mode writes`, Windows
  the same as a detached process without a window (needs WinFsp; found by its registry key), its process id kept
  in the session to end it; `unmount_rclone`: Linux `fusermount3 -u` / `fusermount -u`, Windows ending the process.
- rsync: `Platform::find_program`; Windows paths for cwRsync / MSYS2 (`C:\x` → `/cygdrive/c/x` or `/c/x`, from the
  rsync build found), processes without a console window. ssh runs with `BatchMode=yes`: no password prompts, a
  failed login is reported as "needs an SSH key".
- Refreshing: the network monitor also returns the Cloud mounts (rclone) each round and probes them like network
  locations (a hanging FUSE mount must never block; unreachable rows are dimmed). The configured sources are
  re-read only when they changed: one stat per config file per round, on Windows the SyncRootManager key's
  last-write time. No I/O on the UI thread; the sidebar gets the list as today.

**UI.**
- Navigation pane, Cloud section: per provider and account a row (indent 0) with its folders below (indent 1), as
  OneDrive organizations today; order: sync clients, rclone remotes, rsync pairs, each by name. Dimmed: an rclone
  remote not connected, a pair whose local folder is missing, an unreachable mount. A pair shows a busy mark while it
  runs and a warning mark when its last run failed. Tooltips: rclone remote and type; pair: both sides, last run
  and result. A click on a remote that is not connected connects it and then opens it (like a remembered network
  drive).
- Row context menus (besides the folder entries of today):
  - every cloud row: "Hide in navigation pane" (this account; per provider in the settings);
  - rclone remote: "Connect" / "Disconnect", "Connect at start" (check);
  - rsync pair: "Sync now", "Edit sync pair…", "Remove sync pair…" (confirm).
- Cloud section header menu: "New sync pair…", "Connect cloud remote…", "Cloud settings…", "Refresh".
- File list context menu: on a folder "New sync pair…" (local folder filled in); on the background inside a
  pair's folder "Sync now"; inside an rclone mount "Disconnect".
- Menu bar, Tools: group Server – "Connect to server…", "Disconnect…" (both systems, see below); group Cloud –
  "Connect cloud remote…", "New sync pair…", "Sync now" (grayed outside a pair's folder), "Cloud settings…". All of
  them registry commands, in the palette; no default shortcuts.
- Dialog "Cloud remotes" (`dialogs/cloud_remotes.rs`): the remotes of `rclone.conf` with type and state,
  Connect / Disconnect, "Connect at start", "Configure rclone…" (runs `rclone config` in an embedded terminal tab:
  new remotes and their logins stay in rclone's own config).
- Dialog "Sync pair" (`dialogs/sync_pair.rs`): name, local folder (picker), remote, direction, `--delete` (with a
  warning what it deletes on the target), excludes (one per line), "Preview" (dry run: counts of files to send and
  delete), Save. Sync runs a `JobSpec::Rsync` in the operations panel: progress from `--info=progress2`, Cancel ends
  the process, rsync's error text in the card; later also in the job queue (phase 23 ah).
- Settings page "Cloud" (`prefs/cloud.rs`, `prefs/cloud_rsync.rs`): Navigation pane (providers with their accounts,
  a switch each; "nothing found" with the supported clients; hint: Google Drive through rclone); rclone (program,
  version or "not found", WinFsp state on Windows, mount folder, show remotes not connected, "Configure rclone…");
  rsync (program, version or "not found" with where to get it on Windows, the pairs: add, edit, remove).
- Connect to server on both systems (today Linux only; "Map / Disconnect network drive" are Windows only): one
  dialog everywhere (address, user, password, "Remember", on Windows an optional drive letter).
  Linux as today through GVfs (smb, sftp, ftp, dav); Windows `smb://` / `\\server\share` with `WNetAddConnection2`,
  `dav(s)://` through the WebDAV client (`\\host@SSL\path`), `sftp://` / `ftp://` through rclone when it is installed
  (an on-the-fly remote, the password only in the process environment). "Remember": Windows a persistent
  connection, Linux the address (no password) in the settings, shown dimmed in Network with "Reconnect". One
  "Disconnect…" dialog on both systems (network and cloud mounts). The own dialogs take the place of Windows'
  "Map / Disconnect network drive" system dialogs (same function, same on both systems).

**Steps** (each a commit; Linux first, Windows parts built and clippy-checked, run by hand later):
- a. Model, parsers, provider kinds and icons, `sync_state` for the Status column.
- b. Sync clients on both systems and refreshing through the monitor.
- c. Cloud section grouping, hiding per provider / account, header menu, settings page (navigation pane part).
- d. rclone: remotes, mounted state, connect / disconnect, connect at start, the remotes dialog, settings part.
- e. Connect to server and Disconnect on both systems, remembered servers on Linux.
- f. rsync: pairs, dialog with preview, the job, commands and menus, rows with state, settings part.
- g. Texts (`en`, `de`), docs, headless check on Linux with a real rclone remote (type `local`) and an rsync pair
  to a local path; `FILEMAR_BENCH` stays within its budgets.

### Backlog (ideas without a phase yet)

- [ ] Compare folders recursively in the two-list comparison (left out when comparing was improved, the costliest part): a
  folder is marked different when its contents differ; on a worker, cancellable, results cached per path; without
  it folders compare by existence only.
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
