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
| 26 – Plugin API 0.9: forms, nodes of a plugin's own, views drawn by plugins | **in progress**: forms and stored secrets (26.1), listing (26.2), the foundation (26.3: addresses, jobs, profiles), streams (26.4) and the re-cut (26.5: node types, fields, nodes and one function per request about a node or a real file; 26.6: one type or call per purpose for events, jobs, file operations, dialogs and settings, tabs and lists, selecting, a folder's data, lists of nodes, menu entries, providers and navigation pane sections) and the look of nodes (26.7: icons with several images and overlays, the tree of nodes in the navigation pane, previews, thumbnails, Properties and tabs of nodes with contents, pictures in documents) and operations on nodes (26.8: activate, search, rename, delete, new, copy and move inside one root as jobs of the plugin, turned on by the capabilities of the node types) and copy and move between real folders and nodes (26.9: through filemar's file operations, with conflicts, Resume, times and valid local names) and other programs (26.10: node types with the role of a file or a folder, file nodes opened in programs and written back, dragged out fetched) and the plugin deciding filemar's UI in its roots (26.11: its commands, commands taken over, items for its levels only, submenus and drop-downs, nodes as favorites) done, checked on Linux (headless sway); of 26.5 only the measurement on real hardware is left, of 26.6 the labels of typed values in groups and filter chips, of 26.7 – 26.11 a look at it on a real display, of 26.9 the throughput on real hardware, of 26.10 a check on Windows and virtual files there; surfaces (26.12: views of the list area, pages of the preview pane and panes of the navigation pane holding nodes or docked controls with an editor and buttons) and canvases (26.13: surfaces the plugin draws with display lists, hit areas that are filemar's items, input as events) done, checked on Linux (headless sway), a look at them on a real display and Windows left; of 26.14 the host process of a plugin's own done, checked on Linux (headless sway), Windows left, shared memory open (needs the socket baseline of 26.4 on real hardware); the documentation of 0.9 (26.15) done in `docs/plugins.md`, the whole of 0.9 checked on Linux (headless sway, 318 checks of the group `plugins`), Windows left |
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
| **Level profile**: one registered description of how a level is shown (fields as columns, commands, views, panes; what can be done with a node is its type's matter from 26.5 on) | 26.3, grows by fields | 26.5 (fields), 26.7 (look), 26.11 (commands, menus), 26.12 (views, panes: `surfaces`) |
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

What 26.3 – 26.5 built and the later sub-phases take up (in the names of 26.5):

- A call that takes a path takes the path of a node (`node_path` makes it from an address – root and chain –,
  `node_address` reads it). `navigate`, `select`, `refresh`, `nodes_changed`, `description_changed`, folder data and
  Copy path, `show_properties` and `show_preview` work with it; `open`, `open_with`, `set_favorite` and
  `file_operation` answer `UNSUPPORTED` for a node until their sub-phase carries them there (`file_operation`
  across roots; 26.11: favorites; `open_with` takes a node since 26.10). `open` of a node shows a container in the
  list and activates any other node (26.8).
- Every request about a node is a job with a function of its own in the plugin's table (`children`, `describe`,
  `resolve`, `stat`, `read`, `write`) and is answered – during the call or later, from any thread – with the
  host's answer function of its kind (`answer_nodes`, `answer_message`, `answer_description`, `answer_address`,
  `answer_bytes`, `answer_done`, `answer_error`); an answer of another kind is refused. In the SDK each is a method
  of `Plugin` with a typed result (`Answer::Now`, `Later`, `Error`, `Refused`).
- Every request about a real file is a job too, with a function of its own (`icon`, `thumbnail`, `preview`,
  `properties`, `viewer`, `save`) answered with `answer_image`, `answer_document`, `answer_rows`, `answer_text` or
  `answer_done`; a function that refuses leaves the file to filemar. A file's tab shows a text or a read-only
  document (rendered Markdown), so `viewer` takes both. filemar asks every plugin this way (`FileAsk`); the host
  asks a plugin of 0.8 through `provide` and answers the job with what it hands over. Providers are still
  registered with `register_provider` (one struct for all kinds) until 26.6. The requests name a file by its
  path; a node with contents is asked about the same way (26.7): its path, the provider found by the extension
  of its label, only providers of plugins of API 0.9, which read it with `host.read`.
- Fewer copies of a type: the SDK's owned types `Address`, `Description` and `Text` are the IPC messages too
  (serde behind the feature `serde` of the API crate, which only the host turns on; a plugin still builds without
  dependencies). New owned types of 0.9 go the same way. What keeps a form of its own in the IPC, and why: nodes
  (`NodeList`, one arena for the 100k level), bytes and pixels (`Blob`, written in one piece), documents (styles
  as the numbers filemar's drawing reads) and everything a plugin registers (the SDK's types borrow their texts).
- `EVENT_JOB_PAUSED` and `EVENT_JOB_RESUMED` exist with filemar's side (`control_job`); nothing sends them until a
  card offers Pause (26.8 / 26.9). The progress of a pending read shows as text in the status bar; jobs with a
  card (26.8) show it there.
- A plugin defines node types (label, icon, container, `CAN_READ` / `CAN_WRITE` / `CAN_SEEK`), fields (kind: text,
  number, size, time, real path) and profiles (the fields shown as columns, the Type and Location columns, the
  sort, grouping and view of the first show); a root names its node type and the profile of every container that
  names none. A node has an id, a label, a type and values; filemar formats and sorts a value by its field's kind.
  A node whose value of a path field names a real file is that file to filemar (size, times and operations from
  the disk); any other node has no size or date of its own. The SDK's `files` module registers the file set
  (`file`, `folder`; `size`, `modified`, `created`).
- Streams: filemar's side is `plugins/vfs/stream` (`stat`, which also tells a node's type and with it what it
  allows; `Reader` with four requests ahead of 1 MiB each – one where the type cannot seek –; `Writer` with one
  write on its way, given the node type it creates; both cancelled by their caller's `stop`) and
  `plugins/vfs/cache` (copies in the temp folder that grow from the node's start as far as asked – `range` – or to
  its end – `fetch` –, at most 512 MiB kept, the copies unused longest go first; a copy is kept while the node's
  values stay the same). filemar's own previews, thumbnails (images, a setting that is off) and text viewer work
  on them where no plugin answers for a node (`plugins/vfs/contents`, 26.7); transfers too (26.9), other
  programs come in 26.10.
- `host.read` reads a real file in the host process and asks filemar for a node; where the node's type cannot
  seek, filemar reads the node from its start into its cache only as far as the range needs and goes on from there
  for the next range. Its `job` argument ties a read to the job of the plugin it serves: cancelling that job ends
  the read (`CANCELLED`) and the request to the node's plugin. One of the plugin's own nodes read on the thread of
  its calls is `DEADLOCK`.
- No request has a time limit: a wait ends with the answer, an error, its owner's cancel or the end of the plugin.
  The heartbeat watches the plugins instead (filemar pings the host while calls are open; every host function and
  `beat` answer; after `plugin_heartbeat_misses` unanswered requests a bar asks the user: Wait / Turn off). The
  rule for every consumer, kept by those of 26.7 (`plugins/waits`, `plugins/providers`) and owed by those of
  26.8 – 26.10: each wait ends with its reason (thumbnails with their list, a preview with the selection, a
  viewer with its tab, Properties with the dialog), a wait longer than 400 ms shows "Waiting for <plugin> …" with
  the job's progress and a way to cancel in the status bar, and each plugin has a limit of open requests of a
  kind (one), so that a silent one holds up only requests to itself – an icon or a thumbnail over the limit is
  asked for again when it is drawn next.
- The calls of API 0.8 that 0.9 replaces (`provide` for virtual folders and for the providers of real files,
  `FmColumn`) are in their 0.8 shape and serve the plugins of 0.8 until phase 27.

### 26.4 – Contents of entries: streams

- [ ] Throughput of the socket measured on real hardware with the test plugin (the baseline for 26.14): the
  self-test group `plugins` notes it ("stream over the socket, 256 MiB: …" for reads with chunks of 256 KiB, 1 MiB
  and 4 MiB and for writes); set the chunk size (`stream::CHUNK`) by those numbers.

### 26.5 – Re-cut: nodes, and one type per request

Decided by the user (2026-11-14) after reading the API of 26.1 – 26.4: its types followed filemar's file list and
the provider call of API 0.5 instead of being an interface (`FmProvideRequest` and `FmProvided` for every purpose,
`FmEntry` a file). Node types, fields, nodes, profiles, roots, the file set, one function and one answer per
request about a node or a real file, the SDK's typed methods and filemar's side are done and checked on Linux
(headless sway, group `plugins` with the fixture's roots `memfs://` – files – and `memdb://` – node types of its
own – and its providers for `.vfsdoc` files); so are groups and filter chips by a field (a group or a choice per
distinct shown value), sorting and grouping by the names of the node types, and the first SDK types that are
their own IPC messages. Left:

- [ ] Measure the 100k level on real hardware against the numbers before the re-cut (debug build in the headless
  sway: 372 ms, own memory 93.8 MB).

### 26.6 – Re-cut: the other types that serve several purposes

The rule of 26.5 for what API 0.1 – 0.8 left behind. Found in the same review; the calls of 0.8 stay for the plugins
of 0.8 until phase 27, a plugin of 0.9 gets only the new ones.

Done in the ABI, the SDK and the host, with unit tests of the host (the host maps the new calls to the messages
filemar knows; where filemar's side changed it is said): each event as a struct of its own through `on_event`; jobs with
one vocabulary (`job_start`, `job_progress`, `job_end`, `job_cancel`, `EVENT_JOB_CANCELLED` / `_PAUSED` /
`_RESUMED` / `_PROGRESS` / `_ENDED`) for work the plugin starts, file operations and filemar's requests; one
function and one struct per file operation (`op_copy` … `op_set_attributes`, `FmOperationOptions`); one dialog
(`FmForm`, `show_form`) and one description of a control (`FmControl` with the details of its kind) for dialogs
and settings (`define_setting`); one call per action on a tab or a list (`tab_activate` … `list_set_filter`) and
per way of selecting (`select_items`, `select_pattern`, `select_all`, `select_none`, `select_invert`); a plugin's
data of a folder in three calls that each replace their part (`set_item_marks`, `set_item_values` for a field,
`set_folder_status`), items named by full path, with a field as a column where it has values (filemar's folder
cache takes the parts); a list that shows nodes read as nodes (`get_node_list`: the nodes in the shown order with
their types, values and chains, the fields the values follow and the plugin they are of), `get_list` answers
lists of files only; a context menu entry per place (`register_file_menu_item`, `_folder_`, `_background_`,
`_drive_`, `_sidebar_`, `_node_menu_item` – nodes by node type, in lists and in the navigation pane); a provider
per kind with its own fields (`register_icon_provider`, `_thumbnail_`, `_preview_`, `_properties_`,
`_viewer_provider`) and the drives an icon stands for as a call (`set_drive_icon`); a navigation pane section
that shows the children of a node (`register_node_section`: filemar reads them like a list does and again after
`nodes_changed`). IPC revision 21. Checked on Linux (headless sway, group
`plugins`: the fixture uses the calls of 26.6 and registers its providers per kind). Left:

- [ ] Values of a field for the items of a real folder (`set_item_values`): the cells show a number, a size or a
  time by the field's kind, but group headings and filter chips name such values in digits – format their labels
  by the kind too.

### 26.7 – Look: icons, tree, previews, properties

Done in the ABI, the SDK, the host and filemar, with unit tests and checked on Linux (headless sway, group
`plugins`: the fixture's root `memlook://`): an icon has several images – sizes, and one for dark themes
(`FmIcon::dark`; registering the id again adds an image) – of which filemar draws the one that fits; a node type
names an icon drawn over its nodes' icons (`FmNodeType::overlay`, filemar's link arrow as `ICON_LINK`), and the
file set has the node type `link`; the request for children says where they are shown
(`FmChildrenRequest::place`), and a node with `NODE_HAS_CHILDREN` expands in the navigation pane into children
asked for that place, held while it is expanded and read again after `nodes_changed`; thumbnail, preview,
Properties and viewer requests (saving included) are asked for nodes with contents, and filemar's own preview,
thumbnails of images (setting "Thumbnails for the items of plugins", off) and text viewer work on the stream where
no plugin answers; `navigate` to a node with contents opens its tab; the Properties of a node show its label, the
label of its type, its address and its values under the titles of their fields, and its tooltip in a list shows
the same; a document has pictures (`LINE_IMAGE`). IPC revision 22. Left:

- [ ] A look at it on a real display (the self-test checks state, not pixels): the link arrow and overlays over
  node icons in every view, the expander and the levels of nodes in the navigation pane, pictures in documents
  in a narrow preview pane, the Properties page of a node, "Waiting for <plugin> …" in the status bar.

### 26.8 – Activate, search and editing inside one root

Done in the ABI (`abi::node_ops`), the SDK, the host and filemar, with unit tests and checked on Linux (headless
sway, group `plugins`: the fixture's root `memops://`): the capabilities of a node type (`CAN_ACTIVATE`,
`CAN_RENAME`, `CAN_DELETE`, `CAN_COPY`, `CAN_MOVE`, for a container `CAN_SEARCH`, `HAS_TRASH` and the node types
it creates, `FmNodeType::creates`) turn filemar's commands on; one function and one struct per operation
(`activate`, `search`, `rename`, `delete`, `create`, `transfer`), each a job answered with `answer_done`,
`answer_nodes` or `answer_address`; Enter, a double click, "Open in new tab / window", a click in the navigation
pane, a typed address and the plugin's `open` activate a node (the plugin's activation, else a container is entered
and a node with contents opens in its tab); the search box asks the plugin of a container that can be searched; F2
and "New" (the container's node types, by their labels) take the name inline; Delete goes to the plugin's trash or,
after the confirmation, for good; cut, copy and paste and drags move or copy nodes inside their root; an operation
that reports progress has a card among the file operations with Pause and Cancel; no undo. IPC revision 23. Left:

- [ ] A look at it on a real display: the card of an operation with Pause, the inline name of "New" at the end of
  the list, the badge of a drag of nodes, a click on a node in the navigation pane that activates it.

### 26.9 – Copy and move between real folders and nodes

Done in core's file operation engine (`file_ops::nodes`, `file_ops::bridge`), the ABI, the SDK, the host and
filemar (`plugins/vfs/transfers`), with unit tests and checked on Linux (headless sway, group `plugins`: the
fixture's root `memxfer://`): a copy or move between two real folders keeps its code path; one with a node on
either side goes through the nodes' streams – real files and folders into a container (written nodes of the first
type its type creates that can be written, containers made with `create`), nodes out of their root into a real
folder (named by their labels made valid for the file system) and between the roots of plugins. Two levels of one
root stay the plugin's `transfer` (26.8). Cut, copy and paste and drags work in every direction (files and other
roots' nodes are copied unless Shift is held); a container takes copies when its type creates a node type that
can be written. New field kinds say what a value means: `FIELD_LENGTH` (the bytes a node holds: conflicts, the
progress, Resume), `FIELD_CHANGED` and `FIELD_CREATED` (times a copy carries over; the file set uses all three);
the last write of a node carries its values (`FmWriteRequest::values`), the times of a real file or another node
in the fields of those kinds, and a node's times date its local copy. Conflicts offer Replace, Skip, Keep both and
Resume, where the target is a shorter copy and both sides can start at an offset (`CAN_SEEK`); progress, Pause
and Cancel as for any copy (a cancelled node is discarded, a cancelled local file never takes its place); a move
removes each source once everything below it arrived (a container in one `delete`); no undo for what a node
holds. IPC revision 24. Left:

- [ ] Throughput on real hardware (the self-test notes "copy through the file operations, 256 MiB: into a node …,
  out of a node …"; debug build in the headless sway: 632 and 867 MiB/s).
- [ ] A look at it on a real display: the conflict card with Resume, the badge of a drag of nodes into a real
  folder and of files into a container.

### 26.10 – Other programs and drag out

Decided by the user (2026-11-14): a node type says which of filemar's own items its nodes behave like
(`FmNodeType::role`: `ROLE_OWN`, `ROLE_FILE`, `ROLE_FOLDER`; the file set sets them). A node of a file's role is
treated like a real file – Enter, the context menu, Open with, drags into other programs –, one of a type of the
plugin's own is the plugin's matter (Enter activates it where its type allows it, else nothing; filemar's own tab
only when the plugin asks for it with `navigate`).

Done in the ABI, the SDK, the host (IPC revision 25) and filemar (`plugins/vfs/opened`, `plugins/vfs/drag_out`),
with unit tests and checked on Linux (headless sway, group `plugins`: the fixture's root `memxfer://`, folder
`open`): Enter, the plugin's `open`, a click in the navigation pane and Open with fetch a file node through filemar's
cache into a folder of its own in the private temporary folder, under its label made valid and dated by its time,
and open it with a program (a typed address of one that a plugin's viewer shows opens its tab, as for a real file);
opened again while unchanged, the same copy; a copy saved in the program is written back to the node (a card when
fetching or saving takes long), after the question "… changed in <plugin> after you opened it" (Replace the item /
Keep the item) when the node changed meanwhile; a node whose type cannot be written opens read-only. Nodes dragged
out of the window leave as copies fetched while the drag lasts (copy only; ended when the drag ends inside filemar):
on Windows once they are ready, on Wayland only if they are ready when the pointer leaves the window (GPUI asks once).
Left:

- [ ] Check it on Windows (VM): Enter and Open with on a file node (the system's dialog), the write-back after a
  save in Notepad, a drag of nodes into Explorer, the read-only copy removed with the temporary folder at exit.
- [ ] Windows virtual files (FileDescriptor / FileContents) for drags out without fetching first.
- [ ] A look at it on a real display: the card while fetching a large node, the question after a save.

### 26.11 – The plugin decides filemar's UI in its roots

Decided by the user (2026-11-14): while a list shows a level of a plugin's root, the plugin decides everything
filemar offers around it – toolbar, menu bar, context menus, views, panes, favorites, status bar. filemar's own
offers appear there only when the plugin asks for them. All of it is fields of the level profile.

Done in the ABI (`abi::level`), the SDK (`level.rs`), the host (IPC revision 26) and filemar
(`commands/scope.rs`, `plugins/vfs/offers.rs`, `app/level_offers.rs`, `app/plugin_menus.rs`,
`app/node_favorites.rs`), with unit tests and the self-test with the fixture's root `memui://`: the profile names
filemar's commands offered in the level (`FmProfile::commands`; the SDK's `files::COMMANDS` are a file manager's);
the others about the level are hidden in the menu bar, the command bar, the context menus and the palette, and
their shortcuts do nothing; commands about the window, its tabs and filemar always stay. A named command that
needs what the container lacks (New, search) stays hidden; one the selected nodes' types do not allow is left out
of their menu and disabled elsewhere. Commands taken over (`FmTakeover`) keep place and shortcut, carry the
plugin's title and run its command on the level and the selected nodes. The plugin's buttons (also only a
drop-down, or a command with an arrow for its drop-down, `FmButton::menu`), menu bar entries, background entries
and status bar items that a profile names show in its levels only; a level shows no other plugin items and no
plugin toolbars or custom commands. Menus of the plugin's own (`FmMenu`, `register_menu`) are submenus wherever
entries name them as `parent`, nested up to 8 deep, and the drop-downs of buttons (`register_dropdown_item`).
Nodes and the shown container become favorites (`favorite_nodes` in the settings, with label and type; the
navigation pane opens them like `open`; `set_favorite` takes a node's path). The status bar counts nodes only with
`PROFILE_COUNTS`. Left:

- [ ] A look at it on a real display: a drop-down-only button and a button with an arrow in the command bar, the
  plugin's submenus in a context menu and the menu bar, a command bar without filemar's edit buttons, favorite
  nodes in the navigation pane with the icons of their types.

### 26.12 – Surfaces: panes and views of a plugin's own

Decided by the user (2026-11-15): a surface has three places – a view of the list area, a page of the preview pane,
a pane of the navigation pane; filemar has no details pane, so that place is gone.

Done in the ABI (`abi::surface`), the SDK (`host/surface.rs`), the host (IPC revision 27) and filemar
(`plugins/surfaces`, `surface/`, `app/surfaces.rs`), with unit tests and the self-test with the fixture's root
`memsurf://`: one registration (`register_surface`: id, title, icon, place, content with its details, targets).
Node content (`FmNodeContent`): the children of a node asked with `PLACE_PANE`, as a list or a tree, with the
profile's fields as columns in the list area; selection (told as `EVENT_SURFACE_SELECTION` once it rests), double
click and Enter open, middle click a new tab, the context menu (Open, the plugin's node entries, Properties) and
`nodes_changed`. Widget content (`FmWidgetContent`): the controls of 26.1 plus `CONTROL_EDITOR` and `CONTROL_BUTTON`,
one state per surface for every window, the plugin's `surface_set_value` / `_enabled` / `_error`, the user's changes
as `EVENT_SURFACE_CHANGED`, a button as `EVENT_SURFACE_BUTTON` with every value (off while a control is wrong).
Targets: real folders (`SURFACE_FOLDERS`) and the levels whose profile names the surface (`SURFACE_ROOTS`,
`FmProfile::surfaces`); a level whose profile names no view of filemar's shows its first view. Views in the View
menu, the command palette and per tab; while a surface has the keyboard, filemar's commands about the list do not
run. `EVENT_SURFACE_SHOWN` / `EVENT_SURFACE_HIDDEN` say where surfaces show. Left:

- [ ] A look at it on a real display: a node view with columns, a tree in the navigation pane, the editor filling a
  view, the row of pages in the preview pane.
- [ ] Check it on Windows (VM) with the self-test group `plugins`.

### 26.13 – Canvas: views drawn by plugins

Done in the ABI (`abi::canvas`, `abi::canvas_events`), the SDK (`canvas`, `host/canvas.rs`), the host (IPC revision
28) and filemar (`plugins/surfaces/canvas.rs`, `surface/canvas/`, `app/canvas_targets.rs`), with unit tests and the
self-test with the fixture's root `memcanvas://`: a third content of a surface (`SURFACE_CANVAS`, `FmCanvasContent`
with `CANVAS_HOVER`), shown in each of the three places of 26.12. `canvas_present(surface, window, &FmDisplayList)`
for one window or every window: items of a type each – rectangle (fill, border, radius), line, filled polygon (with a
border), text (size, alignment, filemar's or the monospace font), icon (the plugin's or `filemar:link`), image –
and items that cover the next `count` items – clip, transform (pan / zoom: dx, dy, scale), opacity; colors are
references to the theme's roles or to the list's palette of `{ light, dark }`; at most 100,000 items and 1,000,000
points, refused above; filemar paints the newest list only and at most 20,000 drawing elements of it (the rest
logged in the plugin's log, once per list). `canvas_transform` moves a named transform without a new list;
`canvas_image` hands over images by id (64 per canvas) that image elements show – a plugin rendering with an
engine of its own shows its frames this way. Hit areas (`FmCanvasHit`: id, target, tooltip): the item's shape (a
line's within 3 pixels) under its clips; the topmost answers. A target (a node's path or a real path) makes the
item filemar's: a click selects it (Ctrl adds or removes; an accent frame; `EVENT_SURFACE_SELECTION`), a double
click opens it as the list opens it, the context menu is the node's in its level or the menu of real files and
folders. Input as events of kinds of their own beyond the flags (`EVENT_CANVAS_*`, always delivered): pointer
down / up / move (moves while a button is held, with `CANVAS_HOVER` also while none is), wheel, keys down / up
(filemar's shortcuts first), size and scale, focus, visibility per window (a hidden tab stops it), reduced
motion. 3D stays in the plugin (the fixture projects its blocks itself). Left:

- [ ] A look at it on a real display: the fixture's blocks with their borders, labels and the clipped text, the
  accent frame of selected items, the tooltip of a block, the faded icon and image, the preview pane's canvas.
- [ ] Check it on Windows (VM) with the self-test group `plugins`.
- [ ] Measure a frame of a list with 20,000 elements on real hardware (< 4 ms); move the conversion of large images
  (`canvas_image`, RGBA to the GPU's order on the UI thread) to a worker if it shows there.

### 26.14 – Runtime: own process, shared memory

Changes no call of the API.

`process = "own"` in `plugin.toml` is done (`manifest::Process`, the supervisor's `client/hosts.rs`: one shared host
process and one per such plugin, each with its own heartbeat, restarts and halt; `HostLost` and `Stopped` name their
plugins; query numbers carry the process's generation), checked with `tests/own_process.rs` and on Linux (headless
sway, the fixture in a process of its own through the whole group `plugins`, the fault plugin's crash). Left:

- [ ] Check it on Windows (VM) with the self-test group `plugins`.
- [ ] Shared memory under the streams, large images and canvas frames between filemar and a host; kept only where it
  beats the socket baseline of 26.4 on real hardware.

### 26.15 – Documentation of API 0.9

`docs/plugins.md` documents 0.9 (version row, the chapters on nodes, surfaces and the rest of 0.9, the reference of
every call and event, examples on 0.9 built against the SDK); the whole of 0.9 passed on Linux (headless sway,
`scripts/test.sh --groups plugins`: 318 checks). Left:

- [ ] Check the whole of 0.9 on Windows (VM) with the test fixture (self-test group `plugins`).

## Phase 27 – filemar's plugins on API 0.9

Planned (user, 2026-11-14); starts after 26.15.

- [ ] Port filemar's own plugins (`plugins/`) and the test plugins to 0.9.
- [ ] Remove every call, event, struct and flag that 0.9 replaced from the ABI, the SDK, the host and filemar;
  `API_MINOR_MIN` becomes 9:
  - replaced by 26.2 – 26.4: `DATA_ITEMS` (entries with a real path), `VIRTUAL_PREFIX` paths, `virtual_path` and
    `FmProvideRequest::argument`, `VIRTUAL_EDITABLE`, `VIRTUAL_FOLDER_COLUMN` and the `sort`, `sort_order`,
    `group_by` and `view` of `FmVirtualFolder`, a name in `FmNavigate::select`;
  - replaced by 26.5: `provide` with `FmProvideRequest`, `FmProvided`, `PROVIDE_*` and `DATA_*`, `FmEntry`,
    `FmVirtualFolder`, `FmColumn`, `ENTRY_COLUMNS`;
  - replaced by 26.6: `event` with `FmEvent` (and `EVENT_OPERATION`, `EVENT_OPERATION_PROGRESS`, `EVENT_PROGRESS`;
    `on_event` takes the name `event`), `file_operation` with `FmFileOperation` and `cancel_operation`,
    `progress_start` / `_update` / `_end` / `_cancelled`, `show_dialog` with `FmDialog`, `register_setting` with
    `FmSetting`, `tab_action` with `FmTabAction`, `select` with `FmSelect`, `set_folder_data` with `FmFolderData`,
    `register_column` with `FmColumn`, `register_sidebar_section` and `set_sidebar_entries` with
    `FmSidebarEntry`, `register_menu_item` with `FmMenuItem` and the `MENU_*` flags, `FmIcon::drive_kinds`,
    `register_provider` with `FmProvider`; in the SDK `Dialog`, `Setting`, `TabAction`, `Select`, `FolderData`,
    `MenuItem`, `Provider`, `SidebarSection` / `SidebarEntry`, `Host::file_operation` and the progress calls;
  - replaced by 26.11: the SDK's `Host::register_menu_bar_item` with `MenuBarItem` (`register_menu_entry` with
    `MenuPlace::MenuBar` names a parent menu).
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
