# filemar – Plan

filemar is a fast, lightweight file manager written in Rust for **Windows and Linux**. Every feature works on both
systems; new features go into the phase whose area they belong to.

## Status

Phases 0–29 are done (Linux checked, mostly headless); their descriptions were removed from this plan once done.
Phase 30 (duplicates in folders, "Select duplicates" and their actions) is in progress.
Phase 29 (2026-11-19) added "Compare files" (Tools menu, context menu, palette with "duplicates", Ctrl+Shift+M):
folders remember view, zoom, sort order, grouping and columns with their widths in one entry (core `folder_view`,
`list/look.rs`; "Remember view per folder" on the View page, the most folders remembered on the Expert page, the
entry changed longest ago goes first; tabs no longer keep a view or sort order of their own); core `compare_files`
(size groups, hard links once, byte comparison for pairs, BLAKE3 with a 64 KiB first pass for larger groups) runs as
a job of the kind "compare" (`ops::JobSpec::Compare`, its card stays until closed, "Details…" on the card and in the
jobs view); the result is the tab `::Compare:<id>` (`compared.rs` keeps results with their jobs, `list/compare_view.rs`,
`app/compare_result_bar.rs`: grouped by duplicate group with a fixed look never stored, Hash column, Copy, "Export as
.txt…", checksums on demand in a Checksum column).
Phase 23 (2026-11-19) put the UI in order (menus, context menus, shortcuts and the palette reach every function the
same way) and added the automatic job queue: long jobs on the same drive run one after another, others side by side
(core `job_queue`: drive keys without I/O, which kinds queue, which waiting job may start; `ops/queue.rs`: waiting
jobs without a worker, small ones slip through after a count, Start now, hold, Move up / down; `ops/history.rs`:
finished jobs after their card is gone), and the jobs view as a tab (`::Jobs`, `jobs/`, Ctrl+J, View menu, a click
on the jobs in the status bar). Phase 24 (2026-11-15) added the 3D landscape view (`ViewMode::Landscape`, core `scape`, `list/scape/`).
Phase 25 (2026-11-15) added file tags like Finder's (core `tags`: stored in the files as `user.xdg.tags`, Windows an
NTFS stream of that name; the tag index `tags.json` in the config folder; `list/tags.rs`, `list/tag_view.rs`,
`app/tagging.rs`, `prefs/tags.rs`; the tag view is the virtual folder `::Tag:<name>`).
Phase 26 (2026-11-17) gave places their own icons (`PlaceIcon`, `Platform::place_icon`, `places.rs`, `icons/place_glyph.rs`):
navigation pane, the drives in This PC, places inside a folder, tabs and the address bar.
Phase 27 (2026-11-18) integrated cloud and remote locations on both systems (core `cloud/`: providers, account ids,
the clients' config parsers, rsync pairs and output parsers, server addresses; `cloud_clients.rs` and
`windows/sync_roots.rs`; the Cloud section grouped per account with hiding (`sidebar/cloud.rs`), Settings → Cloud
(`prefs/cloud.rs`, `prefs/cloud_rsync.rs`); "Connect to server" and "Disconnect" on both systems
(`dialogs/connect_server.rs`, `dialogs/disconnect.rs`, Windows WNet by UNC path); rsync pairs as operations-panel jobs
(`sync/`, `dialogs/sync_pair.rs`, `app/sync.rs`)). filemar speaks no cloud protocol and stores no password.
Phase 28 (2026-11-18) built SFTP, FTP and FTPS in on both systems (core `remote/`: paths `sftp://user@host:port/path`,
`RemoteFs` / `RemoteHub`, transfers with a server involved, `~/.ssh/config`; crate `filemar-remote`: `russh` /
`russh-sftp`, `suppaftp` with rustls, the SSH agent through `Platform::ssh_agent`, `known_hosts`, one shared
connection per server closed after 5 idle minutes; app `remote_files.rs` (preview and open through local copies,
saved changes uploaded after asking), `app/remote_*.rs`, `sidebar/servers.rs`). No system keyring (user decision):
a password stays in memory while filemar runs. GVfs is no longer used for sftp / ftp.
Phase 22 (2026-11-15) ported the fixes and features of the git tag `plugin-api-freeze` to `main`, without the plugin
API.
Backlog item done 2026-11-19: "Compare subfolders" (View → Compare options, the compare bar's options menu) compares
folders of the same name in the two lists by everything below them (core `compare::tree`: names, kinds, files by the
compare mode, ends at the first difference, bytes last; links and other file systems by existence); on the compare
worker with the progress chip, results kept per folder with both folders' times (`app/compare_work.rs`), dropped
by F5, a new read and file operations or undo below the compared folders.

Still open from phases 0–29:
- Linux by hand: clipboard with GNOME / KDE, tray, mouse interaction with tabs, drags with Nautilus / Dolphin on
  Hyprland, eject / mount with a real removable drive, connect to server with a working login, network drives in
  This PC, AppImage and .deb packages, the Codeberg upload; the user's visual check of the UI.
- The 3D landscape: walking and turning with a real mouse and keyboard (headless only with virtual devices). Frame
  times on real hardware (2026-11-17, Linux, AMD Radeon 860M, radv, group `landscape`): median 2.2–3.0 ms, max
  4.5–5.1 ms (was 6.6–9.0 ms before small blocks became one primitive and the scene stopped copying every item).
  The maximum is the switch frame, still over the 4 ms target: GPUI's two scene buffers grow in the first two
  frames with 4,096 blocks, and text is shaped for the first time.
- File tags: renaming and deleting items in
  a tag view are not offered (open their folder); tags written by other tools reach the tag index only when filemar
  shows their folder.
- Place icons: Linux was checked headless with Adwaita only (no other icon
  theme installed, so the own glyphs were not seen).
- Cloud (phase 27): Linux checked headless with a fake Nextcloud and Dropbox
  configuration and an rsync pair to a local folder; a real ssh server, a real SMB / WebDAV login and the
  provider icons of other icon themes (Papirus, Breeze) were not. The pair dialog takes the excludes one per line in a
  multi-line text field (`TextInput::multiline`, `widgets/text_area.rs`; typing into it not checked headless,
  no `wtype` installed).
- Servers (phase 28): checked headless on Linux against a user-mode OpenSSH `sshd` (key login, host key prompt,
  chmod, disconnect) and pyftpdlib (anonymous and with a password; listing, copy both ways, new folder, delete,
  preview, open and upload after saving). Not checked: a real SSH agent, password and keyboard-interactive logins against a real server, FTPS with a
  real certificate (a self-signed one is refused, there is no "accept certificate"), servers without MLSD (`LIST`
  parsing is unit-tested only). Server folders are not searched, compared, sized or tagged; their items cannot be
  dragged out to other programs; nothing done on a server can be undone; recursive search and folder totals in
  Properties are left out on servers.
- Compare files: the second file's dialog opens where the system decides (GPUI's file dialog takes no start folder,
  so not in the other half's or the shown folder); checked headless on Linux with the split view and many files, the
  dialog itself not (no portal in the headless sway). Folders remembered before phase 29 (views only, an older
  format) are dropped once with the "settings reset" notice. A compare view, like a tag view, offers no rename or
  delete.
- Compare subfolders: changes made by other programs deep inside a compared subfolder (its own times unchanged) show
  after F5.
- Job queue: drives are told apart by their mount points, so two partitions of one disk
  count as two drives (their jobs run side by side).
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
5. **Order, not removal** (user, 2026-11-15): filemar is the fastest and best file manager for experts, admins and
   programmers – every important function in the core, no featureitis. Features are put in order, never removed
   without the user's approval. Every function is reachable the same way over the menu bar, the context menu (where
   it concerns the item or folder), a shortcut and the command palette. Unavailable items stay visible and grayed
   out; only a submenu that would be empty is hidden.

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

### 1.2 How features are built on both systems

| Feature | filemar |
|---|---|
| Embedded shells | real terminal emulator in the app (own emulator on `vtparse`, ConPTY on Windows, PTY on Linux); shells: pwsh/powershell/cmd or `$SHELL`/bash/zsh/fish |
| File operations | own chunked copy loop (cross-platform, pause/cancel between chunks), timestamps via `filetime` |
| Folder watching | `notify` crate |
| Recycle bin / trash | `trash` crate (Windows recycle bin, freedesktop trash) |
| Shell icons / thumbnails | Windows: `SHGetFileInfo` / `IShellItemImageFactory`; Linux: freedesktop icon theme + thumbnail cache; fallback: own thumbnails via `image` |
| Full Windows context menu | Windows only, "Show more options" (native popup on the window handle) |
| Previews | Windows only, later and optional; own previews (text, image, Markdown, JSON) on both platforms |
| System places, network shares, run as admin | Windows only (behind the platform trait); Linux: XDG user dirs, GTK bookmarks, mounts |
| Single instance | own local socket: a named pipe of this user (Windows), a Unix socket in the user's runtime folder (Linux) |
| Tray icon | Windows: own `Shell_NotifyIconW` on a tray thread; Linux: StatusNotifierItem via `ksni` (GNOME needs the AppIndicator extension) |
| Title bar | own drawn title bar on both platforms |

Deliberate decisions:

| filemar | Why |
|---|---|
| Zoom (Ctrl+wheel, Ctrl+Plus/Minus) changes the icon size of the current view (details/list 16–96 px, tiles up to 256, medium up to 128, large up to 512 px); the view is chosen in View | the user's decision (2026-11-07): zooming should not switch the layout |
| No settings page "System": its contents are on the other pages (Replace Explorer and autostart under General, export/import under About filemar) | fewer pages, each setting where it is looked for |
| No Git, no comparison of two lists, no paste as link / hard link | the user's decision (2026-11-15): core features only, no featureitis; exception (2026-11-20): duplicates found by Compare files can be replaced with hard links |
| One Favorites list (folders and files; Explorer pins and GTK bookmarks can be imported), Quick access, Cloud, Drives, Network (mounts and network drives) | one list the user keeps instead of three |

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

### Phase 30 – Duplicates in folders, "Select duplicates" and their actions (started 2026-11-20)

User decisions (2026-11-20): "Compare files" itself searches folders; no options dialog; a folder search lists only
the duplicate groups (unique files are counted); "Select duplicates" keeps one file per group by a rule and is
reachable everywhere (Edit menu, the compare tab's context menu, a menu button in the compare bar, the palette); the
actions are Delete, Delete permanently, Cut / Move to… and "Replace with hard links"; the result tab updates after
them. A rule "keep the file in folder X" is not built for now.

- [ ] 30a Engine: core `compare_files` takes folders besides files and walks them with the `DirReader` (sizes and
  hard link ids from the walk, no stat per file; names in one arena, paths built only for files whose size is not
  unique); empty files, links to files and other file systems below a folder are skipped, hidden files as the list
  shows them, hard links count once; a folder search keeps only the duplicate groups and the number of unique files;
  every file keeps its modified time (keep rules, the hard link check). Progress: files counted while walking, then
  bytes.
- [ ] 30b App: "Compare files" takes the selected folders (recursively) with the selected files, and the shown
  folder while nothing is selected; the card names the folders. The compare view maps items to result files, so
  files that are gone and groups left with one file (or one file under several names) drop out when it is read
  again; compare views are read again after every finished job, undo and redo.
- [ ] 30c "Select duplicates": core `compare_files::keep` picks the file kept per group (oldest, newest, shortest
  path, original name without " (2)" / " - Copy", first in the list's order; ties go to the list's order); every
  other file of the group is selected. Commands in a submenu of the Edit menu and the compare tab's context menu, a
  menu button in the compare bar, the palette.
- [ ] 30d Actions in the compare view: Delete, Delete permanently, Cut and Move to… on the selected files;
  "Replace with hard links" (a job): per selected file, the group's kept file (the first unselected one in the list's
  order) must have the size and modified time of the comparison, as must the file itself; a hard link to it is made
  under a free name next to the file, the file goes to the trash and the link takes its name. Undo restores the
  file (`UndoEntry::Batch` of the trashed file and the created link). Different file systems fail per file.

### Backlog (ideas without a phase yet)

- [ ] Errors, bugs and memory leaks, the rest of the review of 2026-11-19 (every high and medium finding is fixed; the
  self-test runs in rounds with `FILEMAR_BENCH_ROUNDS=<n>` and checks that own memory and the number of file lists stay
  flat). Open are 16 low findings, edge cases each: case-only renames on case-insensitive servers, a 7z extract that
  decodes on after cancel, the Windows update marker race, quick look of server files on Windows, a list unloaded for
  the memory budget stashed empty, a closed window's tasks and undo entries, `exit_when_done` with
  held jobs, same-named virtual files of one Windows drop, the Wayland clipboard read without a time limit, the server
  preview cache never trimmed, `known_hosts` read errors shown as an unknown host key, a remembered server's connect
  navigating whatever tab is active, a tab drag's hover gap left in another process, update files of another running
  process deleted at start, update source threads abandoned on a dead share, and compare tabs dropped when dragged to
  another window.
- [ ] Blu-ray / DVD: optical drives (`LocationKind::OpticalDrive`, navigation pane and This PC) get a disc icon and
  "Play with mpv" / "Play with VLC" in their context menu, which starts the program on the drive
  (`mpv bd:// --bluray-device=<drive>`, `vlc bluray:///<drive>`; video DVDs via `dvd://`); only installed players are
  offered.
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
