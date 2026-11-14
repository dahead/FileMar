# filemar – Plan

filemar is a fast, lightweight file manager written in Rust for **Windows and Linux**, with a GPUI interface. Its
feature set is modeled on FileMan (`../fileman`, C#/WPF), used as a functional reference only: no compatibility with
FileMan (settings, update channel, command line, names) is required.

**Scope:** every feature in `docs/fileman-features.md` (FileMan's feature list, copied into this repo) is available
in filemar on Windows and Linux – in filemar itself or, since phase 23, in one of filemar's own plugins.

This file holds only what is open. What is done lives in the code and in the git history.

## Status

| Phase | State |
|---|---|
| 0–22 | **done**, checked on Linux (headless sway); on Windows built, self-test passed on the VM (incl. the group `plugins`), many parts never tried by hand (list below) |
| 23 – Lean core: features into plugins | **in progress**: Markdown, code and data preview, media columns, compare, the Makefile and shipping the plugins with filemar done; left: "Connect to server", decided after phase 26 |
| 24 – Text viewer, tab placement, soak test, release key, open ends | **planned** |
| 25 – File operations as calm cards | **done**, checked on Linux (headless sway) incl. Pause, Paused, Resume and Cancel |
| 26 – Plugin API 0.9: forms, virtual file systems, views drawn by plugins | **in progress**: forms and stored secrets (26.1), listing virtual file systems (26.2), the foundation (26.3: entry addresses, jobs, level profiles) and streams (26.4) done, checked on Linux (headless sway); next 26.5 (look); sub-phases up to 26.13, one at a time |
| 27 – filemar's plugins on API 0.9, replaced calls removed | **planned**, after 26.13 |

## Rules for all work

### Performance targets

Requirements, not wishes; a regression > 10 % on the user's hardware must be fixed. 100,000 files in one folder,
local SSD, warm OS cache, release build:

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
| filemar's own memory (self-test, incl. the 100k virtual folder) | **≤ 100 MB** |

The listing streams (first batch after a few milliseconds, cached folders without touching the disk); cold caches and
network shares are measured separately and never block the UI. Measured with criterion (`scripts/bench.sh` /
`bench.ps1` against `benchmarks/baseline-<host>.json`) and the self-test (`FILEMAR_BENCH`).

### Defaults

- Features that cost performance are **off by default** (user, 2026-11-13): "Show thumbnails", "Shell follows
  folder", Windows previews in the preview pane. Check texts and tests turn them on first.

### Deliberate differences from FileMan

| FileMan | filemar | Why |
|---|---|---|
| Zoom (Ctrl+wheel, Ctrl+Plus/Minus) cycles the views | Zoom changes the icon size of the current view; the view is chosen in View | user's decision (2026-11-07) |
| Settings page "System" | its contents are on the other pages | fewer pages, each setting where it is looked for |
| A group is made with a tab of the current folder and ends with its last tab | A new group has no tabs; a group outlives its tabs (it stays in the settings, the session and "Add tab to group", but the tab bar shows no chip for a group without tabs) and ends only by "Delete group" / "Ungroup" or "Close group" | user's decision (2026-11-13) |
| Sidebar: Pinned, Favorites, Quick access, OneDrive, This PC | the same, plus Bookmarks (GTK, Linux) and Network | Linux has both kinds of locations |
| Embedded conhost windows | a terminal emulator in the app (ConPTY / PTY) | works on Linux too |
| Windows-only features (system menu, preview handlers, OneDrive, run as administrator) | Windows only, behind the `Platform` trait; Linux gets XDG folders, GTK bookmarks, mounts | |

## Phase 23 – Lean core: built-in features become plugins

Decided by the user (2026-11-13): filemar keeps only the essential features; the rest moves into filemar's own
plugins (`plugins/`) and its code leaves the app. Stay in filemar: Copy hash (the updater needs `hash.rs`), the
search (names and contents), opening and extracting ZIP files, the Authenticode signature in Properties (Windows
only; user, 2026-11-13).

- [ ] "Connect to server" (Linux, `gio mount`) stays in the core for now (user, 2026-11-14); whether a file system
  plugin of API 0.9 (phase 26) replaces it is decided once phase 26 is done.

## Phase 24 – Text viewer, tab placement, soak test, release key, open ends

Planned (user, 2026-11-13); starts when the user starts it.

- [ ] **Soak test:** the self-test in a loop for hours; own memory must stay flat.
- [ ] **Release key:** the key in `assets/update-key.pub` is a test key without a passphrase. Before the first public
  signed release: make the real key with a passphrase, replace the line (a build only takes updates signed with the
  key it was built with) and run a signed update end to end (`publish.py --share`, then an older build updates).
- [ ] Drag out of filemar on X11 (GPUI's X11 backend has no drag source).
- [ ] Search results do not follow changes made by other programs in searched subfolders (only filemar's own
  operations).

## Phase 26 – Plugin API 0.9: forms, virtual file systems, views drawn by plugins

Decided by the user (2026-11-14). Third-party plugins get the means to show and edit file systems of their own in
filemar – remote ones (SFTP, FTP, SMB, NFS, WebDAV) or anything a plugin turns into folders and items (SQL
databases, XML / HTML / JSON documents, …) – and views they draw themselves (e.g. a 3D file system navigator in the
style of SGI's FSN: folders as platforms, files as blocks whose height is their size, subfolders as platforms further
back joined by lines). filemar only draws and handles what the plugin hands it; the logic of each file system stays
in its plugin. It is one API version, 0.9, done in the sub-phases below, one at a time; each starts when the user
starts it.

Rules for every sub-phase:

- The goal is API 0.9 alone (user, 2026-11-14): the plugins that exist today play no role for its design. They are
  ported once 0.9 is done (phase 27); until then the calls they use stay in place, but nothing new builds on a call
  that 0.9 replaces.
- One call per purpose (user, 2026-11-14): no two functions, events or requests that do the same; one logic for real
  and virtual entries wherever a call names an entry. What 0.9 replaces is removed in phase 27 (listed there).
- One topic per answer (user, 2026-11-14): an answer holds only what its request asked for – entries are entries, the
  description of a level is a request of its own, a profile is registered once and never sent with data. No field
  rides along "in case filemar needs it".
- `API_MINOR` becomes 9 with the first sub-phase; later sub-phases add to and change 0.9 as long as no filemar release
  ships in between (once a release has shipped 0.9, the next addition is 0.10). Every change of the IPC messages bumps
  `PROTOCOL_REVISION`.
- Order (user, 2026-11-14): the API with its core side in 26.1–26.12, then the documentation (26.13), then plugins
  (phase 27). No plugin is developed or changed before that.
- A test fixture (`tests/vfs-plugin`, an in-memory file system next to `tests/fault-plugin`, never shipped) grows
  with each sub-phase; the self-test group `plugins` checks each sub-phase with it.
- Nothing in filemar touches the disk with the path of a virtual entry; local folders keep every performance target.

### Order and shared building blocks

Reordered on 2026-11-14 so that nothing is built twice. Four building blocks are made once, in 26.3 and 26.4, and
every later sub-phase only uses them:

| Building block | Made in | Used by |
|---|---|---|
| **Entry address**: one path names an entry everywhere (the level's chain plus the entry's id) | 26.3 | providers, open, search, edits, transfers, favorites, drags, hit areas of views |
| **Job**: every request to a file system plugin has a job id, may answer later, reports progress, is cancelled one way | 26.3 | reads, addresses, previews, thumbnails, edits, transfers, streams, search |
| **Level profile**: one registered description of what a level offers (columns, capabilities, commands, views, panes) | 26.3, grows by fields | 26.5 (look), 26.6 (capabilities), 26.9 (commands, menus), 26.10 / 26.11 (views, panels) |
| **Stream**: reading and writing the contents of an entry in chunks at offsets | 26.4 | previews, thumbnails, the text viewer, copy and move, other programs, drag out, image elements |

What the old order would have built twice, and where it is now:

- Late answers: `set_entries` and `resolved` (26.2), then `edit_done`, then answers for search, transfers and file
  contents – now one answer call per job (26.3).
- Delete, rename and new folder three times: as events (old 26.5), as primitives of the file operation engine (old
  26.8) and as commands taken over (old 26.6) – now one operation vocabulary (26.6) that the engine (26.7) and the
  taken-over commands (26.9) use.
- Which commands a level offers twice: capabilities (old 26.5) and the UI profile (old 26.6) – now one gate fed by
  the level profile.
- Menus twice: `MENU_OWN_FOLDERS` and submenus (old 26.4), the plugin's own menus (old 26.6) – now together in 26.9.
- File contents four times: previews (old 26.3), copy (old 26.8), other programs and drag out (old 26.9), image
  elements (old 26.10) – now streams (26.4) first.
- A plugin's own UI twice: docked panels of widgets (old 26.6) and views on a canvas (old 26.10) – now one
  registration of a surface (26.10) with two kinds of content (widgets 26.10, canvas 26.11).
- `FmEntry` grown twice (`has_children`, the chain of a search match) – now once (26.3).
- The transport of bulk data: the stream calls are the same over the socket and over shared memory, so shared memory
  (26.12) is a change inside filemar and the host, not of the API.

The API of 0.9 is complete with 26.11; 26.12 changes no call of it (only `process` in `plugin.toml`).

What 26.3 built and the later sub-phases take up:

- A call that takes a path takes an entry address. `navigate`, `select`, `refresh`, `entries_changed`,
  `level_changed`, folder data and Copy path work with it; `open`, `open_with`, `set_favorite`, `file_operation`,
  `show_properties` and `show_preview` answer `UNSUPPORTED` for a virtual entry until their sub-phase carries them
  there (26.5: Properties, preview; 26.6: open, favorites, operations inside one file system; 26.7: `file_operation`
  across file systems).
- `EVENT_JOB_PAUSED` and `EVENT_JOB_RESUMED` exist with filemar's side (`control_job`); nothing sends them until a
  card offers Pause (26.6 / 26.7).
- The progress of a pending read shows as text in the status bar; jobs with a card (26.6) show it there.
- filemar starts a job for the entries, the description and the address of a level. A provider asked about a
  virtual entry (26.5) is a job in the host already; filemar's side still calls providers with the call timeout.
- The profile holds the columns and the sort, grouping and view of a level's first show; a level without
  capabilities is read-only.

What 26.4 built and the later sub-phases take up:

- The plugin answers `PROVIDE_STAT` (one entry as `DATA_ENTRIES`), `PROVIDE_READ` (`DATA_BYTES`, at most 16 MiB,
  `BYTES_END`) and `PROVIDE_WRITE` (`WRITE_CREATE`, `WRITE_TRUNCATE`, `WRITE_FINISH`, `WRITE_DISCARD`; answered
  `DATA_SAVED`). filemar's side is `plugins/vfs/stream` (`stat`, `Reader` with four requests ahead of 1 MiB each –
  one where the level cannot seek –, `Writer` with one write on its way, both cancelled by their caller's `stop`)
  and `plugins/vfs/cache` (copies in the temp folder that grow from the entry's start as far as asked – `range` –
  or to its end – `fetch` –, at most 512 MiB kept, the copies unused longest go first). Nothing in filemar's UI uses them yet: previews, thumbnails and the viewer come in 26.5,
  transfers in 26.7, other programs in 26.8.
- `host.read` reads a real file in the host process and asks filemar for a virtual entry; where the entry's level
  cannot seek, filemar reads the entry from its start into its cache only as far as the range needs and goes on
  from there for the next range. Its `job` argument ties a read to the job of the plugin it serves: cancelling
  that job ends the read (`CANCELLED`) and the request to the entry's plugin. A provider asked about a virtual
  entry passes its job (26.5). An own entry read on the thread of the plugin's calls is `DEADLOCK`.
- No request has a time limit: a wait ends with the answer, an error, its owner's cancel or the end of the plugin.
  The heartbeat watches the plugins instead (filemar pings the host while calls are open; every host function and
  `beat` answer; after `plugin_heartbeat_misses` unanswered requests a bar asks the user: Wait / Turn off).
  Provider calls for a plugin that does not respond end without an answer. What the consumers of 26.5 – 26.8
  still owe to this rule: each wait of theirs ends with its reason (thumbnails with their list, a preview with
  the selection, a viewer with its tab), a wait longer than 400 ms shows "Waiting for <plugin> …" with the job's
  progress and a way to cancel in the status bar, and each plugin has a limit of open jobs so that a silent one
  holds up only requests to itself.
- The capabilities of an entry are those of the profile of the level it lies in; a level no list visited in this
  run is described first (`PROVIDE_LEVEL`).
- `Writer` can go on at an offset (`CAN_SEEK`), which nothing calls yet (resume, 26.7); the time of a written
  entry is a field of the finishing write, added in 26.7.

### 26.4 – Contents of entries: streams

- [ ] Throughput of the socket measured on real hardware with the test plugin (the baseline for 26.12): the
  self-test group `plugins` notes it ("stream over the socket, 256 MiB: …" for reads with chunks of 256 KiB, 1 MiB
  and 4 MiB and for writes); set the chunk size (`stream::CHUNK`) by those numbers.

### 26.5 – Look: icons, tree, previews, properties

- [ ] `register_icon` with several sizes (16 / 32 / 48 / 256 px) and a dark variant.
- [ ] Navigation pane: entries with `ENTRY_HAS_CHILDREN`, their children asked from the plugin when expanded (e.g.
  server ▸ database ▸ table), through the reads, jobs and held locations.
- [ ] Thumbnail, Preview, Properties and Viewer providers (incl. Save) are asked for virtual entries by the rule for
  real files (extension, order), as jobs; a provider that reads contents does it with `host.read`. Where none
  answers and the profile allows reading, filemar's own previews, thumbnails and text viewer work on the stream (size
  limits as for network folders; thumbnails stay off by default).
- [ ] Properties: the General page comes from the entry's metadata (`stat`), which also answers tooltips.
- [ ] `Document` gets tables (header and rows, e.g. SQL rows) and images – the one table model that the panels of
  26.10 show too.

### 26.6 – Open, search and editing inside one file system

One vocabulary of operations, each a job with an entry address; the profile's capabilities turn filemar's commands
on; filemar asks (inline name, confirmation) and the plugin does it.

- [ ] Capabilities in the profile: `CAN_OPEN`, `CAN_RENAME`, `CAN_DELETE`, `CAN_CREATE`, `CAN_COPY`, `CAN_MOVE`,
  `CAN_SEARCH`, `HAS_TRASH`.
- [ ] Open: `open(entries, target)` for file entries (double click, Enter, context menu; default, new tab, new
  window) when the plugin has `CAN_OPEN`; without it filemar's viewer or another program (26.8). filemar enters
  folders itself.
- [ ] Search: a read of a level with a query (`PROVIDE_SEARCH`), answered in batches like any read, matches on deeper
  levels with their `chain` (server-side `find`, SQL `LIKE`, …); the quick filter works on the loaded entries as
  everywhere.
- [ ] Rename: filemar's inline rename (F2), `rename(entry, name)`.
- [ ] Delete: Del / Shift+Del with filemar's confirmation (no trash unless `HAS_TRASH`), `delete(entries)` – whole
  folders, done by the plugin.
- [ ] New folder / new item: `create(level, kind, name)` after filemar's inline name entry.
- [ ] Copy and move inside the plugin's own file system (cut / copy / paste, drag within filemar):
  `transfer(sources, target, move)`, done by the plugin (server-side where it can).
- [ ] The job's answer ends the operation (done, or the error text); the plugin updates lists with
  `entries_changed`; a job that reports progress shows a card in filemar's operations panel (pause and cancel go to
  the plugin as job events). No undo for plugin operations.

### 26.7 – Copy and move between real and virtual folders

Uses the streams of 26.4 and `stat`, `create`, `delete` and the reads; adds no request of its own.

- [ ] A file system abstraction in filemar's file operation engine: local folders keep their current code path
  (static dispatch, no regression), a plugin's file system works through the jobs.
- [ ] Copy / move local → virtual (upload), virtual → local (download) and between two plugins' file systems; paste,
  drops and cut / paste into and out of virtual folders. Two levels of one file system use `transfer` (26.6).
- [ ] Conflicts (Replace, Skip, Keep both) with the target's metadata; progress, pause and cancel in the operations
  panel; resume where the plugin can (`CAN_SEEK`).
- [ ] Times of written entries: a field of the write's finish, not a call of its own.
- [ ] The local name of an entry copied or moved out: its id and label may hold characters Windows or Linux forbid.
- [ ] Throughput measured on real hardware (test plugin against a local copy).

### 26.8 – Other programs and drag out

- [ ] Open a virtual file in another program (and Open with): filemar fetches it through the stream into its private
  cache (26.4), opens it and writes it back when it changes (with a question when the remote file changed meanwhile);
  its local name follows the rule of 26.7.
- [ ] Drag out of a virtual folder into other programs: fetched first (Linux and Windows); later Windows virtual
  files (FileDescriptor / FileContents) without fetching first.

### 26.9 – The plugin decides filemar's UI in its virtual file systems

Decided by the user (2026-11-14): while a list shows a level of a plugin's virtual file system, the plugin decides
everything filemar offers around it – toolbar, menu bar, context menus, views, panes, favorites, status bar. filemar's
own offers appear there only when the plugin asks for them (e.g. an SQL plugin showing a database has no use for "New
folder", filemar's context menu of items, thumbnails or icon views). All of it is fields of the level profile.

- [ ] Commands of the profile: which of filemar's commands are offered in the level (toolbar buttons, menu bar,
  context menus of entries and of the background; shortcuts and the command palette follow). Commands it does not
  name are hidden there, not shown disabled. A named command that needs a capability the profile lacks stays hidden.
- [ ] Taking over filemar's commands: New folder / New item ("New share" on NFS, "New FTP folder"), Copy, Paste,
  Delete, Rename, Refresh, Properties, Add to favorites, … keep their place, shortcut and icon (the title may be the
  plugin's) and run one of the plugin's commands with the level and the selected entries instead of the operation of
  26.6.
- [ ] The plugin's own toolbar buttons (also with a drop-down), menu bar entries and context menu items only for its
  virtual file systems (`MENU_OWN_FOLDERS`); other plugins' items do not appear there.
- [ ] Submenus everywhere: `MenuItem.parent` (e.g. "Export ▸ CSV / JSON").
- [ ] Favorites: when the profile allows it, entries or levels can be favorites (databases, tables), stored as their
  addresses and opened like other favorites.
- [ ] The status bar shows the plugin's items.

### 26.10 – Surfaces: panels and views of filemar's widgets

- [ ] One registration for everything a plugin shows itself: `register_surface(Surface { id, title, icon, place,
  content, targets })` – place: a view of the list area, the preview pane or the details pane; content: widgets
  (this sub-phase) or a canvas (26.11); targets: real folders, the plugin's own virtual folders or all. Tabs, address
  bar and navigation pane stay around a view.
- [ ] Widget content: the form fields of 26.1 docked instead of in a dialog, live in both directions (the plugin
  sets values, states and errors; changes come as events), plus a text editor, buttons and the table of 26.5 – e.g.
  an SQL editor with Run and the result below.
- [ ] Views in the View menu, the command palette and per tab. In the plugin's own virtual folders the profile names
  the views offered there: only the plugin's unless it asks for filemar's built-in ones (Details, List, Tiles, icons,
  thumbnails; per level, which of them). In real folders a plugin's views come in addition to filemar's.

### 26.11 – Canvas: views drawn by plugins

- [ ] Canvas content of a surface: `canvas_present(surface, &DisplayList)` – rectangle (fill, border, radius), line /
  polyline, filled polygon, text (size, alignment, theme font), image (icon or RGBA), clip, 2D transform (pan / zoom
  without a new list), opacity; colors as `Color { light, dark }` or a theme role (text, accent, selection,
  background).
- [ ] 3D stays in the plugin: it projects its scene onto 2D polygons and sorts them by depth (FSN: three visible faces
  per block, platforms, connecting lines, labels); no 3D engine in filemar.
- [ ] Hit areas: an element may carry a hit id, an entry address or path and a tooltip; filemar shows the tooltip, the
  context menu for that address (the full menu for real files, the profile's for virtual entries), opens / enters on
  double click and takes part in the selection.
- [ ] Input to the plugin: pointer (down, up, move, wheel, drag, modifiers, hit id), keys while focused (filemar's
  shortcuts first), size and scale, focus, visibility (a hidden tab stops animating), reduced motion.
- [ ] Animation: the plugin sends frames at its own pace; filemar paints only the newest and nothing while none
  comes; a limit of elements per frame keeps frames < 4 ms (logged when exceeded).
- [ ] A full-size image element lets a plugin render with an engine of its own (wgpu offscreen, software).
- [ ] The same canvas in the preview pane comes with the surface's place, not as a call of its own.

### 26.12 – Runtime: own process, shared memory

Changes no call of the API.

- [ ] `process = "own"` in `plugin.toml`: the plugin runs in a host process of its own (for heavy libraries such as
  database drivers, SSH, 3D), so its crash or hang takes down no other plugin.
- [ ] Shared memory under the streams, large images and canvas frames between filemar and a host; kept only where it
  beats the socket baseline of 26.4 on real hardware.

### 26.13 – Documentation of API 0.9

- [ ] Check the whole of 0.9 on Linux (headless sway) and Windows (VM) with the test fixture.
- [ ] `docs/plugins.md`: the version table row of 0.9, every new call in the reference, a chapter on file system
  plugins and plugin views with a small example of each; that entry ids must stay stable across restarts (sessions
  and history store the chains).

## Phase 27 – filemar's plugins on API 0.9

Planned (user, 2026-11-14); starts after 26.13.

- [ ] Port filemar's own plugins (`plugins/`) and the test plugins to 0.9.
- [ ] Remove every call, event and flag that 0.9 replaced from the ABI, the SDK, the host and filemar;
  `API_MINOR_MIN` becomes 9: `DATA_ITEMS` (entries with a real path), `VIRTUAL_PREFIX` paths, `virtual_path` and
  `FmProvideRequest::argument` (`entries_path`, segments), `VIRTUAL_EDITABLE`, `VIRTUAL_FOLDER_COLUMN` and the
  `sort`, `sort_order`, `group_by` and `view` of `FmVirtualFolder` (the profile), a name in `FmNavigate::select`
  (a full path or an entry address).
- [ ] Decide "Connect to server" (phase 23): a file system plugin or the core.

## Decided, not done yet (user, 2026-11-13)

- [ ] **Memory on Windows:** the self-test measures mimalloc's committed memory there (108.4 MB at the end of the
  release self-test on the VM, about 57 MB of it free blocks still committed), the resident pages on Linux. Measure
  Windows like Linux (working set of mimalloc's regions), try `mi_collect(true)` before the measurement to see how
  much is reclaimable, then measure again.

## Todo (no phase yet)

- [ ] **Memory check of the 100k virtual folder after other groups** (self-test, 2026-11-14): "Own memory with the
  100k virtual folder" stays within 100 MB when the group `plugins` runs alone (91.8 MB) but not after `reload`,
  `show` and `rename` (104.9 MB before phase 26.2, 106.2 MB after): what those groups leave behind counts.
- [ ] **Language plugin** (user, 2026-11-13): a plugin that adds UI languages – several – from external gettext
  files (`<code>.po`), next to the languages built into filemar. The core knows only its built-in catalogs today
  (`i18n::Language` indexes them); a plugin API way to hand filemar catalogs is needed (API change, propose first).
- [ ] Memory peak of the plugin message pump and of decoding plugin messages in the 100k virtual folder (about
  61 MiB of the 110 MiB peak on Windows; user's own topic): e.g. folder data in pieces.
- [ ] **Mouse-down lost while filemar is starved of CPU** (headless sway, 2026-11-13): with filemar stopped 90 % of
  the time (SIGSTOP / SIGCONT) the mouse-down of a click never reaches the window's elements, the mouse-up does;
  this hits cards and list rows alike. At normal speed every click arrives. GPUI's dispatch code shows no reason, so
  the loss is in its Wayland input path or in the test setup; check whether the VM (WARP, slow frames) loses clicks.

## Not verified yet

Windows (built and clippy clean; the self-test passes on the VM with WARP; everything below never tried by hand):

- Memory and performance numbers on real hardware (testers; the VM's numbers do not count).
- Moving to another drive, USB stick plugged in and ejected, pasting from the RDP host, Outlook attachments, IME,
  AltGr, run as administrator, `\\server` share lists, network change, Snap layouts on hover.
- Explorer drops with Shift / Ctrl, onto a folder or a tab; Pause / Resume / Cancel on a running operation card;
  cmd and Git Bash shells.
- Git plugin (git), Blu-ray plugin (VLC / mpv), installing plugin packages.
- Windows packaging (`deploy.ps1`), WinHTTP update download, named pipes without time limits (a silent client keeps
  one of 8 places).

Linux:

- Clipboard with GNOME / KDE, the tray; drag and drop with Nautilus / Dolphin on Hyprland.
- Eject / mount with a real removable drive; "Connect to server" with a successful login; tags on FAT / exFAT.
- AppImage, `.deb` and the Codeberg upload.
