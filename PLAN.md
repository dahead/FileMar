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
| 26 – Plugin API 0.9: forms, virtual file systems, views drawn by plugins | **in progress**: forms and stored secrets (26.1) done; 26.2 (listing) in progress; sub-phases up to 26.11, one at a time |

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

- `API_MINOR` becomes 9 with the first sub-phase; later sub-phases add to 0.9 as long as no filemar release ships in
  between (once a release has shipped 0.9, the next addition is 0.10). Every change of the IPC messages bumps
  `PROTOCOL_REVISION`. Plugins of 0.8 and older run unchanged.
- Order (user, 2026-11-14): the API with its core side in 26.1–26.10, then the documentation (26.11), then plugins,
  if any. No plugin is developed before that.
- A test fixture (`tests/vfs-plugin`, an in-memory file system next to `tests/fault-plugin`, never shipped) grows
  with each sub-phase; the self-test group `plugins` checks each sub-phase with it.
- Nothing in filemar touches the disk with the path of a virtual entry; local folders keep every performance target.

### 26.2 – Virtual file systems: listing

Decided by the user (2026-11-14):

- [ ] **One model for every virtual folder:** a virtual folder lists entries (`Provided::Entries { entries, status,
  selected, address, title, columns }`; `selected`: entry ids). An entry may carry a real path: then it is a real
  file or folder shown in the virtual folder (open, copy, Properties act on the real item; filemar reads its metadata
  from the disk unless the plugin hands it; a folder entry with a real path leads into the real folder). So tag
  folders (real files only), SFTP (none) and mixtures are the same model. The path lists of plugins of 0.4–0.8
  (`DATA_ITEMS`) are translated at the entrance into entries with real paths; inside filemar there is only the one
  model.
- [ ] **Scheme and separator:** every virtual folder of 0.9 registers a scheme and a separator (`/` SFTP, `\` a
  registry, `.` SQL; `tags://Red`). The first plugin to register a scheme keeps it; a later registration of it is
  refused with a warning naming the plugin that owns it, which has to be turned off first. Folders of 0.4–0.8
  plugins (no scheme) keep their address "<title> › <argument>".
- [ ] **Locations are chains of segments**, each any string (also `.`, `..`, `/`, empty – no reserved values). The
  plugin gets `segments` in the request and builds paths with `Host::entries_path(folder, &segments)`; filemar
  encodes the chain reversibly in its path string (history, tabs, session), the plugin never parses it.
- [ ] **An entry:** `id` (unique in its level: its segment in the chain and the key for selection, changes and later
  rename / delete), `label` (display name; sort, filter and type-ahead use it), kind (file, folder, link, other),
  optional real path, size, modified, created (each optional: an empty cell, never "0 KB"; missing values sort last
  in either direction), hidden, icon (a registered icon; else from the extension, a folder icon for folders),
  `type_name` (the Type column), tooltip, `cells` for the plugin's columns. Their texts in one arena per list, no
  allocation per entry. An id twice in one answer is the plugin's error: filemar refuses the whole answer and says
  so (plugin and id).
- [ ] **Levels:** a folder entry is entered (its id appended to the chain, the plugin asked again); Up drops the last
  segment and ends at the folder without segments; history, tabs, session, window title and breadcrumbs (one per
  segment, named by the level's `title`, else its segment) work on that path. Opening a file entry does nothing
  until 26.4.
- [ ] **Address:** the answer's `address`, else `<scheme>://` and the segments joined by the folder's separator; Copy
  path of an entry: the address, the separator, its id. The address bar checks typed text in this order: filemar's
  own names ("This PC", the trash, …), absolute local paths, registered schemes (`ProvideReason::Resolve` to the
  owning plugin), and while a virtual folder is shown everything else goes unchanged to its plugin with the current
  chain as base (`..`, `.`, `a/b` are the plugin's to interpret). The plugin answers segments (`Provided::Path`) or
  an error. Address completion is off in virtual folders.
- [ ] **Jobs:** an answer that comes later is tied to its call by a job id, which is the IPC's existing call number
  (no second counter, no allocation): a read answers `Provided::Pending`, then `host.set_entries(job, batch, done)`
  from any thread (a batch may end the read with a message); Resolve may answer `Pending` too (a connection with a
  password form takes longer than a blocking call may), then `host.resolved(job, …)`. Synchronous answers and calls
  the plugin starts by itself (`entries_changed`) need no id. Lists asking for a location that is being read join
  its job (path → job, only while it runs); the list shows the first batch at once; `Event::FolderCancelled { job,
  path }` when the last list waiting for it leaves.
- [ ] **Messages** (`Provided::Message { text, command }`, e.g. "Not connected" with a button running a plugin
  command) and errors are shown as filemar shows its own today: centered in the empty list, the button below; Refresh
  retries. A read that fails after entries are shown puts its error in the status bar (filemar's existing message
  path), for filemar's own folders too (today that error is shown nowhere); a plugin's button follows as a link.
- [ ] **Held locations:** `VIRTUAL_CACHE`: filemar keeps visited levels in the list's cache and shows them without
  asking the plugin (Refresh asks); `host.entries_changed(path, added, changed, removed)` updates lists and cached
  levels in place, keeping selection and scroll position. `host.get_held_folders()` lists every location of the
  plugin a list shows or caches; `Event::FolderReleased { path }` when no list shows or caches it any more (also when
  the cache or the memory budget drops it).
- [ ] **Columns:** the plugin decides every column of its folder per answer, in its order – filemar's built-in ones
  (Name, Size, Modified, Created, Type, …; Name too is optional) and its own registered columns; the user's column
  choice does not apply there.
- [ ] 100,000 entries: compact encoding in the protocol (strings in one buffer); benchmark and self-test figure.
- [ ] Every filemar command that would touch the disk is off for entries without a real path (audit of every file
  system call on item paths – `::Plugin:…` is a relative path on Linux); Open, Open in new tab, Copy path, View,
  Sort, Group, Refresh and Select all stay.

### 26.3 – Look: icons, previews, properties

- [ ] `register_icon` with several sizes (16 / 32 / 48 / 256 px) and a dark variant.
- [ ] The Thumbnail, Preview, Properties and Viewer providers (incl. Save) are asked for virtual entries too; the
  General page of Properties comes from the entry's metadata.
- [ ] `Document` gets tables (header and rows, e.g. SQL rows) and images.
- [ ] Navigation pane: entries with `has_children`, their children asked from the plugin when expanded (e.g.
  server ▸ database ▸ table), through the reads, jobs and held locations of 26.2.

### 26.4 – Interaction: open, context menu, search

- [ ] `Event::Open { paths, target }` for file entries (double click, Enter, context menu; default, new tab, new
  window); filemar enters folders itself.
- [ ] `MENU_OWN_FOLDERS`: a menu item only in the plugin's own virtual folders; other plugins' items do not appear
  there.
- [ ] Submenus: `MenuItem.parent` (e.g. "Export ▸ CSV / JSON").
- [ ] Search: `ProvideReason::Search { query }`, the plugin answers matches as entries in batches (server-side `find`,
  SQL `LIKE`, …); the quick filter works on the loaded entries as everywhere. Matches lie on several levels, so an
  entry gets a chain relative to the searched folder (`FmEntry` grows by its `size`).

### 26.5 – Editing inside a virtual file system

- [ ] Capabilities per answer (per level, like the columns of 26.2): `CAN_RENAME`, `CAN_DELETE`, `CAN_CREATE`, `CAN_COPY`, `CAN_MOVE`; filemar turns
  its commands on accordingly.
- [ ] Rename: filemar's inline rename (F2), `Event::Rename { path, name }`.
- [ ] Delete: Del / Shift+Del with filemar's confirmation (a virtual file system has no trash unless the plugin says
  so), `Event::Delete { paths }`.
- [ ] New folder / new item: `Event::Create { folder, kind, name }` after filemar's inline name entry.
- [ ] Copy and move inside the plugin's own file system (cut / copy / paste, drag within filemar):
  `Event::Transfer { sources, target, move }`, done by the plugin (server-side where it can).
- [ ] Answers: `host.edit_done(id, Ok | Error(text))`; the plugin updates the list with `entries_changed`; long
  operations show a card in filemar's operations panel (progress, pause and cancel go to the plugin). No undo for
  plugin operations.

### 26.6 – The plugin decides filemar's UI in its virtual file systems

Decided by the user (2026-11-14): while a list shows a level of a plugin's virtual file system, the plugin decides
everything filemar offers around it – toolbar, menu bar, context menus, views, panes, favorites, status bar. filemar's
own offers appear there only when the plugin asks for them (e.g. an SQL plugin showing a database has no use for "New
folder", filemar's context menu of items, thumbnails or icon views).

- [ ] A UI profile per virtual folder (registration) and per level (answer): which of filemar's commands are offered
  there (toolbar buttons, menu bar, context menus of entries and of the background; shortcuts and the command palette
  follow). Commands it does not name are hidden there, not shown disabled.
- [ ] The plugin's own toolbar buttons (also with a drop-down), menu bar entries and context menus only for its
  virtual file systems (with `MENU_OWN_FOLDERS` of 26.4).
- [ ] Taking over filemar's commands: New folder / New item ("New share" on NFS, "New FTP folder"), Copy, Paste,
  Delete, Rename, Refresh, Properties, Add to favorites, … keep their place, shortcut and icon (the title may be the
  plugin's) and go to the plugin with the level and the selected entries; it does what fits its file system (copy
  a table). Builds on the capabilities of 26.5.
- [ ] Favorites: when the plugin registers it, entries or levels can be favorites (databases, tables), stored as
  their chains and opened like other favorites.
- [ ] Panes: the navigation pane tree (26.3); in the preview / details pane panels the plugin builds from filemar's
  widgets (text editor, buttons, drop-downs, check boxes, a result table) and keeps updating, e.g. an SQL editor with
  Run and the result below (the form fields of 26.1, docked instead of a dialog, live in both directions).
- [ ] Views: only the plugin's (26.10) unless it asks for filemar's; the status bar shows the plugin's items.

### 26.7 – Runtime: own process, fast data path

- [ ] `process = "own"` in `plugin.toml`: the plugin runs in a host process of its own (for heavy libraries such as
  database drivers, SSH, 3D), so its crash or hang takes down no other plugin.
- [ ] A fast path for bulk data between filemar and a host (shared memory) for file contents and images; measured
  against the socket.

### 26.8 – Copy and move between real and virtual folders

- [ ] A file system abstraction in filemar's file operation engine: local folders keep their current code path
  (static dispatch, no regression), a plugin's file system works through IPC: stat, list, read and write in chunks at
  offsets, mkdir, remove, rename, set times.
- [ ] Copy / move local → virtual (upload), virtual → local (download) and between two plugins' file systems; paste,
  drops and cut / paste into and out of virtual folders.
- [ ] Conflicts (Replace, Skip, Keep both) with the target's metadata; progress, pause and cancel in the operations
  panel; resume where the plugin can.
- [ ] The local name of an entry copied or moved out: its id and label may hold characters Windows or Linux forbid.
- [ ] Throughput measured on real hardware (test plugin against a local copy).

### 26.9 – Other programs and drag out

- [ ] Open a virtual file in another program (and Open with): filemar fetches it into its private temp folder, opens
  it and writes it back when it changes (with a question when the remote file changed meanwhile); its local name
  follows the rule of 26.8.
- [ ] Drag out of a virtual folder into other programs: fetched first (Linux and Windows); later Windows virtual
  files (FileDescriptor / FileContents) without fetching first.

### 26.10 – Views drawn by plugins (canvas)

- [ ] `host.register_view(View { id, title, icon, targets })`: a view in the View menu, the command palette and per
  tab, for real folders, the plugin's own virtual folders or all; tabs, address bar and navigation pane stay around it.
- [ ] Several views per plugin (user, 2026-11-14), each selectable as a view like filemar's own. In the plugin's own
  virtual folders the View menu (and the palette, zoom) offers only the plugin's views; filemar's built-in ones
  (Details, List, Tiles, icons, thumbnails) appear there only when the plugin asks for them (per folder, which of
  them). In real folders a plugin's views come in addition to filemar's.
- [ ] Drawing: `host.canvas_present(canvas, &DisplayList)` – rectangle (fill, border, radius), line / polyline, filled
  polygon, text (size, alignment, theme font), image (icon or RGBA), clip, 2D transform (pan / zoom without a new
  list), opacity; colors as `Color { light, dark }` or a theme role (text, accent, selection, background).
- [ ] 3D stays in the plugin: it projects its scene onto 2D polygons and sorts them by depth (FSN: three visible faces
  per block, platforms, connecting lines, labels); no 3D engine in filemar.
- [ ] Hit areas: an element may carry a hit id, a path and a tooltip; filemar shows the tooltip, its own context menu
  for that path (the full menu for real files), opens / enters on double click and takes part in the selection.
- [ ] Input to the plugin: pointer (down, up, move, wheel, drag, modifiers, hit id), keys while focused (filemar's
  shortcuts first), size and scale, focus, visibility (a hidden tab stops animating), reduced motion.
- [ ] Animation: the plugin sends frames at its own pace; filemar paints only the newest and nothing while none
  comes; a limit of elements per frame keeps frames < 4 ms (logged when exceeded).
- [ ] A full-size image element lets a plugin render with an engine of its own (wgpu offscreen, software), fast
  through the data path of 26.7.
- [ ] Later option: the same canvas in the preview pane (`Provided::Canvas`).

### 26.11 – Documentation of API 0.9

- [ ] Check the whole of 0.9 on Linux (headless sway) and Windows (VM) with the test fixture.
- [ ] `docs/plugins.md`: the version table row of 0.9, every new call in the reference, a chapter on file system
  plugins and plugin views with a small example of each; that entry ids must stay stable across restarts (sessions
  and history store the chains).

## Decided, not done yet (user, 2026-11-13)

- [ ] **Memory on Windows:** the self-test measures mimalloc's committed memory there (108.4 MB at the end of the
  release self-test on the VM, about 57 MB of it free blocks still committed), the resident pages on Linux. Measure
  Windows like Linux (working set of mimalloc's regions), try `mi_collect(true)` before the measurement to see how
  much is reclaimable, then measure again.

## Todo (no phase yet)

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
