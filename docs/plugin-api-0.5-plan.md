# Plan: plugin API 0.5 and the duplicate finder plugin

Status: work packages 0 to 13 done (2026-11-10): API 0.5 is complete. Open: running it on Windows. API 0.5 is a single bump from 0.4 that contains everything listed here. No
item moves into a later version. This document is the complete scope: §3 lists every function, struct and event.

Because the major is 0, every minor is incompatible with the others. 0.5 may therefore change existing structs and
functions instead of adding parallel versions (`FmSelect`, `FmItem`, `FmFileOperation`, `FmFolderData`,
…). Plugins built for 0.4 stop loading. The three first-party plugins and the fault plugin are ported in the same
change.

**Version: 0.5, stable for a while.** The version stays 0.5 (decided). The rule in `abi/mod.rs` is unchanged: while
the major is 0 the host loads only plugins built for exactly its version, so the next ABI change will again break
every plugin. 0.5 is meant to cover the needs for a longer time, which is why it contains the whole scope at once.

## 1. Goals

1. **API 0.5**: addressing of windows, tabs and lists; information queries; selection modes; the full set of file
   operations with conflict policies, progress, cancel, undo and redo; tab, window and general actions; the list and
   UI features in §3.7. Every function is general API for every plugin; none is tied to one plugin.
2. **Duplicate finder** (`plugins/dupes`), the first plugin built on 0.5. Its details are settled when work package
   11 is reached (§4).

Not in 0.5: a form dialog (input fields in plugin dialogs) and **creating** 7z archives (filemar reads and extracts
7z through `sevenz-rust2` but does not write it; a plugin can add that).

## 2. What exists today and the gaps that matter

The following facts come from the code; they decide the order of the work.

| Area | Today | Gap |
| --- | --- | --- |
| Targets | Every action works on `recent_window()` and its active list (`plugins/actions.rs:78`) | No addressing by window, tab or second list |
| Selection | `FileList::select_names` replaces the selection and matches by name, which is ambiguous in virtual folders (`list/plugin_view.rs:157`). `reselect_names` defers a selection until the running load is done (`list/mod.rs:410`). `Selection` has set/toggle/clear/all/invert, but `sel` is private | No selection by path or index, no add/remove/toggle modes, no public select-none |
| Virtual folders | `FileList::is_read_only()` is true for every virtual folder (`list/actions.rs:38`), so Delete, Cut, Rename and New do nothing | **Pressing Delete in the result tab does nothing today.** Virtual folders are also not refreshed after operations |
| Folder data | A cell shows the text of the item's mark for that column (`FmMark.text`); a mark is registered once with a fixed text | Per-item values (a hash, a commit message) work only by registering one mark per distinct value at run time |
| Plugin progress | Only cards (`plugins/notes.rs`); the status bar progress belongs to file operations only (`app/ops_view.rs:55`) | No progress in the status bar |
| Conflicts | `Resolution { Replace, Skip, KeepBoth }`/`FixedDecision` exist, but `Operations::start` always uses `channel_handler()`, i.e. asks (`ops/mod.rs:142`) | No policy per operation |
| Operations panel | `Task` wraps a `file_ops::Operation` with `OpKind { Copy, Move, Delete, Trash }` (`ops/task.rs`); progress, outcome and the undo entry (`UndoEntry::from_outcome`) are tied to `OpKind` | Compress, extract, attributes, links, restore and new items cannot run as panel tasks |
| Batch rename | `rename::execute(folder, pairs)` plus `UndoEntry::Rename`, one folder only; it handles rename cycles (a→b, b→a) | Pairs across folders: `UndoEntry::Move` cannot replace it, because `move_back` refuses a taken original name and so fails on cycles |
| Archives | Creates ZIP only, with no level and no progress. Extracting has no progress. Neither runs in the operations panel. `lzma-rust2` is built without its `encoder` feature; `ruzstd` 0.9 encodes only `Uncompressed` and `Fastest` | tar, tar.gz, tar.xz and tar.zst writers; levels; progress; tasks in the operations panel |
| New item | Fixed names, starts inline rename (`list/actions.rs:168`) | No custom name |
| Links | `Platform::create_link` / `create_symlink`, not undoable | No undo entry |
| Trash | `trash_items`, `trash_restore(&[OsString])`, `trash_purge(None)` | Not exposed to plugins; ids are `OsString`, not UTF-8 |
| Attributes | `Platform::set_permissions(mode)` (Unix only) | No read-only/hidden on Windows, no timestamps |
| Cancel/progress | `Task::cancel`, `fraction()`; `Task.owner` is `pub(super)` (`ops/task.rs:55`) | No mapping from a plugin's operation id to its task; no progress event |
| Undo | `UndoStack` per window (`app/file_ops.rs:41`), undo only; `undo::undo()` returns only the errors | **No redo** |
| Commands | `keymap::id(cmd)` = `"NewTab"`, `"View(Details)"`; `Root::run_command` | No reverse lookup from id to command |
| Tabs | `TabCmd`, `Tabs::{activate, close, set_pinned, add_to_group, rename_group}`, `position_of(id)` | Not exposed; group ids are not in `FmTabInfo` |
| View/sort/group | View and sort per list. `group_by` and `group_by_plugin` are fields of each list, but `FileList::sync_settings` (`list/mod.rs:357`) copies the global settings into every list whenever they change | Per-list group override that survives `sync_settings` |
| Search | `FileList::start_search(scope, query)` below the list's folder | No single call with a folder |
| Preview | `sync_previews` overwrites the Quick Look target on every frame (`app/preview.rs:36`) | No way to show a given path |
| Selection event | Active list only, without a tab id (`app/plugin_ui.rs:229`) | Per list and tab id |

## 3. API 0.5 design (`crates/filemar-plugin-api/src/abi/`)

### 3.1 Addressing lists, tabs and windows

```c
// New: which list a call means.
struct FmListRef {
    size_t size;
    FmStr  window;  // window id (FmWindowInfo.id); empty: the window the user works in
    u64    tab;     // tab id; 0: the window's active tab
    u32    pane;    // PANE_ACTIVE (focused list), PANE_TAB (the tab's list), PANE_SECOND (the window's second list)
};
```

`FmSelect`, `get_list`, `get_selection`, search, view, terminal and the tab actions all take an `FmListRef`. Tab ids
are process-unique and never 0 (`tabs/mod.rs:37`). The second list currently reports `tab = 0`; from 0.5 it reports
its window's active tab id together with `pane = PANE_SECOND`.

### 3.2 Information (queries that block until filemar answers, as today)

| Function | Content |
| --- | --- |
| `get_list(FmListRef*, sink)` | Replaces `get_list(which)`. `FmItem` gains `path` (the full real path, also in virtual folders and search results) and `group: FmStr` (group name when grouped) |
| `get_selection(FmListRef*, sink: FmStrListSink)` | Full paths of the selection, then the focused item |
| `get_selections(sink)` | One `FmSelectionInfo { window, tab, pane, folder, paths, focused }` per window, tab and second list |
| `get_windows(sink)` | `FmTabInfo` gains `pinned`, `group_id: u64`, `view: u32` (`VIEW_*`), `kind` (folder, terminal, virtual) |
| `get_commands(sink)` | `FmCommandInfo { id, title, shortcut, enabled }` for every built-in command, so `run_command` ids can be discovered |
| `get_trash(sink)` | `FmTrashItem { id, original_path, deleted, size }`. `id` is an opaque string: the platform's `OsString` id encoded losslessly (UTF-8 as is; otherwise an escaped form that filemar decodes again), so every item can be restored |

### 3.3 Selection

```c
struct FmSelect {
    size_t size;
    FmListRef list;
    FmStr folder;    // the folder the list must show; empty: whatever it shows
    u32 mode;        // SELECT_REPLACE | SELECT_ADD | SELECT_REMOVE | SELECT_TOGGLE
    u32 what;        // SELECT_PATHS | SELECT_ALL | SELECT_NONE | SELECT_INVERT | SELECT_PATTERN
    FmStrList paths; // SELECT_PATHS: full paths (names are no longer accepted: ambiguous in virtual folders)
    FmStr pattern;   // SELECT_PATTERN: "*.jpg;*.png" (filemar's NamePatterns syntax)
    FmStr focus;     // full path to focus and scroll to; empty: unchanged (REPLACE: the first one)
};
```

`select` answers through the query channel, so the status is real:

- `NOT_FOUND` when the list does not exist, or `folder` is set and the list shows (or is navigating to) another
  folder.
- While the list is loading (for example right after `navigate`), filemar keeps the request like `reselect_names`
  does today and **answers once the load is done** (still bounded by `QUERY_TIMEOUT_MS`). A plugin can therefore
  call `navigate` and then `select` without polling.
- `OK` with the number of matched paths in the reply's `u64`; paths not in the list are ignored.

### 3.4 File operations

`FmFileOperation` becomes:

```c
struct FmFileOperation {
    size_t size;
    u32 kind;          // OP_*
    FmStrList sources; // full paths (files and folders, see OP_TRASH/OP_DELETE docs)
    FmStr target;      // target folder, archive path, new path …
    FmStrList targets; // per-source full target paths (OP_COPY_AS, OP_RENAME_MANY, OP_LINK with names)
    u32 conflict;      // CONFLICT_ASK (default) | CONFLICT_SKIP | CONFLICT_REPLACE | CONFLICT_KEEP_BOTH
    u32 flags;         // OPF_SELECT: select the results in `list` when done
    FmListRef list;    // window whose undo stack and panel it goes to; also for OPF_SELECT
    u32 format;        // OP_COMPRESS: ARCHIVE_ZIP | _TAR | _TAR_GZ | _TAR_XZ | _TAR_ZST
    u32 level;         // OP_COMPRESS: 0 (store) … 9; ARCHIVE_LEVEL_DEFAULT (see the level note below)
    FmAttributes attributes; // OP_SET_ATTRIBUTES
};
```

| Kind | Meaning | Undo | Work in filemar |
| --- | --- | --- | --- |
| `OP_COPY`, `OP_MOVE` | As today, plus a conflict policy | yes | Pass a `ConflictPolicy` into `ops::start*` and build `FixedDecision` instead of `channel_handler()` |
| `OP_COPY_AS` | `sources[i]` → `targets[i]` (a new name, also in the same folder, i.e. duplicate) | yes (`Created`) | Per-item destination name in `file_ops::transfer` |
| `OP_TRASH` | As today; folders documented and tested | yes | Tests and docs only |
| `OP_DELETE` | As today (filemar asks); folders documented and tested | no | Tests and docs only |
| `OP_RENAME` | One item (as today) | yes | Unchanged |
| `OP_RENAME_MANY` | `sources[i]` → `targets[i]` (names or full paths), any folders, one undo step | yes | Group by folder → `rename::execute` per folder (keeps its cycle handling). One folder: `UndoEntry::Rename`; several: new `UndoEntry::Batch(Vec<UndoEntry>)` of one `Rename` per folder. `UndoEntry::Move` is not used here: `move_back` fails on cycles |
| `OP_COMPRESS` | `sources` → `target` archive, `format`, `level` | yes (`Created`) | Writers for tar and its compressed variants; level; progress; runs as an operations-panel task |
| `OP_EXTRACT` | Archives in `sources` (the formats filemar reads, including 7z) → folder `target` | yes (`Created`) | `archive::extract` as an operations-panel task with progress |
| `OP_NEW_FOLDER`, `OP_NEW_FILE` | `target` = full path; conflict `KEEP_BOTH` makes it unique; with `OPF_SELECT` it is selected | yes (`Created`) | `FileList::create_named` or a core function, run on a worker |
| `OP_LINK`, `OP_SYMLINK` | `sources` → folder `target` (names from `targets` when given) | yes (`Created`) | Undo entry for links |
| `OP_RESTORE` | `sources` = trash ids from `get_trash` | yes (`Created`: undo moves the restored items back to the trash) | `trash_restore` on a worker; decode the ids (§3.2) |
| `OP_EMPTY_TRASH` | Empties the trash (filemar asks, like `OP_DELETE`) | no | Confirmation dialog, then `trash_purge(None)` |
| `OP_SET_ATTRIBUTES` | `FmAttributes { set, clear (ATTR_READONLY, ATTR_HIDDEN), modified, accessed, created (i64 seconds; ATTR_TIME_KEEP) }` | yes (`UndoEntry::Attributes { previous }`) | New `Platform::set_attributes`. Linux: read-only clears the write bits; hidden returns `UNSUPPORTED` (Linux hides by a leading dot); created time on Windows only. Times through `std::fs::File::set_times` (Windows: `FileTimesExt::set_created`); on Windows folders must be opened with `FILE_FLAG_BACKUP_SEMANTICS` (`OpenOptionsExt::custom_flags`), which plain `File::open` does not do |

**Archive levels.** zip, tar.gz (flate2) and tar.xz (`lzma-rust2`) map 0–9 directly. For tar.xz the dependency in
`filemar-core/Cargo.toml` gains the `encoder` feature (it is built with `default-features = false, features = ["std",
"xz"]` today, which has no writer). tar.zst uses `ruzstd`, which encodes only `Uncompressed` and `Fastest`
(`Default`, `Better` and `Best` are unimplemented in 0.9): level 0 → `Uncompressed`, every other level →
`Fastest`. The rustdoc of `level` says so. The C `zstd` crate is not used (it would add a C dependency to core).

**Generic panel tasks.** The operations panel only knows `file_ops::Operation`. Before the new kinds can run there,
`Task` gets a general job type: one worker with a `Control`, byte/item progress, an outcome with errors, and the undo
entry it produces, independent of `OpKind`. Copy, move, trash and delete keep their current engine and become one
implementation of it; compress, extract, attributes, links, restore and new items are the others. This is the first
step of work package 1.

Operation control:

- `cancel_operation(id) -> FmStatus`. An accessor `Operations::task_of_plugin(plugin, id)` makes this possible,
  because `Task.owner` is `pub(super)` today.
- `EVENT_OPERATION_PROGRESS` (subscription bit): `id`, `fraction` (new `f64` field in `FmEvent`), `text` (current
  file), and new `u64` fields `done_bytes`, `total_bytes`. It is sent at most 4 times per second per operation.
  `EVENT_OPERATION` (the end) is still always delivered.
- `undo(window)`, `redo(window) -> FmStatus`. **Redo is new in filemar**: `UndoStack` gets a redo stack (cleared by
  every new push), and `undo::undo()` returns the inverse entry built **only from the items it actually reverted**
  (today it returns only the errors). A partly failed undo pushes a redo entry for the reverted part. There is a new
  `Cmd::Redo` (Ctrl+Y / Ctrl+Shift+Z; both are free today) in the menu and keymap.

### 3.5 Tabs and windows

These are blocking calls with a status, answered through the query channel:

```c
struct FmTabAction {
    size_t size;
    FmListRef list;  // the tab
    u32 kind;        // TAB_ACTIVATE | TAB_CLOSE | TAB_PIN | TAB_UNPIN | TAB_TO_GROUP | TAB_NEW_GROUP
                     // | TAB_UNGROUP | TAB_RENAME_GROUP | TAB_SET_VIEW | TAB_SET_SORT | TAB_SET_GROUP_BY
                     // | TAB_SET_FILTER
    u64 group;       // TAB_TO_GROUP, TAB_RENAME_GROUP
    FmStr text;      // group name; filter text; sort/group column ("name", "size", …, or "plugin:<column id>")
    u32 value;       // VIEW_*; SORT_ASCENDING/DESCENDING
};
u64 tab_action(host, const FmTabAction*, FmStatus* status);   // returns a new group's id for TAB_NEW_GROUP
FmStatus window_action(host, FmStr window, u32 kind);          // WINDOW_FOCUS | WINDOW_CLOSE
```

`"plugin:<column id>"` in `TAB_SET_SORT` and `TAB_SET_GROUP_BY` names a column of the calling plugin only; another
plugin's column id is `NOT_FOUND`.

`TAB_SET_GROUP_BY` needs a **per-list group override in `FileList`**. Both `group_by` and `group_by_plugin` are
already fields of each list, but `sync_settings` overwrites them from the global settings whenever those change. The
list gets a flag "grouping set for this list"; while it is set, `sync_settings` leaves both fields alone. The global
value stays the default for lists without an override. View and sort already exist per list.

### 3.6 General

| Function | Implementation |
| --- | --- |
| `run_command(FmStr window, FmStr id) -> FmStatus` | Reverse lookup `COMMANDS` by `keymap::id`. `NOT_FOUND` for an unknown id, `UNSUPPORTED` when disabled (`command_enabled`). The command runs in the given window. `Root::run_command` refuses while an overlay is open, which is reported as `FAILED` |
| `start_search(FmSearch*)` | `{ list, folder, query, scope: SEARCH_FOLDER/SUBFOLDERS/CONTENTS }`: navigate, then `FileList::start_search` |
| `show_properties(FmStrList paths)`, `open_with(FmStr path)` | `Root::open_properties`, `Root::open_open_with`, or `Platform::open_with` where the capability is set |
| `open_terminal(FmStr folder, u32 where)` | `TERMINAL_TAB` / `TERMINAL_PANEL` (embedded, `TermSession::create`) / `TERMINAL_EXTERNAL` (`Platform::open_terminal`) |
| `terminal_send(FmListRef*, FmStr text)` | `TermSession::write` on the tab's active session; `NOT_FOUND` without one |
| `set_favorite(FmStr path, u32 kind, u32 on)` | `FAVORITE_FOLDER` / `FAVORITE_FILE` / `FAVORITE_PINNED` → `FolderList::add_folder`/`remove_folder`, `Shared.pins.set`, then `save_settings` |
| `show_preview(FmStr path, u32 where)` | `PREVIEW_QUICK_LOOK` / `PREVIEW_PANE`: Quick Look gets a "pinned target" that `sync_previews` leaves alone until it closes or the user moves the focus |
| `EVENT_SELECTION` | Sent for every list, with `tab` and new `pane` fields. `PluginSeen` keeps one key per list entity (iterates `all_lists()`), with the same 250 ms rest. The key is a selection **generation counter** that `Selection` increments on every change (plus the focused index), so the per-frame check is O(lists), never a hash over the selection |

### 3.7 List and UI features (for every plugin)

1. **Progress in the status bar**: a `PROGRESS_STATUS_BAR` flag for `progress_start`. Every plugin can use it. It
   shows a slim bar with the progress (`progress_update`: fraction, or unknown) and the description (its text) in
   the status bar of every window, next to the file operations progress, with a cancel ✕ when
   `PROGRESS_CANCELLABLE` is set. It reuses the `ops_status` visuals and the `total_glide` animation. Several plugin
   progresses at once show as "2 tasks" with a tooltip listing them.
2. **Per-item values in plugin columns** (in 0.5). `FmFolderData` gains `cell_names`, `cell_columns`, `cell_texts`
   (`FmStrList`, all the same length): "item X shows text Y in column Z". A cell text takes precedence over the mark
   text in that column. Sorting, grouping and quick filters use it: groups are named by it, in natural order.
   Reason: the duplicate finder groups by a hash column with tens of thousands of distinct values; one mark per
   value (the 0.4 workaround) would mean as many registrations plus their cleanup, and since no item moves into a
   later version this cannot be added afterwards.
3. **Row tint**: a `MARK_TINT_ROW` flag. The row background is tinted with the mark's color at the theme's selection
   alpha. Combined with `MARK_COLOR_NAME`, the name is also drawn in that color.
4. **Virtual folder extensions** (`FmVirtualFolder` and `DATA_ITEMS`):
   - `VIRTUAL_EDITABLE` flag: `is_read_only()` becomes false for this folder. Delete (trash), Shift+Delete, Cut,
     Copy, Rename, drag-out and the context menu then act on the real paths (`selected_paths()` already resolves
     them). New folder and Paste stay disabled.
   - After every file operation that touched the real paths of a shown virtual folder, filemar refreshes it
     (`pump::refresh_everywhere`), and the plugin answers with the current items.
   - `FmProvideRequest` gains `reason`: `PROVIDE_FIRST` (the folder is shown for the first time in this list) or
     `PROVIDE_REFRESH`.
   - `FmProvided` (`DATA_ITEMS`) gains `selected: FmStrList`. These paths are selected after loading, replacing the
     selection; a plugin usually sends them only for `PROVIDE_FIRST`. On a refresh, filemar keeps the user's
     selection minus the items that are gone (as for real folders).
   - `FmVirtualFolder` gains default `sort`, `group_by` (a column id of the plugin) and `view` (`VIEW_*`) that apply
     on first show.

### 3.8 Protocol, host and SDK

- `protocol/` (`PROTOCOL_REVISION` 4 → 5):
  - New `Query` variants for everything that blocks or returns a status: `ListRef`, `Selection`, `Selections`,
    `Commands`, `Trash`, `Select`, `TabAction`, `WindowAction`, `RunCommand`, `Undo`, `Redo`, `CancelOperation`,
    `TerminalSend`, `Favorite`.
  - `Reply::Status(i32, u64)`.
  - New `Action` variants for the asynchronous ones (file operations with all fields, `StartSearch`,
    `ShowProperties`, `OpenWith`, `OpenTerminal`, `ShowPreview`).
  - `Event::OperationProgress`; `FolderData.cells`; progress flags.
  - `data.rs` (449 lines) is split into `data/{contrib,info,actions,events}.rs`.
- `filemar-plugin-host/runtime/host_api/`: new files `ops.rs`, `tabs.rs`, `general.rs`; the `FmHostApi` table
  gets the new functions; size checks as today.
- SDK (`filemar-plugin-api/src/host/`): safe wrappers with Rust types (`ListRef`, `SelectMode`, `FileOperation`
  enum with every kind, `Conflict`, `ArchiveFormat`, `Attributes`, `TabAction`, `TrashId`, …), plus
  `Plugin::provide` with the new request fields and `Provided::Items { selected, … }`. No form-dialog types (not in
  0.5, §1).
- The version history in `abi/mod.rs` gets a 0.5 entry. The reference documentation of every struct and function
  lives in the rustdoc of `abi/`; `docs/plugins.md` gets the 0.5 overview (work package 13).

### 3.9 The 600-line limit

`abi/mod.rs` (396 lines) receives about 30 new function pointers. The new structs go into new modules
`abi/{target,select,ops,tabs,general}.rs`; only the table stays in `mod.rs`.

Already close to the limit: `client/supervisor.rs` (496), `protocol/data.rs` (449), `list/mod.rs` (484) and
`plugins/mod.rs` (380). The new action handlers on the filemar side go into
`plugins/{act_ops,act_tabs,act_general,select}.rs`; `actions.rs` keeps only the dispatch. The per-list group
override and the selection by path go into new `list/` submodules, not `list/mod.rs`.

## 4. The duplicate finder (`plugins/dupes`)

The details (settings, scan stages, how the result is shown, the start dialog) are settled when work package 11 is
reached. Fixed so far: it is a separate package like the other first-party plugins, it uses only the general API of
0.5 (including per-item cell texts for the hash/group column), and its scan logic is pure and unit-tested.

## 5. Work packages, in order

Each package ends green: `cargo test`, `cargo clippy --all-targets`, `cargo fmt --all`. Load `filemar-ui` before
every UI package.

0. **Preparation**
   - Split `protocol/data.rs` and `plugins/actions.rs` (no behavior change).
1. **Core: file-operation engine**
   - generic operations-panel job type (§3.4 "Generic panel tasks"); copy/move/trash/delete move onto it unchanged;
   - conflict policy through `ops::start*`;
   - `OP_COPY_AS` destinations;
   - `UndoEntry::Batch`, `UndoEntry::Attributes` and undo for links;
   - redo stack; `undo::undo()` returns the inverse entry of what it reverted;
   - named new items;
   - archive writers (tar, tar.gz, tar.xz via lzma-rust2 with its `encoder` feature, tar.zst via ruzstd with the
     level mapping of §3.4) with level and byte progress in `Control`;
   - compress and extract as operations-panel tasks. This also moves filemar's own Compress/Extract into the panel.

   Unit tests for each, and `scripts/bench.sh` for the listing benches (no regression).

   Done as: core `file_ops::Job` (closure on a thread, `JobResult { outcome, undo }`); filemar `ops::JobSpec` +
   `ops::start_job(spec, ConflictPolicy, origin, owner)`. `UndoEntry::Attributes` works through the core trait
   `file_ops::attrs::Attributes` (filemar passes `NoAttributes` until package 2 implements it on the platform);
   the attributes and restore jobs are started in package 7. `JobSpec::{CopyAs, NewItem, RenameMany}` exist but
   nothing starts them yet (package 7). Archive entries an extraction skips (existing, unsafe path) are reported as
   errors of the task. `scripts/bench.sh` ran, but this host (`dh-arch-sc`) has no baseline to compare with.
2. **Platform**: `Platform::set_attributes(path, &AttrChange)` for Windows (`SetFileAttributesW`; times through
   `File::set_times` with `FileTimesExt::set_created`, folders opened with `FILE_FLAG_BACKUP_SEMANTICS`) and Linux
   (mode bits, `File::set_times`), with tests for files and folders. Lossless encoding/decoding of trash ids.

   Done as: `Platform::attributes() -> Arc<dyn file_ops::attrs::Attributes>` (core's trait, read + apply) instead of
   a bare `set_attributes`, so undo and the job use the same object; filemar's undo now passes it instead of
   `NoAttributes`. Linux (`linux/attributes.rs`): times through `utimensat` (also for unreadable files), read-only
   clears all write bits and clearing it gives back the owner's (`chmod u+w`); hidden and created time return
   `Unsupported`; links are followed. Windows (`windows/attributes.rs`): `SetFileAttributesW`, times through
   `File::set_times` opened with `FILE_WRITE_ATTRIBUTES` and backup semantics; links are changed themselves. Trash ids:
   `Platform::trash_id_text` / `trash_id_from_text` (shared `trash_id.rs`: UTF-8 as is, else `hex:` + code units).
   The Windows tests were not run (only `clippy --lib` for the Windows target from Linux).
3. **ABI and SDK 0.5**: every struct, constant and function in §3, `API_MINOR = 4 → 5`, docs,
   and SDK wrappers with tests.

   Done as: new modules `abi/{target,select,ops,tabs,general}.rs` (all `abi` modules are public now), 17 new
   `FmHostApi` functions, SDK modules `host/{target,select,ops,ops_types,tabs,general}.rs` with tests in
   `host/tests.rs`. Deviations from §3: `get_selection` hands one `FmSelectionInfo` to the same sink as
   `get_selections` (not a string list), and `FmSelectionInfo` has `active`; `select` returns its status and writes
   the match count to `matched: *mut u64`; `FmTrashItem` has `directory`; `EVENT_SELECTION` carries the focused item
   in `text`; `PROGRESS_STATUS_BAR` shows the progress in the status bar instead of a card; `VIEW_DEFAULT` (0) means
   "unchanged"; `FmVirtualFolder` got `sort` (column text, as `TAB_SET_SORT`), `sort_order`, `group_by` and `view`.
   Tab group ids are strings in filemar; the ABI's `u64` group id must be derived from them (a hash, like
   `tabs/bar.rs` `chip_key`) in package 5. SDK breaks: `Host::list(&ListRef)` (no `Which`),
   `Host::file_operation(&op, &OperationOptions)`, `Host::progress_start(title, ProgressFlags)`, new fields in
   `Mark`, `FolderData`, `VirtualFolder`, `Provided::Items`. The plugins' `plugin.toml` say `api = "0.5"` (their
   versions are bumped in package 10).
   Interim until package 4: the host runtime answers the new functions with `UNSUPPORTED`
   (`runtime/host_api/pending.rs`, also `select`), `get_list` names only the lists of the window the user works
   in, `file_operation` runs only the 0.4 kinds with `CONFLICT_ASK` and no flags, and the new event, request and
   answer fields are not carried yet. `Query::List` now carries a `PANE_*` value, so `PROTOCOL_REVISION` is already
   5 (package 4 does not bump it again).
4. **Protocol and host runtime**: the messages, the `FmHostApi` table, size checks, and tests in
   `runtime/api_tests.rs` and `tests/host_process.rs`.

   Done as: new `Query` variants (`List(ListRef)`, `Selection`, `Selections`, `Commands`, `Trash`, `Select`,
   `TabAction`, `WindowAction`, `RunCommand`, `Undo`, `Redo`, `CancelOperation`, `TerminalSend`, `Favorite`) in
   `protocol/data/query.rs`; `Reply::Failed` is gone, every failure and every outcome is `Reply::Status(code,
   value)` (`Reply::FAILED`, `NOT_FOUND`, `UNSUPPORTED`, `ok(v)`). `Action::Select` became a query;
   `Action::FileOperation(FileOperation)` carries every field; `ProgressStart` carries the flags; new actions
   `StartSearch`, `ShowProperties`, `OpenWith`, `OpenTerminal`, `ShowPreview`. `Event::Selection` has `tab`, `pane`,
   `focused`; `Event::OperationProgress` is new (`Event`/`ToHost` lost `Eq` for its `f64`). `FolderData.cells`,
   `VirtualFolder` sort/group/view, `ProvideRequest.reason`, `Provided::Items.selected`, `Item.path/group`,
   `ListInfo.pane`, `TabInfo` pinned/group id/view/kind. The host (`runtime/host_api/{select,ops,tabs,general,args}.rs`,
   `pending.rs` removed) checks what it can without filemar (kinds, flags, value ranges, required strings and
   lists, pair counts, sort column syntax, cell column ids) and answers `INVALID_ARGUMENT` / `UNSUPPORTED` without
   asking; existence (lists, tabs, groups, columns, commands) is filemar's to check. Tests:
   `runtime/api05_tests.rs` (every call, field and refusal) and the fault plugin's `query` (a data and a status
   reply over the real socket). `PROTOCOL_REVISION` stays 5.
   Interim on filemar's side until the later packages: `Query::List` (done in 5) and `Query::Select` name only the
   lists of the window the user works in, and `Select` only replaces the active list's selection by the paths' names (5, 6);
   `Item.path`/`group` and `TabInfo.group_id`/`view` are empty (5); the other new queries answer `UNSUPPORTED`
   (5–8); file operations other than the 0.4 kinds without options end with `RESULT_FAILED` (7); the new actions
   are ignored (8); selection events come for the active list only, without the focused item (6); status bar
   progress shows as a card, and cells, the virtual folder defaults, `selected` and `reason` (filemar sends 0) are
   not used yet (9).
5. **filemar: targets and information**: `ListRef` resolution (window id → handle, tab id → `position_of`, pane),
   `get_list`/`get_selection`/`get_selections`/`get_commands`/`get_trash`, `FmItem.path`, and `FmTabInfo` additions.

   Done as: `plugins/targets.rs` resolves the window (`window_of`: id, else the window holding the tab, else the
   window the user works in; also `recent_window`, `view_code`), `app/plugin_targets.rs` the tab and pane inside it.
   `PANE_ACTIVE` with a tab other than the active one means that tab's own list (the second list belongs to the
   active tab's view). A tab whose list does not exist yet (restored, never activated) or a terminal tab reports its
   folder (empty for a terminal tab) with no items and no selection. The answers are in `plugins/info.rs`;
   `FileList::plugin_list_info` / `plugin_selection_info` moved to `list/plugin_info.rs` and fill `Item.path`
   (`item_path`: search hits, trash and virtual folders give the real path) and `Item.group` (only while the view
   is grouped; "Group by type" names types from the icon cache without asking for them, else like the header's
   fallback, "TXT File"). `get_commands` lists the commands the palette shows, `enabled` as in the window the user
   works in; `get_trash` lists on a worker and answers `FAILED` when the trash cannot be read. `TabInfo.group_id`
   is `tabs::bar::chip_key` of the group's string id, `view` the list's view (else the restored or the default
   view), `kind` `TAB_KIND_VIRTUAL` for the trash and plugins' virtual folders. Still interim: `Select` (6).
6. **filemar: selection**: public `FileList::select_paths(mode, &[PathBuf])`. Matching without per-item
   allocation: in a real folder, keep the requested paths whose parent equals the list's folder (compared with
   `PathCase`) and match their file names against `listing.name(i)` through one name → index map; only virtual
   folders compare the items' stored real paths. Plus select none, the pattern mode, the `folder` check, deferring
   the answer while the list loads (§3.3), the selection generation counter, and selection events per list with a
   tab id.

   Done as: `list/select_paths.rs` (`FileList::plugin_select(folder, SelectRequest, SelectAnswer)`, `items_at`)
   with the pure `PathMatcher`: in a real folder only the names of requested paths directly below it are compared
   with the listing's names; elsewhere the trash's and plugin folders' stored real paths are compared borrowed, and
   search hits (or a virtual folder's own items) build their path only when their name was asked for. Hashing goes
   through core `paths::CaseKey` (case-folded without copying). The modes are `Selection::apply(SelectMode, items)`.
   A request waits while `loader` runs (a list unloaded for the budget is read again for it) and is answered after
   the load's reselect; `folder` is checked again then. Dropping the answer (list closed) answers `NOT_FOUND`, as
   does a tab without a list (never shown, terminal). Search results are not waited for: the hits so far count.
   `SELECT_NONE` matches 0, `SELECT_INVERT` the number of shown items. The generation counter already existed
   (`Selection::version`); `FileList::selection_key` is now (version, focused item, load generation), and
   `app/plugin_selection.rs` keeps one key per list entity and sends `Event::Selection` with tab, pane and the
   focused item for each changed list. `plugins/select.rs` resolves the `ListRef` (`Root::plugin_list_entity`).
7. **filemar: file operation actions**: dispatch for every `OP_*`, confirmation dialogs for `OP_DELETE` and
   `OP_EMPTY_TRASH`, `cancel_operation`, progress events, and undo/redo (including `Cmd::Redo`, menu and keymap).

   Done as: `plugins/act_ops.rs` maps every kind to an operations-panel `JobSpec` on the undo stack of the window
   `list` names (`window_of`; no such window ends the operation `RESULT_FAILED`). New specs `Attributes`, `Restore`
   (`ops/trash_jobs.rs`: one `trash_restore` per id so each failure names its item; an item whose original place is
   taken stays in the trash) and `EmptyTrash`; `Links` got `shell` (`OP_LINK` makes `.lnk` shortcuts where the
   platform has them, named `name.lnk` or "name - Shortcut.lnk"). `OP_RENAME` now runs as a one-pair `RenameMany`
   task. `OP_DELETE` and `OP_EMPTY_TRASH` ask first (Cancel ends them `RESULT_CANCELLED`). `ops::PluginOwner` (plugin,
   id, the `OPF_SELECT` list) replaces the owner tuple; `ops/plugin.rs` builds `PluginResult` (paths from the undo
   step, `result_paths`) and throttles `Event::OperationProgress` to 4/s per operation (only when something moved;
   fraction −1 while counting); `plugins/events.rs` sends progress only to subscribers, selects `OPF_SELECT` results
   (the list reloads, then `plugin_select` waits for the load) and reloads lists showing the trash after every
   plugin operation. A plugin's operation never selects its results in the window without `OPF_SELECT` (the user's
   own still do). `cancel_operation` is `Operations::cancel_plugin`. Undo/redo moved to `app/undo.rs`; `Cmd::Redo`
   (Ctrl+Y, alias Ctrl+Shift+Z) in the Edit menu; the redo message names what is redone. The plugins' `undo`/`redo`
   answer OK once the revert started, `NOT_FOUND` when there is nothing to revert, a revert runs or an operations
   dialog is open. Finished operations' undo steps go through `record_undo`, so folder colors follow renames in a
   batch. Core: `Progress` setters are public (jobs of the UI layer), a test for trashing a folder whole. The `rename`
   self-test checks redo, but it was not run: this host has no sway/wtype for `scripts/headless.sh`. `OP_LINK`
   shortcuts and the attributes job are untested on Windows.
8. **filemar: tabs, windows, general**: `tab_action` (including the per-list group override that `sync_settings`
   respects), `window_action`, `run_command`, `start_search`, properties, open with, terminal, favorites, and the
   Quick Look pinned target.

   Done as: `plugins/act_tabs.rs` answers `TabAction`, `WindowAction`, `RunCommand`, `TerminalSend` and `Favorite`
   (column names: `sort_key`, `group_by`, `view_mode`, reusable for the virtual folder defaults of package 9; a
   `plugin:` column must be one of the caller's with `COLUMN_SORT` / `COLUMN_GROUP`, else `NOT_FOUND`, as is an
   unknown built-in name and grouping by "name"). The window applies them (`app/plugin_tabs.rs`, `TabChange`):
   group ids are found again by `chip_key`; activate and close go through `tab_cmd` like the tab bar's (closing the
   last tab closes the window), pin and the group changes call `Tabs` directly (no group name dialog);
   `TAB_NEW_GROUP` returns the new group's `chip_key`. A list change on a tab without a list is `NOT_FOUND`.
   `TAB_SET_VIEW` is `FileList::set_mode` (remembered for the folder, as the user's view command);
   `TAB_SET_SORT` sorts only that list (not the settings' order for new tabs). The group override is
   `FileList::group_override` (`list/plugin_tab.rs`): `sync_settings` keeps the list's grouping while it is set;
   the user's View → Group by (built-in or a plugin column) ends it for the active list, and the menus' check marks
   show the active list's grouping. `TAB_SET_FILTER` and `start_search` use `FileList::find_for_plugin` (scope and
   text as typed, applied at once); `start_search` navigates first when `folder` is another folder. `run_command`
   looks the id up in `COMMANDS` (also commands the palette hides), `FAILED` while an overlay or a dialog is open.
   `WINDOW_CLOSE` is the close button's path (the last window may ask, quit or go into the tray).
   `terminal_send` is `NOT_FOUND` without a session, `FAILED` while its shell has not started or has ended.
   Favorites go through Settings → Places' operations (`prefs::place_ops`: system pins where the platform has
   them). The actions (`app/plugin_general.rs`): Properties and filemar's Open with dialog are not shown while
   another dialog is open (the status bar says so); terminals in an empty `folder` use the focused list's folder,
   outside archives, home for virtual folders. `show_preview` finds out on a worker whether the path is a folder,
   then pins it in quick look or the pane (`app/preview.rs` `Pinned`, the pane is switched on in the settings when
   hidden) until the active list or its selection (version, focused item) changes or quick look closes. No new
   UI texts. Not run in the app: this host has no sway/wtype for `scripts/headless.sh` (package 12 tests these).
9. **filemar: plugin UI additions** (UI rules): status bar progress, `MARK_TINT_ROW`, cell texts
   (`list/plugin_view.rs`, `plugin_order.rs`, group headers), and the virtual folder extensions (editable, refresh
   after operations, `reason`, `selected`, default sort/group/view).

   Done as: status bar progress (`app/plugin_progress.rs`, `plugins/notes.rs` `status_bar`): one progress shows
   "title – text" with a slim bar and a ✕ when cancellable; several show "{} tasks" with one bar over the mean of the
   known fractions (`Notes::status_glide`, indeterminate while one is unknown) and a tooltip listing them; cards
   show only the other progresses. `MARK_TINT_ROW` is `PluginMark::tint_row`; `ItemState::tint` mixes the mark's
   color into the row at the selection's strength (0.20) in every view, hover is drawn over it, selection replaces
   it. Cells live per plugin, column and item in `plugins/folders/cells.rs`: a cell text is drawn instead of the
   marks (in the secondary text color, the column's alignment); sorting uses it (`sort_text`), groups are named by
   it (`item_label`; a cell and a mark with the same label share a group) and the chips list cell texts and marks
   (`column_values`, natural case-insensitive order). Core `MarkFilter.mark` became `value: MarkValue { Mark(id),
   Cell { column, text } }`. Virtual folders (`list/plugin_folder.rs`): `is_read_only` is false in an editable
   plugin folder; the new `FileList::accepts_new_items` keeps New, Paste, links, Compress, drops, Open in terminal /
   system file manager, Disk usage and custom commands off in every virtual folder. `PROVIDE_FIRST` the first time
   a list shows a folder whose plugin runs (a list remembers 64), else `PROVIDE_REFRESH`; the defaults (sort through
   `act_tabs::sort_change`, group override, view as the fallback of the folder's own view) apply then, also on the
   refresh after a restored tab's plugin started. A refresh keeps the selection by real path; `selected` replaces
   it (also on a refresh). Every finished operation re-reads plugin folders with an item under a changed folder
   (`recheck_plugin_folder`, from `Operations::changed`). An inline rename in a plugin folder renames the item in
   place like in search results (a refresh would lose it: the plugin does not know the new path). New UI text:
   "{} tasks". Not run in the app: this host has no sway/wtype (package 12).
10. **Port the existing plugins**: git, tags, bluray and the fault plugin move to API 0.5. `plugin.toml`/`Cargo.toml`
    versions are bumped (minor, because they need filemar with 0.5).

    Done as: the plugins already built against SDK 0.5 since package 3; versions git 1.2.0, bluray 1.2.0, tags
    1.1.0 (`plugin.toml` and `Cargo.toml`). Tags shows the progress of its jobs over ≥ 200 files in the status bar
    (`PROGRESS_STATUS_BAR`) instead of a card; its virtual folders stay read-only (an inline rename there would drop
    the item on the next refresh: the index does not learn the new path). Git and Blu-ray need nothing of 0.5.
    The fault plugin uses the 0.5 UI features package 12 checks: "Fault status bar progress" (toolbar: Status bar),
    `MARK_TINT_ROW` on the "e" mark, a column "Initial" with cell texts (real folders and "Text files"), and "Text
    files" is editable with sort `plugin:initial`, group by "fault", details view, and on `PROVIDE_FIRST` the names
    with an "e" preselected. `tests/host_process.rs` checks the command count (12) and the folder's flags and defaults.
    Not run in the app: this host has no sway/wtype (package 12).
11. **Duplicate finder plugin**: details are settled first (§4), then implemented on the general API.

    Done as: `plugins/dupes` 1.0.0, settled with the user: a command with the options in Settings → Plugins (no
    dialog before the search), size → checksum → byte comparison of random chunks, one virtual folder, nothing
    preselected and select commands instead. Checksum XXH3-128 (`twox-hash`): first 64 KiB of every candidate, then
    the whole file for those left (fewer bytes read than hashing every same-size file whole); the byte check reads
    the same 8 × 4 KiB (first, last, six at random, seeded per search) of every file of a group. Hard links count
    once (Linux `dev`/`ino` from the walk, Windows `GetFileInformationByHandle` on the first read). A plugin context
    menu entry cannot be limited to one folder, so "Select duplicates …" is in the Edit menu only and says where it
    works elsewhere; the folder's status text points to it. Its choice dialog offers keep oldest / newest / shortest
    path and, after a search of several folders, "Keep the files in …" per folder. The result is kept in the
    storage folder and pruned (gone or resized files, groups of one) before every listing. Scan logic in `scan/`
    is pure and unit-tested (14 tests); loading, registration, a search and the listing were checked once in the
    real host process (a throwaway test, not committed). Not run in the app: this host has no sway/wtype.
12. **Verification**
    - A self-test group `plugins` in bench mode (`crates/filemar/src/bench/`), run with the fault plugin: every
      `OP_*` on a temp folder, selection modes (also `navigate` followed directly by `select`), tab actions,
      run_command.
    - A headless run (`scripts/headless.sh`) with the fault plugin: status bar progress, an editable virtual
      folder with a preselection and tinted rows, Delete in it, the refresh afterwards, and Ctrl+Z / redo.
    - Benchmarks of selecting paths in a 100k-item virtual folder and of folder data (including cell texts) for
      100k items (memory budget ≤ 100 MB).

    Done as: self-test group `plugins` (`bench/checks/plugins{,_tabs,_ops,_ui}.rs`). In bench mode only this group
    starts plugins: `bench/plugin_setup.rs` installs the fault plugin (`FILEMAR_BENCH_FAULT`, else
    `target/fault-plugin/debug/` next to the build) into `<temp>/filemar-plugintest-config` (`Plugins::use_folders`),
    plugin updates off. The fault plugin got the command `api` (`api.rs`, `api_ops.rs`): the test writes one call
    into its storage folder, the plugin makes it through the real host process and writes the answer (value, data
    lines, its duration) and later each operation's result. The headless items are state checks in the same group
    (status bar progress and no card, tinted rows and cells in a real folder, the "Text files" preselection, default
    view and grouping, Delete with the refresh, Ctrl+Z / redo), so `scripts/headless.sh run` with
    `FILEMAR_BENCH_ONLY=plugins` covers them; screenshots stay `headless.sh shot`. The benchmarks are part of the
    group, not criterion benches: a new fault virtual folder "All files" lists the 100k folder with a cell text per
    item; logged are the time until listed and until the cells show, `select` of all 100k paths and of a pattern
    (the plugin's call time), and own memory against the budget (measured 1 s after the selection, so the
    request's short peak is not counted). The trash is never emptied (the question is cancelled);
    `cancel_operation` is checked on a copy waiting for a conflict decision (a large copy raced the cancel).
    Run headless on Linux (sway, llvmpipe): 95 passed. Fixed on the way: undo / redo now re-read plugin folders
    with items in the changed folders (`refresh_folders`; they bypass the operations panel, so Ctrl+Z in "Text
    files" did not bring the item back); tar.xz's dictionary is capped at the input's size like `xz` does (the
    default level's match finder took 64 MiB even for a tiny archive); equal cell texts of one folder data message
    share one string; IPC frame buffers over 256 KiB are released after the message (they kept the largest frame,
    ~11 MiB after a 100k selection); `FolderCache` drops data no list holds once it exceeds 20,000 items (older
    than 2 s; plugins send it again when the folder is shown). Own memory with the 100k virtual folder shown and
    selected: 93–98 MB (budget 100 MB, thumbnails on), so it is tight. Not run on Windows.
13. **i18n and docs**: German entries for every new filemar text in `crates/filemar-core/src/i18n/de/*.rs`, the
    0.5 history line in `abi/mod.rs`, `docs/plugins.md` (status line and the 0.5 overview),
    `docs/fileman-features.md` (redo, compress formats) and
    `docs/gpui-port.md` (plugin targets) where relevant.

    Done as: one German entry was missing ("… {} more" of the folder tree, older than 0.5); the 0.5 texts and the
    plugins' `i18n/de.toml` were complete (checked with a script over every `t(…)` / `tf!(…)` call and the plugins'
    literals). The 0.5 line in `abi/mod.rs` existed since package 3. `docs/plugins.md`: status, version table (0.3
    and 0.4 in order, a 0.5 row), 0.5 bullets in "In filemar" (addressing, blocking calls and their statuses,
    information, selecting, file operations, tabs and windows, general, status bar progress, cells and tinted rows,
    editable virtual folders), stale lines fixed (the self-test starts plugins, plugin columns sort since 0.4, `abi/`
    is a folder), a 0.5 Rust example (compile-checked against the SDK outside the repo), the fault plugin's `api`
    command and "All files", and the tests (`api05_tests.rs`, the self-test group). `docs/fileman-features.md` stays a
    verbatim copy of FileMan's list: filemar's additions (redo, wider undo, compress / extract in the panel, the tar
    writers only plugins use so far, plugins) are a list in its header comment. filemar's own Compress still writes
    ZIP only. `docs/gpui-port.md`: "Plugin targets". `PLAN.md` phase 22 row names 0.5 and the Duplicate finder.

## 6. Risks and points to watch

- **Plugins get more power**: they can delete, empty the trash, close windows and run any command.
  Permanent deletion and emptying the trash always ask the user; the trash is undoable. Everything else is as
  dangerous as a click. A permission system in the manifest is out of scope.
- **Blocking calls** (`select`, `tab_action`, …) wait up to `QUERY_TIMEOUT_MS`. A plugin calling them from its
  `invoke` blocks its thread, which is allowed; the SDK docs say so. `select` on a loading list waits for the load
  (§3.3), so a slow folder can reach the timeout; the docs say that too.
- **Large virtual folders**: folder data for 100k items is a few MB of postcard per refresh (within `MAX_FRAME` =
  64 MB). The refresh after an operation sends everything again; that is fine at this size.
- **Redo** touches every `UndoEntry` kind. It needs one test per kind (undo → redo → state as after the operation),
  plus one per kind where the undo fails for part of the items (the redo entry holds only the reverted part).
- **zstd levels**: tar.zst ignores levels above 0 until `ruzstd` implements more than `Fastest`; documented in the
  rustdoc, not hidden.
