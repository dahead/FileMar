# filemar architecture

How the workspace is built. Open work is in `docs/todo.md`; the history of the design (measurements, migration
steps, reviews) is in git (`git show 87835ce3:docs/architecture.md` and the review documents of that commit).

## Principles

1. Dependencies point down: the app depends on core; platform and remote implement ports (traits) that the calling
   library crate defines; i18n is at the bottom. No cycles between crates or modules; a module uses only modules
   below it or its own children.
2. The module is the unit of encapsulation, the crate the strongest one. Fields of types with invariants are
   private; plain saved records (`Settings`, `Session`, scene preferences) may have public fields.
3. One responsibility per type. A type that grows gives part of its state to a new type (a part), it is not just
   spread over more files.
4. Composition and delegation: an owner holds its parts and delegates to them. A part never reaches into a sibling or
   its owner; work across parts goes through the owner, a request queue or an event.
5. Interfaces: `pub(crate)` by default, `pub` only for a crate's API, exported from its root. Traits for several
   implementations or a port to the outside; enums for closed sets.
6. State and threads: the UI thread owns UI state; workers get owned or immutable inputs and send messages back;
   shared mutable state only through `Control`, channels and GPUI globals.
7. One mechanism per concern (table below).
8. Domain and presentation are separate: core and fs hold no UI types; the special views' scene models are their own
   crate.

## Crates

```
filemar-i18n            gettext model, plural rules, extractor, and the translation runtime (t, tf!, tn!)
    ↑
filemar-fs              the file system domain: places, listings, reading, Vfs, transfers, archives, compare,
    ↑   ↑               rename, search, the server model and its ports
    │   filemar-scenes  the scene models of the special views with their saved preferences and their port
    ↑   ↑
filemar-core            the application model: settings, session, stores, navigation, tags, undo, jobs,
    ↑                   launching, cloud, update
    ↑──────────────┐
filemar-platform   filemar-remote      platform implements fs's file system ports and defines the app's OS ports;
    ↑              ↑                   remote implements fs's server ports (SFTP, FTP)
filemar-ui-base    │                   the UI base: animation, theme core, keys, formatting, workers, trace,
    ↑              │                   notices, geometry, text painting; knows no list, tab or window
filemar-view       │                   the view framework: the list core, the view interface, its context and
    ↑              │                   ports, the registry, the parts views share (rows, scans, art, class colors)
filemar-view-*     │                   one crate per drawn view (calendar, library, space, timeline, metro, scape, fps, plat) with its theme; never each other
    ↑              │
filemar (app)                          the GPUI binary and composition root; registers the views (app/views.rs)

filemar-term            the terminal emulator: depends on no workspace crate, only the app uses it
```

Allowed crate edges: i18n → none; fs → i18n; scenes → fs; term → none; core → fs, scenes, i18n;
platform → core, fs, i18n; remote → fs, i18n; ui-base → platform, core, fs, i18n; view → ui-base and below;
view-* → view and below, never another view-*; app → all.

### Ports

A port lives in the crate that calls it.

| port | lives in | called by | implemented by |
|---|---|---|---|
| `DirReader` | fs `listing` | fs `search`, `compare`, `usage`; scenes; the app's loader | platform |
| `Files` | fs `vfs` | `LocalFs`, `transfer`, `archive`, `compare`; core `undo` | platform; fs's portable stand-in |
| `Trash` | fs `transfer` | `transfer`, `compare` (unlink); core `undo` | platform |
| `PlaceRules` | fs `path` | `place`, core `launch` | fs's default rules; platform (`place_rules()`) |
| `ConflictHandler` | fs `transfer` | the transfer engine | fs's queue-backed handler, fed by the app's conflict dialog |
| `RemoteFs`, `RemoteWriter` | fs `server` | `RemoteVfs` | remote (`sftp`, `ftp`) |
| `RemoteHub` | fs `server` | `vfs::resolve`, `transfer`, remote items | remote (`pool::Hub`) |
| `TagStore` | core `tags` | core `undo`; the app's tagging and tag index | platform |
| `LaunchLookup` | core `launch` | `launch::resolve` | the app (`SystemLookup`) over the platform |
| `RootEntries` | scenes `scape` | `scape::fsn` (reads the shown items while a scene is built) | the app (`list::scape::scene`) |
| `AgentSocket` | remote `agent` | `sftp_auth` | the app (`shared::SystemAgent`) over the platform's SSH agent |

Ports only the app calls stay the platform crate's API: `Platform` with its area traits (`TrashBin`, `Icons`,
`Launcher`, `Clipboard`, `Places`, `Network`, `Items`, `System`, `Shells`, `Volumes`, `Previews`, `PtyControl`,
`TrayHandle`) and `WindowChrome`. A binary cannot hold a trait another crate implements, so the adapter crate holds
them beside its cfg-free facade `current()`.

## Contexts per crate

Each context is one top-level module with a facade: its `mod.rs` declares private children and re-exports the API.
Only facades are `pub mod` in a library crate.

### filemar-i18n

- Library: `runtime` (`Catalogs`, `set_language`, `t`, `tf!`, `tn!`, `tr_mark!`) and `plural`. Its statics (`RULES`,
  `CURRENT`) stay: translation is read from every worker.
- `src/gettext/` (`.po` parsing, catalog checks): shared by the binary and `build.rs` (through `#[path]`).
- Binary (`src/main.rs`, `src/tool/`): `extract`, `workspace`, the commands `update`, `status`, `check`, `new`.
- `i18n/`: `filemar.pot` and `<code>.po`; `build.rs` checks them against English and writes the static tables.

### filemar-fs (lower contexts first)

| context | public API | owns |
|---|---|---|
| `ids` | window, group and pair ids, temporary names | values |
| `control` | `Control`, `Cancelled`, `Completion`, `Progress` | cancel/pause flags of one job |
| `path` | `LocalPath`, `ItemPath`, `Place`, `PlaceKind`, `PlaceRules`, `RemotePath`, `Server`, `PathCase`, `NameRules`, `unique_name`, `free_name`, `ArchiveFormat` | values |
| `listing` | `Listing`, `FileItem`, `ItemIx`, `NameIndex`, `sort_indices`, `Filter`, `GroupBy`, `apply_changes`, `DirReader`, `DateFormat`, `stack_key` | names arena + items |
| `search` | `SearchOptions`, `walk`, `content_search`, `SavedSearch`, `run_saved_search` | functions over a `Control` |
| `usage` | `UsageTree`, `scan_usage`, `squarify`, `folder_sizes`, `file_hash`, `read_media` | `UsageTree` |
| `vfs` | `Vfs`, `VfsWriter`, `Entry`, `LocalFs`, `Files` | `LocalFs` |
| `server` | `RemoteFs`, `RemoteHub`, `RemoteWriter`, `ServerAddress`, `Scheme`, `RemoteVfs` | `RemoteVfs` |
| `transfer` | `OpRequest`, `run`, `OpKind`, `OpOutcome`, `OpError`, `Conflict`, `ConflictHandler`, `Trash`, `JobKind`, `plan_queue` | the engine (`ConflictAsk`, `Planner`, `Copier`) |
| `archive` | `ArchiveIndex`, `open_index`, `browse`, `extract`, `compress` | `ArchiveIndex`, the index cache |
| `compare` | `CompareMode`, `Comparison`, `compare`, `CompareResult`, `compare_files`, `link`, `unlink` | `Comparison`, `CompareResult` |
| `rename` | `RenamePlan`, `RenameProblem`, `execute` | `RenamePlan` |

`Vfs`/`VfsWriter` are fs-internal traits with the two implementations `LocalFs` and `RemoteVfs`: one file system
interface and one transfer engine for local and server items.

### filemar-scenes

One context per special view, each with a `Model` built from a listing or a scan, a `Scan` input (the owned data a
worker produces) and the view's pure logic: `scape` (landscape and FSN: `Scene`, `Camera`, layout, flights),
`timeline` (`Skyline`, `TimeUnit`), `metro` (`Map`), `fps` (`Room`, `Player`), `plat` (`Level`, `Body`, `Terrain`),
`space` (icicle, treemap, sunburst), `calendar` (`DayCounts`), `library` (`Shelves`). Each view's saved preferences
are plain records here (`FpsSettings`, `FpsKeys`, `PlatSettings`, `PlatKeys`, `Remembered`, `DateKind`,
`TimeUnit`), embedded by core's `Settings`/`Session`. Folder colors and tags come in from the app as data. The
parallel tree walk of the scans is `scape::scan` with its pool.

### filemar-ui-base

What the app, its widgets and the views build on: `anim` (frames, `Anim`, looping indicators, reduce motion),
`theme` (palettes, metrics, the system theme and accent, the UI and mono fonts; the drawn views' themes are theirs),
`keys` (`Key`, shortcuts), `format` (sizes, dates, attributes, eliding), `worker` (every app thread), `trace` (the one
console write and the `FILEMAR_TRACE` log), `notice` (errors told to the user), `geom` (`V2`, `Rect`) and `text`
(the painter's cached shaped lines). The settings reach it through the reader the app installs (`theme::source`).

### filemar-term

`Term` (the facade: owns the `Screen`s, `Modes`, `Marks` and the parser), `Emulator` (vtparse glue, `csi.rs`),
`Screen` (`Grid` + `Cursor` + scroll region), `Grid`/`Row`/`Cell`, `Writer` and `Host` (keys and mouse to bytes),
`reflow` (rewrapping on resize).

### filemar-core

| context | API |
|---|---|
| `store` | `Store<T>` (load, save, sequence) |
| `settings` | `Settings` (saved record, TOML format frozen), `kinds` (`ViewMode`, `Column`, `Theme`, …), import/export |
| `session` | `Session`, `WindowSession`, `TabState` |
| `navigation` | `Favorite`, `Favorites`, `History`, `RecentFolders`, `SectionLayout` |
| `shelf` | `Shelf`, `ShelfItem` |
| `folder_view`, `folder_apps`, `zoom` | `FolderView`, `FolderApps`, `Zoom` |
| `launch`, `address`, `command_line`, `copy_path`, `custom_commands` | `LaunchRequest`, `CustomCommand`, `ShellInfo`, `LaunchLookup` |
| `machine` | facts about this machine, cached in `machine.toml` |
| `cloud` | `RsyncPair`, `RememberedServer`, `CloudSettings`, `CloudFolder` |
| `tags` | `TagStore`, `TagIndex`, `Tag` |
| `folder_colors` | `FolderColors` (saved in the settings, inherited by subfolders), `Rgb`, `PALETTE` |
| `undo` | `UndoEntry`, `UndoStack`, `revert` (transfers, renames, links, tags, folder colors, saved searches) |
| `job` | `Job` (one worker with its control, progress and result, carrying its undo entry), `start` |
| `update` | `check`, `verify`, `Package` (pure: manifest, signature; the app does the network) |

## Communication patterns

1. **Delegation**: an owner calls its parts' methods.
2. **Context and requests** (part → owner): a part gets a context with read access to what it may see and a request
   queue (`ViewCx` + `ListRequest` in the list, `WinCx` + `WindowRequest` in the window). The owner runs the requests
   after the part returns. Parts never get `&mut` of their owner.
3. **Events** (entity → entity): GPUI events (`cx.emit`), subscribed by the owner (`ListEvent`).
4. **Workers** (thread → UI): `worker::run`/`run_in`/`run_app` hand one result to a `done` on the UI thread; streams
   use an owned channel and the list's `Async` pump.
5. **Process-wide state**: GPUI globals with private fields (`Shared`, `Keymap`, `Operations`, `Icons`); statics,
   each with its reason, only where a worker or pre-GPUI code needs them.
6. **Commands**: `Cmd` → its owner (a column of the command table) → the owner's `CommandTarget`.
7. **Ports**: defined by the calling crate, implemented by platform, remote or the app; the app wires them
   (`filemar_platform::current()`, `filemar_remote::hub()`). A lower app module that needs something of a higher one
   takes a callback or port the higher one installs at the start (`theme::read_settings_with`, `notice::start`,
   `watch::on_every_change`, `drop::DropHost`, `window_list::Process`, …).

## The app

### Layers

| layer | modules | may use |
|---|---|---|
| L0 base | `allocator`, `trace`, `notice`, `worker`, `persist`, `glyphs`, `theme`, `anim`, `format`, `keys` | std, GPUI, the library crates |
| L1 controls | `commands` (registry, keymap), `widgets` | L0 |
| L2 services | `command_menu`, `shared`, `network`, `places`, `tag_index`, `watch`, `remote_files`, `archive`, `compared`, `icons`, `launch`, `update`, `sync`, `ops`, `shelf`, `window_list` | L0–L1 and the listed L2 edges |
| L3 features | `list`, `tabs`, `nav`, `find`, `sidebar`, `preview`, `shelf_view`, `terminal`, `jobs`, `dialogs`, `prefs`, `toolbar`, `drop` | L0–L2 and the listed L3 edges |
| L4 window | `app` | L0–L3 |
| L5 process | `windows`, `runner`, `main` | everything |

Allowed same-layer edges: L0 `theme→worker`, `notice→trace`, `persist→{notice, worker}`, `worker→{notice, trace}`,
`anim→theme`; L2 `shared→{places, update, network, tag_index}`, `places→network`, `ops→{compared, archive, shared}`,
`sync→{ops, shared}`, `remote_files→archive`, `shelf→{shared, ops, archive, window_list}`, `window_list→compared`;
L3 `list→{drop, icons}`, `tabs→{list, terminal, jobs}`, `prefs→{dialogs, toolbar}`, `dialogs→list`, `find→list`,
`shelf_view→{drop, toolbar}`, `preview→list`; L5 `runner→windows`.

### The window: `Root` and its parts

`Root` (`app/`) is the GPUI entity of a window. It composes (owns the parts), renders (lays out the parts' elements
and the cached bar views) and routes (commands, keys, list events, requests, the process level's calls).

```rust
pub(crate) struct Root {
    link: WindowLink,        // session id, observers, closing, quitting, the tray
    workspace: Workspace,    // Tabs, TabViews, SplitUi (lends out Shells, TabMoves)
    bars: Bars,              // Frame, Menus, StatusBar, PalettePart, the cached bar views (`parts.rs`)
    focus: FocusHandle,
    transfers: Transfers,    // UndoSteps, OpCards, OpsDialogs, the status message
    panes: SidePanes,        // NavPane, PreviewPart, ShelfPart, SideColumn
    dialogs: DialogHost,     // the open modal dialog
    actions: Actions,        // ItemActions, CompareSession, SearchUi, ActiveList
    navigator: Navigator,    // the navigation bar
}
```

| part | in | owns | command owner |
|---|---|---|---|
| `Workspace` | Root | `Tabs`, `TabViews`, `SplitUi` | `Owner::Workspace` (tabs, split, shells, going) |
| `TabViews` | Workspace | the lists' subscriptions, the refocus | – |
| `SplitUi` | Workspace | the splitter, the list area's render | – |
| `Shells`, `TabMoves` | lent out by Workspace | no state (over the tabs, views, splitter) | through the workspace |
| `Navigator` | Root | navigation bar state, typed-path completion | `Owner::Navigator` |
| `Transfers` | Root | `UndoSteps`, `OpCards`, `OpsDialogs`, the status message | `Owner::Transfers` |
| `NavPane` | SidePanes | `Sidebar`, focus, scroll, rename, width | `Owner::Pane` |
| `PreviewPart` | SidePanes | the preview pane, quick look | `Owner::Preview` |
| `ShelfPart` | SidePanes | the shelf's view, flyout, flights | `Owner::Shelf` |
| `SideColumn` | SidePanes | the right column's width and splitter | – |
| `Frame` | Bars | geometry, full screen, caption, overlays, the UI font | `Owner::Frame` |
| `Menus` | Bars | popup, menu bar, tool menus, the command bar | `Owner::Menus` |
| `StatusBar` | Bars | – | `Owner::StatusBar` |
| `PalettePart` | Bars | the palette / quick jump | `Owner::Palette` |
| `ItemActions` | Actions | open-with prefetch, the last server | `Owner::Items` |
| `CompareSession` | Actions | `CompareState` | `Owner::Compare` |
| `SearchUi` | Actions | `find::FindUi` | `Owner::Search` |
| `ActiveList` | Actions | what the item dialogs remember; routes list events | `Owner::List` |
| `DialogHost` | Root | the modal dialog | `Owner::Dialogs` |
| `WindowLink` | Root | session id, observers | `Owner::Link` |

Every call into a part goes through `Root::with_part(at, window, cx, |part, wcx| …)`. `at` is the part's accessor
(`fn at(root: &mut Root) -> (&mut P, WinRead<'_>)`, made by `part_at!`), splitting the borrow between the part and
what it may read. `WinCx` carries `&mut Window`, `&mut Context<Root>`, the part's `WinRead` and a queue of
`WindowRequest`s (and generic deferred calls, `later`), run in order after the part returns. A worker's `done`
closure gets the window back and calls `root.with_part(…)`; a dialog's answers go to the part that asked
(`dialog::Ask`). There is no central message enum.

Commands: every entry of the command table names its owner (`commands::Owner`) and its kind (`Kind::Toggle` for a
setting the window flips itself). `app/commands.rs`' `target` / `target_mut` are the one match over the owners.
`Root::run_command` checks the overlay and the enabled state, then calls the owner's `CommandTarget::run` through
`with_part`; `command_enabled` asks the window's rules, the owner, then the item rules over the active list.

```rust
pub(super) trait CommandTarget {
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_, '_>);
    fn enabled(&self, cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool>;
    fn checked(&self, cmd: Cmd, read: WinRead<'_>, cx: &App) -> Option<bool>;
}
```

Why not GPUI actions with key contexts: the registry already feeds menus, palette, tooltips and user shortcuts from
one keymap with the typed `Key`; GPUI actions would add a second keymap and a dispatch that depends on the focus
tree. Why parts are plain structs, not entities: an entity would turn every cross-part call into an event; the cached
bar views already give per-bar invalidation. Parts with their own surface and animations (palette, dialogs, menus)
are entities.

Cached bars: GPUI renders `Root` on every frame, so the title bar, navigation bar, command bar, navigation pane and
status bar are cached views (`app/parts.rs`), rebuilt only when notified. What a bar shows of a list must be part of
`FileList::chrome_stamp`; a list's own `cx.notify()` repaints the list alone.

### The file list

`FileList` (`list/`) is the GPUI entity of one tab's list (render, the `Async` pump, `ListEvent`s, focus) and a
composition of parts:

```rust
pub(crate) struct FileList {
    core: ListCore,               // Content, Shown, Selection + DeepSelection, Viewport
    grouping: Grouping,           // "Group by" and the groups of the shown items
    look: LookState,              // zoom and columns of the shown folder's look
    browsing: Browsing,           // the folder's read, its status, the cache of recent folders
    annotations: Annotations,     // what the list knows beside the listing
    interaction: Interaction,     // type-ahead, the selection's drag, the drop folder
    rename: RenameEditor,         // the inline rename
    views: ViewStates,            // the drawn views' states, made on first use
    finding: Finding,             // the search box, its delay, the search results
    pump: Pump,                   // the workers' results and the task that takes them
}
```

- `ListCore` (`core/`): `Content` (listing, names, content version, index epoch, load generation), `Shown` (shown
  order, sort, hidden items), `Selection`/`DeepSelection`, `Viewport` (layout, scroll, drop row, keyboard focus).
- `Annotations` (`annotations/`) routes a change (new content, new order, new settings, a worker's batch) to its
  parts and has no state of its own: `ItemFacts` (folder sizes, media), `CutMarks`, `CompareMarks`, `ComparedView`,
  `PlaceItems` (labels, unreachable drives, cloud state), `VirtualItems` (trash entries, tagged paths), `TagMasks`,
  `Summaries`, `FolderColors`. Each owns the stamp its data was made for (`IndexStamp`, settings version, network
  generation) and answers "outdated?" itself; the sync path is built on `Built<K, T>`.
- Item indices kept past a call carry their `IndexStamp` (`ItemRef`).

Views: each view implements `view::ListView` and is called only through `FileList::with_view` / `read_view` with a
`ViewCx` (the core plus read-only `ListInfo`); its `ListRequest`s run afterwards. Changes reach every view through
`ListView` (broadcast), worker results through `Async::View` and `ListView::receive`. Shared view parts live in
`list::view_parts`: `ScanSlot<T>` (scan job, model, refresh count, stale flag), `Picks`, `Hover`, `HitMap`,
`DropState`; `Glide` stays per view. What remains per view is its painter, its input mapping and its scene model
from filemar-scenes; a large view state is itself a composition (e.g. `Plat`: level session, player control, camera,
backpack, HUD, canvas, scan slot).

The rows component (`list/rows/`) draws items as rows (details) or a grid (list, tiles, icons) with the column
`Header` (widths, auto widths, the pointer on it answered as `HeaderUse`), the group heads, the band, the empty
message and the scroll bar. It knows neither `FileList` nor a view: it works on a `RowsCx` (a `ViewMut`, the
`RowFacts` port for the cells, the header, the groups). The classic views and metro's board paint with it.

What an item command acts on is `Targets` (`list/item_targets.rs`): the list's selection with the deep selection,
else what the shown view picked (`ItemTargets`, a role of `ListView`), or a row of the navigation pane. The holder may
run an `ItemOp` its own way first (the platformer's throw-away for `Delete`), else the window's operation runs.

### Services and feature UIs

`Tabs` coordinates `TabStrip` (order, active tab, `TabGroups`), `SplitViews`, `ClosedTabs` and `TabBar` (layout,
animation, drag). `Operations` is the queue facade over `TaskList`, `OpHistory` and the `Handover` to other
processes; `ops::Task` has `TaskProgress` and `TaskConflicts`. `TextInput` has `EditBuffer` (with its history), its
selection and scroll. `SettingsDialog` keeps the entity; the pages are functions over its accessors, their state is
`prefs::Parts`, the window's ports `prefs::Hosts`. `Properties`, `SavedSearchDialog`, `BatchRename` are model +
view; `TermSession` with `TermView`; `Icons` is a cache with a worker pool.

## One mechanism per concern

| concern | the one mechanism |
|---|---|
| background work | `worker::run`/`run_in`/`run_app`/`spawn`/`start`, long-lived threads through `worker::service`; streams through an owned channel and pump (threads otherwise only in the platform adapters and the library pools) |
| errors | `io::Error` with translated text; typed enums per area whose `Display` uses `t()`; one per-path `OpError` |
| cancellation | `Control` and `Cancelled` |
| commands and keys | registry `Cmd` → owner → `CommandTarget`; keys as `keys::Key` (`Key::of`) |
| settings | read `Shared::get(cx).settings()`; write `Shared::change_settings(cx, \|s\| …)` (applies, bumps the version, saved once per burst by `persist.rs`); the session through `Shared::change_session` |
| logging | `trace` and `trace::log`; the platform's diagnostics through the `DiagnosticSink` the app installs |
| i18n | message ids with `t`/`tf!`/`tn!`/`tr_mark!` |
| platform access | `filemar_platform::current()` (app only), ports passed to the library crates |

## UI building blocks

- Palette: `theme::palette(..)`; sizes and durations only from `theme::metrics`.
- Widgets (`crate::widgets`): `TextInput` (entity, `InputEvent::{Changed, Submit, Cancel, Blur, Key}`,
  `text_field`, `.multiline(rows)`), `button`, `primary_button`, `checkbox`, `Tooltip::text(..)`,
  `menu::{PopupMenu, MenuEntry, overlay}`. New shared controls go here instead of being styled inline.
- Focus: buttons, check boxes, radio buttons, chips, links, swatches and drop-downs are `widgets::focus::Control`s;
  modal dialogs get `focus::dialog_keys` (Tab stays inside); controls in the main window's bars are `.passive()`.
- Animations: time-based, interruptible, ease-out, durations `MOTION_*`; frames only through `anim::request_frame`,
  looping indicators through `anim::looping`; "Reduce motion" jumps to the end.

## Platform and remote

- platform, bottom up: the ports' value types (`types`, `window`, `dnd`, `pty`, `preview_host`); `common` (cfg-free,
  shared by both adapters: `capture`, `report`, `diagnostic`, `temp_dir`, `trash`, `thumbnail` with its decode gate,
  `image_util`, `virtual_folders`, `cloud_clients`, `programs`); `areas` (`Platform`, the area traits,
  `WindowChrome`); `linux` and `windows` (one `Native` adapter each, implementing the area traits, fs's ports and
  `TempRules`); `socket_serve`, `temp`, `instance`, `peers` (cfg-free services over the adapter's local socket);
  `lib.rs` is the facade (`current()`, `ui_thread()`, `place_rules()`). Its statics (OS registration flags, caches,
  COM and buffer thread-locals, the temporary folder, the decode gate) each carry their reason. On Windows the
  directory reader reads the attributes of hundreds of entries per call, without per-file system calls.
- remote: `lib.rs` facade (`hub()`, `Hub`, `Login`, `Problem`, `AgentSocket`); bottom up `agent`, `common`, `login`,
  `ftp_list`, `runtime` (tokio); `ftp`, `sftp_auth`; `sftp`; `pool` (the `Hub` implementing `RemoteHub`, with its idle
  reaper thread). Statics: `HUB`, `RUNTIME`.
