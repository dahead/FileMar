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
| 26 – Plugin API 0.9: forms, virtual file systems, views drawn by plugins | **in progress**: forms and stored secrets (26.1), listing virtual file systems (26.2), the foundation (26.3: entry addresses, jobs, level profiles) and streams (26.4) done, checked on Linux (headless sway); next 26.5 (re-cut of the API's types: nodes, one type per request), then 26.6 (the other types that serve several purposes); sub-phases up to 26.15, one at a time |
| 27 – filemar's plugins on API 0.9, replaced calls removed | **planned**, after 26.15 |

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
- One type per purpose (user, 2026-11-14): no struct or enum of which a field counts only for some `kind` or
  `reason`. Every request, answer, event, operation and action is a type of its own with exactly its fields and a
  name that says what it is for; a request fixes the type of its answer. `WriteFlags` is the model: one purpose,
  every field always valid.
- An interface, not a file system (user, 2026-11-14): the general part of the API knows nodes, node types and fields
  that the plugin defines, usable for anything a plugin author thinks of (SFTP folders, SQL tables, commits, a box of
  tools). Nothing in it presumes files – no size, dates, extension or file / folder / link built in. What files have
  is a set of definitions like any plugin's, which the SDK ships ready to register.
- `API_MINOR` becomes 9 with the first sub-phase; later sub-phases add to and change 0.9 as long as no filemar release
  ships in between (once a release has shipped 0.9, the next addition is 0.10). Every change of the IPC messages bumps
  `PROTOCOL_REVISION`.
- Order (user, 2026-11-14): the API with its core side in 26.1–26.14, then the documentation (26.15), then plugins
  (phase 27). No plugin is developed or changed before that.
- A test fixture (`tests/vfs-plugin`, an in-memory file system next to `tests/fault-plugin`, never shipped) grows
  with each sub-phase; the self-test group `plugins` checks each sub-phase with it.
- Nothing in filemar touches the disk with the path of a virtual entry; local folders keep every performance target.

### Order and shared building blocks

Reordered on 2026-11-14 so that nothing is built twice. Four building blocks are made once, in 26.3 and 26.4, and
every later sub-phase only uses them:

| Building block | Made in | Used by |
|---|---|---|
| **Node model**: node types and fields the plugin defines, nodes that carry an id, a label, a type and values | 26.5 | everything that shows or names a node: list, navigation pane, panes, profiles, Properties, menus, operations |
| **Entry address** (the address of a node from 26.5 on): one path names an entry everywhere (the level's chain plus the entry's id) | 26.3 | providers, open, search, edits, transfers, favorites, drags, hit areas of views |
| **Job**: every request to a file system plugin has a job id, may answer later, reports progress, is cancelled one way | 26.3 | reads, addresses, previews, thumbnails, edits, transfers, streams, search |
| **Level profile**: one registered description of how a level is shown (fields as columns, commands, views, panes; what can be done with a node is its type's matter from 26.5 on) | 26.3, grows by fields | 26.5 (fields), 26.7 (look), 26.11 (commands, menus), 26.12 / 26.13 (views, panes) |
| **Stream**: reading and writing the contents of an entry in chunks at offsets | 26.4 | previews, thumbnails, the text viewer, copy and move, other programs, drag out, image elements |

What the old order would have built twice, and where it is now:

- Late answers: `set_entries` and `resolved` (26.2), then `edit_done`, then answers for search, transfers and file
  contents – now one answer call per job (26.3).
- Delete, rename and new folder three times: as events (old 26.5), as primitives of the file operation engine (old
  26.8) and as commands taken over (old 26.6) – now one operation vocabulary (26.8) that the engine (26.9) and the
  taken-over commands (26.11) use.
- Which commands a level offers twice: capabilities (old 26.5) and the UI profile (old 26.6) – now one gate fed by
  the level profile.
- Menus twice: `MENU_OWN_FOLDERS` and submenus (old 26.4), the plugin's own menus (old 26.6) – now together in 26.11.
- File contents four times: previews (old 26.3), copy (old 26.8), other programs and drag out (old 26.9), image
  elements (old 26.10) – now streams (26.4) first.
- A plugin's own UI twice: docked panels of widgets (old 26.6) and views on a canvas (old 26.10) – now one
  registration of a surface (26.12) with its kinds of content (nodes and widgets 26.12, canvas 26.13).
- `FmEntry` grown twice (`has_children`, the chain of a search match) – now once (26.3).
- The transport of bulk data: the stream calls are the same over the socket and over shared memory, so shared memory
  (26.14) is a change inside filemar and the host, not of the API.

The API of 0.9 is complete with 26.13; 26.14 changes no call of it (only `process` in `plugin.toml`).

What 26.3 built and the later sub-phases take up:

- A call that takes a path takes an entry address. `navigate`, `select`, `refresh`, `entries_changed`,
  `level_changed`, folder data and Copy path work with it; `open`, `open_with`, `set_favorite`, `file_operation`,
  `show_properties` and `show_preview` answer `UNSUPPORTED` for a virtual entry until their sub-phase carries them
  there (26.7: Properties, preview; 26.8: open, favorites, operations inside one file system; 26.9: `file_operation`
  across file systems).
- `EVENT_JOB_PAUSED` and `EVENT_JOB_RESUMED` exist with filemar's side (`control_job`); nothing sends them until a
  card offers Pause (26.8 / 26.9).
- The progress of a pending read shows as text in the status bar; jobs with a card (26.8) show it there.
- filemar starts a job for the entries, the description and the address of a level. A provider asked about a
  virtual entry (26.7) is a job in the host already; filemar's side still calls providers with the call timeout.
- The profile holds the columns and the sort, grouping and view of a level's first show; a level without
  capabilities is read-only.

What 26.4 built and the later sub-phases take up:

- The plugin answers `PROVIDE_STAT` (one entry as `DATA_ENTRIES`), `PROVIDE_READ` (`DATA_BYTES`, at most 16 MiB,
  `BYTES_END`) and `PROVIDE_WRITE` (`WRITE_CREATE`, `WRITE_TRUNCATE`, `WRITE_FINISH`, `WRITE_DISCARD`; answered
  `DATA_SAVED`). filemar's side is `plugins/vfs/stream` (`stat`, `Reader` with four requests ahead of 1 MiB each –
  one where the level cannot seek –, `Writer` with one write on its way, both cancelled by their caller's `stop`)
  and `plugins/vfs/cache` (copies in the temp folder that grow from the entry's start as far as asked – `range` –
  or to its end – `fetch` –, at most 512 MiB kept, the copies unused longest go first). Nothing in filemar's UI uses them yet: previews, thumbnails and the viewer come in 26.7,
  transfers in 26.9, other programs in 26.10.
- `host.read` reads a real file in the host process and asks filemar for a virtual entry; where the entry's level
  cannot seek, filemar reads the entry from its start into its cache only as far as the range needs and goes on
  from there for the next range. Its `job` argument ties a read to the job of the plugin it serves: cancelling
  that job ends the read (`CANCELLED`) and the request to the entry's plugin. A provider asked about a virtual
  entry passes its job (26.7). An own entry read on the thread of the plugin's calls is `DEADLOCK`.
- No request has a time limit: a wait ends with the answer, an error, its owner's cancel or the end of the plugin.
  The heartbeat watches the plugins instead (filemar pings the host while calls are open; every host function and
  `beat` answer; after `plugin_heartbeat_misses` unanswered requests a bar asks the user: Wait / Turn off).
  Provider calls for a plugin that does not respond end without an answer. What the consumers of 26.7 – 26.10
  still owe to this rule: each wait of theirs ends with its reason (thumbnails with their list, a preview with
  the selection, a viewer with its tab), a wait longer than 400 ms shows "Waiting for <plugin> …" with the job's
  progress and a way to cancel in the status bar, and each plugin has a limit of open jobs so that a silent one
  holds up only requests to itself.
- The capabilities of an entry are those of the profile of the level it lies in; a level no list visited in this
  run is described first (`PROVIDE_LEVEL`).
- `Writer` can go on at an offset (`CAN_SEEK`), which nothing calls yet (resume, 26.9); the time of a written
  entry is a field of the finishing write, added in 26.9.

### 26.4 – Contents of entries: streams

- [ ] Throughput of the socket measured on real hardware with the test plugin (the baseline for 26.14): the
  self-test group `plugins` notes it ("stream over the socket, 256 MiB: …" for reads with chunks of 256 KiB, 1 MiB
  and 4 MiB and for writes); set the chunk size (`stream::CHUNK`) by those numbers.

### 26.5 – Re-cut: nodes, and one type per request

Decided by the user (2026-11-14) after reading the API of 26.1 – 26.4: its types follow filemar's file list and the
provider call of API 0.5 instead of being an interface. Found in the review of `crates/filemar-plugin-api`:

- `FmProvideRequest` / `ProvideRequest` serves six provider kinds and eight reasons; most of its fields count for
  one of them (`pixels`, `paths`, `argument`, `text`, `segments`, `offset`, `length`, `bytes`, `flags`).
- `FmProvided` holds fourteen kinds of answer in one struct of 22 fields, filled by one function (`with_raw`);
  `job_answer` takes the same struct "of the kinds its topic allows".
- `FmEntry` / `Entry` is a file: `kind` (file, folder, link, other), `bytes`, `modified`, `created`, `real_path`, an
  icon by the extension; the built-in columns of a profile are a file's (`size`, `modified`, `created`, `type`,
  `folder`), and the capabilities speak of "file entries".
- Names that say nothing or say it twice: `provide`, `Provided`, `with_raw`, `DATA_*`; one address is called
  `path`, `entries_path`, `entries_address`, `folder` and `segments` depending on the call.

Processes, the IPC, the heartbeat, jobs, addresses, levels held and updated in place, forms, secrets and streams
stay as built. This sub-phase changes the types that travel over them and adds no feature.

- [ ] **Node types** (`register_node_type`, at any time): id, label (the text of the Type column and of Properties),
  icon, `container` (entering it shows its children), and what can be asked of its nodes – the capabilities move here
  from the profile (`CAN_READ`, `CAN_WRITE`, `CAN_SEEK`; 26.8 adds the others). A plugin registers the types it
  thinks of: `table`, `row`, `commit`, `share`, `tool`.
- [ ] **Fields** (`register_field`, at any time): id, title, description, kind (text, number, size in bytes, time,
  real path), width, alignment, and whether filemar sorts, groups and filters by it. filemar formats and compares a
  value by its field's kind. One definition for the columns of nodes and for a plugin's columns in real folders: it
  takes the place of `FmColumn`.
- [ ] **Nodes** take the place of `FmEntry`: id, label, node type, flags (hidden, has children), its values for the
  fields the profile of its level lists, and the chain of a node that lies deeper. Nothing else: a size and a time
  are values of fields; the icon is its type's (none: a folder for a container, by the label's extension for a type
  with contents); a real file the node stands for is its value of a field of the kind real path.
- [ ] **Profiles** list fields by id (the label is always the first column) and keep the sort, grouping and view of
  the first show. `ENTRY_COLUMNS` and the `plugin:` prefix go; the Type column is the label of the node's type; the
  place of a deeper node (the column `folder` today) is a switch of the profile.
- [ ] **The file set in the SDK**: the node types `file`, `folder` and `link` and the fields `size`, `modified` and
  `created`, registered with one call by a plugin whose nodes are files (SFTP, FTP, SMB, NFS). The test fixture
  `vfs-plugin` uses it for one root and node types of its own for another.
- [ ] **Roots**: what registers a hierarchy (`FmVirtualFolder` with a scheme) becomes a root: id, title, icon,
  scheme, separator, and the node type and profile of its top level. "Virtual file system", "folder" and "entry"
  leave the names and texts of API 0.9: a node that is a container has children.
- [ ] **One function per request** in the plugin's table instead of `provide`: the children of a node (first show
  or refresh; asked for the list, the navigation pane or a pane), the description of a node, the address a typed
  text names, one node (`stat`), read, write; for real files: icon, thumbnail, preview, Properties rows, the text of
  a viewer tab, saving it. Each has a request struct with its own fields only, the job id among them.
- [ ] **One answer type per request**, the same at once and later: nodes in batches, a description, an address,
  bytes, written, an image, a preview (an image or a document), rows, a text. "Later", an error text and a message
  with a command are the result every request shares, not kinds of data. `FmProvided`, `with_raw`, `DATA_*` and
  `PROVIDE_*` have no part in 0.9.
- [ ] **The SDK**: one method of `Plugin` per request with its typed result (now, later, error); the conversion of a
  type to and from the ABI sits with that type. Names say the purpose, and an address is called an address in every
  call.
- [ ] **Fewer copies of a type**: a type exists as ABI struct, SDK type and IPC message today (and often once more
  in filemar). Try the SDK's owned types as the IPC messages (serde behind a feature that only the host turns on;
  plugins keep building without dependencies); keep it where it removes a definition without costing the 100k level.
- [ ] filemar's side follows: list, cache, addresses, streams, the self-test group `plugins`. Values go into the
  listing's arenas (no allocation per node); local folders keep every performance target and the 100k level of the
  test fixture its numbers.

### 26.6 – Re-cut: the other types that serve several purposes

The rule of 26.5 for what API 0.1 – 0.8 left behind. Found in the same review; the calls of 0.8 stay for the plugins
of 0.8 until phase 27, a plugin of 0.9 gets only the new ones.

- [ ] **Events**: `FmEvent` carries sixteen kinds in one struct (`value` is a button or a count; `text` an input, a
  list of errors, a language, a setting's value or the focused item; `id` a dialog, an operation, a progress or a
  job; `paths` full paths or names): one struct per event, handed to the plugin's `event` function with its kind.
  The SDK's `Event` enum has this shape already.
- [ ] **File operations**: `FmFileOperation` serves sixteen kinds (`target` is a folder, an archive, a path or a
  name; `sources` paths or trash ids; `format`, `level` and `attributes` count for one kind each): one struct per
  operation next to the options all of them share (conflict policy, select, window).
- [ ] **Tab and list actions**: `FmTabAction` serves twelve kinds through `group`, `text` and `value`: one call per
  purpose (a tab: activate, close, pin; groups; a list's view, sort, grouping, filter).
- [ ] **Dialogs**: `FmDialog` is five kinds; a message, a question, an input and a choice are forms with no field
  or one: one dialog (title, text, level, buttons, fields, keep open); `value`, `placeholder`, `choices` and
  `selected` go.
- [ ] **Form fields and settings**: `FmFormField` and `FmSetting` describe the same thing twice, each with `choices`
  and `min` / `max` that count for one kind: one description whose kinds carry their own details (a choice its
  values and labels, a number its range), used by forms and by the settings page.
- [ ] **Selecting**: `FmSelect` (`paths` or `pattern`, by `what`; `mode` ignored for two of five): by addresses, by
  pattern and all / none / invert as calls of their own.
- [ ] **Data for real folders**: `FmFolderData` mixes marks, cell texts (three parallel lists) and a status text,
  and names items by name, full path or address depending on the folder: three calls (the marks of items, the
  values of a field for items, the status text), an item always named by its full path or address.
- [ ] **Reading lists**: `get_list` answers file items (`FmItem`: size, times, attributes) for every list: a list of
  nodes answers nodes (address, type, values).
- [ ] **Navigation pane**: `FmSidebarEntry` (label, path, tooltip, icon, two colors) is a second kind of item next to
  nodes: a section names a node and shows its children (26.7 builds the tree on that).
- [ ] **Menu items**: `FmMenuItem` has `extensions` for files and `drive_kinds` for drives beside `targets`: one
  description per place (real files by extension, real folders, the background, drives by kind, nodes by node type).
- [ ] **Icons and providers**: `FmIcon::drive_kinds` says where an image is used (an icon is an image; the icon of
  drive kinds is a call of its own); `FmProvider::title` counts for Properties only (each kind registers with its
  own fields).
- [ ] **Progress**: three ways today – `progress_start` / `_update` / `_end` with `progress_cancelled` polled and
  `EVENT_PROGRESS`; `EVENT_OPERATION_PROGRESS` with `cancel_operation`; `job_progress` with `EVENT_JOB_CANCELLED`.
  Everything that takes long is a job (work the plugin starts itself, a file operation it asked for, a request of
  filemar) with one vocabulary: progress, cancel, pause, resume, end.

### 26.7 – Look: icons, tree, previews, properties

- [ ] `register_icon` with several sizes (16 / 32 / 48 / 256 px) and a dark variant.
- [ ] Navigation pane: a section shows the children of its node, asked for the navigation pane; nodes that have
  children expand and are asked for theirs. A hierarchy (server ▸ database ▸ table), a flat box of tools and the
  commits of a repository are the same to filemar. A click shows a container in the list or activates the node
  (26.8). Through the reads, jobs and held levels.
- [ ] Thumbnail, preview, Properties and viewer requests (incl. saving) are asked for nodes with contents by the
  rule for real files (extension of the label, order), as jobs; a plugin that reads contents does it with
  `host.read`. Where none answers and the node's type allows reading, filemar's own previews, thumbnails and text
  viewer work on the stream (size limits as for network folders; thumbnails stay off by default).
- [ ] Properties: the General page shows what the node has – its label, the label of its type, its address and its
  values (`stat`), each under the title of its field; tooltips show the same.
- [ ] `Document` gets images (user, 2026-11-14). It gets no tables: rows and columns are nodes with fields, shown
  in the list or in a pane of nodes (26.12).

### 26.8 – Activate, search and editing inside one root

One vocabulary of operations, each a job with node addresses; the capabilities of the node types turn filemar's
commands on; filemar asks (inline name, confirmation) and the plugin does it.

- [ ] Capabilities of a node type: for its nodes `CAN_ACTIVATE`, `CAN_RENAME`, `CAN_DELETE`, `CAN_COPY` and
  `CAN_MOVE`; for a container also `CAN_SEARCH`, `HAS_TRASH` and the node types that can be created in it.
- [ ] Activate: `activate(nodes, target)` (double click, Enter, context menu; default, new tab, new window) for
  node types with `CAN_ACTIVATE`. Without it filemar enters a container itself and opens a node with contents in
  its viewer or in another program (26.10).
- [ ] Search: a read of a level with a query, answered in batches like any read, matches on deeper levels with
  their `chain` (server-side `find`, SQL `LIKE`, …); the quick filter works on the loaded nodes as everywhere.
- [ ] Rename: filemar's inline rename (F2), `rename(node, name)`.
- [ ] Delete: Del / Shift+Del with filemar's confirmation (no trash unless `HAS_TRASH`), `delete(nodes)` – with
  everything below them, done by the plugin.
- [ ] New: "New" lists the node types the container's type names, by their labels ("Folder", "Table", "Share");
  `create(container, node type, name)` after filemar's inline name entry.
- [ ] Copy and move inside the plugin's own root (cut / copy / paste, drag within filemar):
  `transfer(sources, target, move)`, done by the plugin (server-side where it can).
- [ ] The job's answer ends the operation (done, or the error text); the plugin updates lists with the change call
  of its level; a job that reports progress shows a card in filemar's operations panel (pause and cancel go to the
  plugin as job events). No undo for plugin operations.

### 26.9 – Copy and move between real folders and nodes

Uses the streams of 26.4 and `stat`, `create`, `delete` and the reads; adds no request of its own. A container
stands for a folder and a node with contents for a file; other nodes are neither a source nor a target.

- [ ] A file system abstraction in filemar's file operation engine: local folders keep their current code path
  (static dispatch, no regression), a plugin's root works through the jobs.
- [ ] Copy / move local → root (upload), root → local (download) and between two plugins' roots; paste, drops and
  cut / paste into and out of containers. Two levels of one root use `transfer` (26.8).
- [ ] Conflicts (Replace, Skip, Keep both) with the target's values; progress, pause and cancel in the operations
  panel; resume where the node type can (`CAN_SEEK`).
- [ ] Times: a real file's times reach the plugin with the finish of the write, as values of the time fields of
  the target's level (not a call of its own); a node's time fields set the times of its local copy.
- [ ] The local name of a node copied or moved out: its id and label may hold characters Windows or Linux forbid.
- [ ] Throughput measured on real hardware (test plugin against a local copy).

### 26.10 – Other programs and drag out

- [ ] Open a node with contents in another program (and Open with): filemar fetches it through the stream into its
  private cache (26.4), opens it and writes it back when it changes (with a question when the node changed
  meanwhile); its local name follows the rule of 26.9.
- [ ] Drag out of a root into other programs: fetched first (Linux and Windows); later Windows virtual files
  (FileDescriptor / FileContents) without fetching first.

### 26.11 – The plugin decides filemar's UI in its roots

Decided by the user (2026-11-14): while a list shows a level of a plugin's root, the plugin decides everything
filemar offers around it – toolbar, menu bar, context menus, views, panes, favorites, status bar. filemar's own
offers appear there only when the plugin asks for them (e.g. an SQL plugin showing a database has no use for "New
folder", filemar's context menu of items, thumbnails or icon views). All of it is fields of the level profile.

- [ ] Commands of the profile: which of filemar's commands are offered in the level (toolbar buttons, menu bar,
  context menus of nodes and of the background; shortcuts and the command palette follow). Commands it does not
  name are hidden there, not shown disabled. A named command that needs a capability the node type lacks stays
  hidden.
- [ ] Taking over filemar's commands: New ("New share" on NFS, "New FTP folder"), Copy, Paste, Delete, Rename,
  Refresh, Properties, Add to favorites, … keep their place, shortcut and icon (the title may be the plugin's) and
  run one of the plugin's commands with the level and the selected nodes instead of the operation of 26.8.
- [ ] The plugin's own toolbar buttons (also with a drop-down), menu bar entries and context menu items for its
  roots only, a context menu item for the node types it names; other plugins' items do not appear there.
- [ ] Submenus everywhere: a menu item names its parent (e.g. "Export ▸ CSV / JSON").
- [ ] Favorites: when the profile allows it, nodes can be favorites (databases, tables), stored as their addresses
  and opened like other favorites.
- [ ] The status bar shows the plugin's items.

### 26.12 – Surfaces: panes and views of a plugin's own

- [ ] One registration for everything a plugin shows itself: `register_surface(Surface { id, title, icon, place,
  content, targets })` – place: a view of the list area, the preview pane, the details pane or a pane of the
  sidebar; content: nodes, widgets (both this sub-phase) or a canvas (26.13); targets: real folders, the plugin's
  own roots or all. Tabs, address bar and navigation pane stay around a view.
- [ ] Node content: the children of a node the plugin names, asked for that pane and shown as a list or a tree
  with the fields of its profile; selection, activation, context menu and changes work as in the list.
- [ ] Widget content: the form fields of 26.1 docked instead of in a dialog, live in both directions (the plugin
  sets values, states and errors; changes come as events), plus a text editor and buttons – e.g. an SQL editor
  with Run; its result is a level of nodes in the list.
- [ ] Views in the View menu, the command palette and per tab. In the plugin's own roots the profile names the
  views offered there: only the plugin's unless it asks for filemar's built-in ones (Details, List, Tiles, icons,
  thumbnails; per level, which of them). In real folders a plugin's views come in addition to filemar's.

### 26.13 – Canvas: views drawn by plugins

- [ ] Canvas content of a surface: `canvas_present(surface, &DisplayList)` – rectangle (fill, border, radius), line /
  polyline, filled polygon, text (size, alignment, theme font), image (icon or RGBA), clip, 2D transform (pan / zoom
  without a new list), opacity; colors as `Color { light, dark }` or a theme role (text, accent, selection,
  background). Each element is a type of its own with its fields.
- [ ] 3D stays in the plugin: it projects its scene onto 2D polygons and sorts them by depth (FSN: three visible faces
  per block, platforms, connecting lines, labels); no 3D engine in filemar.
- [ ] Hit areas: an element may carry a hit id, the address of a node or a real path, and a tooltip; filemar shows
  the tooltip, the context menu for that address (the full menu for real files, the profile's for nodes), activates
  / enters on double click and takes part in the selection.
- [ ] Input to the plugin: pointer (down, up, move, wheel, drag, modifiers, hit id), keys while focused (filemar's
  shortcuts first), size and scale, focus, visibility (a hidden tab stops animating), reduced motion – one event
  type each.
- [ ] Animation: the plugin sends frames at its own pace; filemar paints only the newest and nothing while none
  comes; a limit of elements per frame keeps frames < 4 ms (logged when exceeded).
- [ ] A full-size image element lets a plugin render with an engine of its own (wgpu offscreen, software).
- [ ] The same canvas in the preview pane comes with the surface's place, not as a call of its own.

### 26.14 – Runtime: own process, shared memory

Changes no call of the API.

- [ ] `process = "own"` in `plugin.toml`: the plugin runs in a host process of its own (for heavy libraries such as
  database drivers, SSH, 3D), so its crash or hang takes down no other plugin.
- [ ] Shared memory under the streams, large images and canvas frames between filemar and a host; kept only where it
  beats the socket baseline of 26.4 on real hardware.

### 26.15 – Documentation of API 0.9

- [ ] Check the whole of 0.9 on Linux (headless sway) and Windows (VM) with the test fixture.
- [ ] `docs/plugins.md`: the version table row of 0.9, every call in the reference, a chapter on roots, node types,
  fields and nodes and one on surfaces, with a small example of each (a root of files with the file set, a root of
  node types of the plugin's own); that node ids must stay stable across restarts (sessions and history store the
  chains).

## Phase 27 – filemar's plugins on API 0.9

Planned (user, 2026-11-14); starts after 26.15.

- [ ] Port filemar's own plugins (`plugins/`) and the test plugins to 0.9.
- [ ] Remove every call, event, struct and flag that 0.9 replaced from the ABI, the SDK, the host and filemar;
  `API_MINOR_MIN` becomes 9:
  - replaced by 26.2 – 26.4: `DATA_ITEMS` (entries with a real path), `VIRTUAL_PREFIX` paths, `virtual_path` and
    `FmProvideRequest::argument`, `VIRTUAL_EDITABLE`, `VIRTUAL_FOLDER_COLUMN` and the `sort`, `sort_order`,
    `group_by` and `view` of `FmVirtualFolder`, a name in `FmNavigate::select`;
  - replaced by 26.5: `provide` with `FmProvideRequest`, `FmProvided`, `PROVIDE_*` and `DATA_*`, `FmProvider` in one
    struct for all kinds, `FmEntry`, `FmVirtualFolder`, `FmColumn`, `ENTRY_COLUMNS`;
  - replaced by 26.6: `FmEvent`, `FmFileOperation`, `FmTabAction`, the dialog kinds beside the form, `FmSetting`,
    `FmSelect`, `FmFolderData`, `FmSidebarEntry` and `set_sidebar_entries`, `FmMenuItem`, `FmIcon::drive_kinds`,
    `progress_start` / `_update` / `_end` / `_cancelled`, `EVENT_PROGRESS`, `EVENT_OPERATION_PROGRESS`,
    `cancel_operation`.
- [ ] Decide "Connect to server" (phase 23): a plugin with a root of files, or the core.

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
