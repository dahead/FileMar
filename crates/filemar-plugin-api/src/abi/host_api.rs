//! The host's function table: what filemar offers a plugin.

use super::*;
use std::ffi::c_void;

/// What the host offers a plugin. Valid from `init` until `shutdown` returns; all functions are thread-safe.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct FmHostApi {
    pub size: usize,
    /// API version of the host.
    pub api_major: u16,
    pub api_minor: u16,
    /// Opaque; the first argument of every function below.
    pub host: *mut c_void,
    /// Writes to the plugin's log (shown in Settings → Plugins).
    pub log: unsafe extern "C" fn(host: *mut c_void, level: u32, message: FmStr),
    /// Registers a command; a second registration of the same id fails with `DUPLICATE_ID`.
    pub register_command: unsafe extern "C" fn(host: *mut c_void, command: *const FmCommand) -> FmStatus,
    pub register_menu_item: unsafe extern "C" fn(host: *mut c_void, item: *const FmMenuItem) -> FmStatus,
    /// Removes a contribution of any kind by id (a command also removes the menu items that run it).
    pub unregister: unsafe extern "C" fn(host: *mut c_void, id: FmStr) -> FmStatus,
    /// The plugin's own folder for data and settings (exists; kept across updates, deleted with the plugin).
    pub storage_dir: unsafe extern "C" fn(host: *mut c_void) -> FmStr,
    /// filemar's UI language as a BCP 47 tag (today the primary language only: `"en"`, `"de"`).
    pub language: unsafe extern "C" fn(host: *mut c_void) -> FmStr,
    /// Shows a short message in the status bar of the window the user works in (`LOG_ERROR`: as an error). Use it
    /// for the result of a command; the text is in filemar's language.
    pub show_status: unsafe extern "C" fn(host: *mut c_void, level: u32, text: FmStr),
    /// Sets the events the plugin gets through [`FmPluginApi::event`] (`EVENT_*` flags; 0: none). Replaces the
    /// previous set.
    pub subscribe: unsafe extern "C" fn(host: *mut c_void, events: u32) -> FmStatus,
    /// Registers a column of the details view; see [`FmColumn`].
    pub register_column: unsafe extern "C" fn(host: *mut c_void, column: *const FmColumn) -> FmStatus,
    /// Registers a mark that folder data assigns to items; see [`FmMark`].
    pub register_mark: unsafe extern "C" fn(host: *mut c_void, mark: *const FmMark) -> FmStatus,
    /// Registers an icon; see [`FmIcon`].
    pub register_icon: unsafe extern "C" fn(host: *mut c_void, icon: *const FmIcon) -> FmStatus,
    /// Sets the plugin's data for one folder (marks of its items, status bar text), replacing what it set for that
    /// folder before. Callable at any time from any thread; filemar caches it and paints from the cache.
    pub set_folder_data: unsafe extern "C" fn(host: *mut c_void, data: *const FmFolderData) -> FmStatus,
    /// Removes the plugin's data of `folder` (empty: of every folder).
    pub clear_folder_data: unsafe extern "C" fn(host: *mut c_void, folder: FmStr) -> FmStatus,
    /// filemar's version (`"1.4.0"`).
    pub app_version: unsafe extern "C" fn(host: *mut c_void) -> FmStr,
    /// `text` in filemar's language from the plugin's translations (`i18n/<language>.po`); `text` itself when there
    /// is none. A translation lives until `shutdown`; `text` returned as it is lives only as long as the argument
    /// (API 0.6: before, every result was kept until `shutdown`, so changing texts made the host grow).
    pub translate: unsafe extern "C" fn(host: *mut c_void, text: FmStr) -> FmStr,
    // ---- UI ([`ui`]) ----
    /// A button that runs a command, in the command bar or in one of the plugin's toolbars; see [`FmButton`].
    pub register_button: unsafe extern "C" fn(host: *mut c_void, button: *const FmButton) -> FmStatus,
    /// A toolbar of the plugin's own, shown below the command bar; see [`FmToolbar`].
    pub register_toolbar: unsafe extern "C" fn(host: *mut c_void, toolbar: *const FmToolbar) -> FmStatus,
    /// An entry in one of the menu bar's menus; see [`FmMenuBarItem`].
    pub register_menu_bar_item: unsafe extern "C" fn(host: *mut c_void, item: *const FmMenuBarItem) -> FmStatus,
    /// An item in the status bar of every window; see [`FmStatusItem`].
    pub register_status_item: unsafe extern "C" fn(host: *mut c_void, item: *const FmStatusItem) -> FmStatus,
    /// Changes a status bar item's text and tooltip (paced like `progress_update`).
    pub set_status_item: unsafe extern "C" fn(host: *mut c_void, id: FmStr, text: FmStr, tooltip: FmStr) -> FmStatus,
    /// A provider of icons, thumbnails, previews or properties for some file types; see [`FmProvider`].
    pub register_provider: unsafe extern "C" fn(host: *mut c_void, provider: *const FmProvider) -> FmStatus,
    /// A setting shown on the plugin's settings page; see [`FmSetting`].
    pub register_setting: unsafe extern "C" fn(host: *mut c_void, setting: *const FmSetting) -> FmStatus,
    /// The value of one of the plugin's settings (its default until the user changes it), handed to `sink`.
    pub get_setting: unsafe extern "C" fn(host: *mut c_void, id: FmStr, user: *mut c_void, sink: FmStrSink) -> FmStatus,
    /// Changes one of the plugin's settings (filemar stores it; no `EVENT_SETTING` follows for the plugin's own
    /// change).
    pub set_setting: unsafe extern "C" fn(host: *mut c_void, id: FmStr, value: FmStr) -> FmStatus,
    /// Shows a dialog in the window the user works in; returns its id (0: failed). The answer comes as an
    /// `EVENT_DIALOG` event with that id.
    pub show_dialog: unsafe extern "C" fn(host: *mut c_void, dialog: *const FmDialog) -> u64,
    // ---- Information ([`info`]) ----
    /// The state of a list of files ([`FmListRef`]; null: the focused list of the window the user works in), handed
    /// to `sink`. `NOT_FOUND` when there is no such list; `UNSUPPORTED` when it shows nodes (`get_node_list`
    /// reads those, API 0.9); `FAILED` when its names and paths exceed 32 MB. Blocks until filemar answered.
    pub get_list: unsafe extern "C" fn(
        host: *mut c_void,
        list: *const FmListRef,
        user: *mut c_void,
        sink: FmListSink,
    ) -> FmStatus,
    /// filemar's windows with their tabs, handed to `sink`. Blocks until filemar answered.
    pub get_windows: unsafe extern "C" fn(host: *mut c_void, user: *mut c_void, sink: FmWindowsSink) -> FmStatus,
    /// The colors of filemar's theme; fills `theme` up to its `size`. Does not block.
    pub get_theme: unsafe extern "C" fn(host: *mut c_void, theme: *mut FmTheme) -> FmStatus,
    /// The clipboard's text and files, handed to `sink`. Blocks until filemar answered.
    pub get_clipboard: unsafe extern "C" fn(host: *mut c_void, user: *mut c_void, sink: FmClipboardSink) -> FmStatus,
    // ---- Actions ([`actions`]) ----
    /// Puts text and / or files on the clipboard (files: for paste in a file manager, `cut` to move them).
    pub set_clipboard: unsafe extern "C" fn(host: *mut c_void, clipboard: *const FmClipboard) -> FmStatus,
    /// Shows a folder; see [`FmNavigate`].
    pub navigate: unsafe extern "C" fn(host: *mut c_void, navigate: *const FmNavigate) -> FmStatus,
    /// Selects items of a list; see [`FmSelect`]. Blocks until filemar answered; writes the number of matched items
    /// to `matched` (may be null).
    pub select: unsafe extern "C" fn(host: *mut c_void, select: *const FmSelect, matched: *mut u64) -> FmStatus,
    /// Reads the lists showing `folder` again (empty: the active list of the window the user works in). A virtual
    /// folder of the plugin without an argument refreshes it with every argument.
    pub refresh: unsafe extern "C" fn(host: *mut c_void, folder: FmStr) -> FmStatus,
    /// Opens a file with its default application, or shows a folder in the active list. The path of a node (API
    /// 0.9): a container is shown in the active list, any other node is activated as a double click on it is (its
    /// plugin's activation where its type has [`CAN_ACTIVATE`], else what it holds in a tab of its own).
    pub open: unsafe extern "C" fn(host: *mut c_void, path: FmStr) -> FmStatus,
    /// Runs a file operation with filemar's engine (progress, conflicts, undo); returns its id (0: refused, e.g. an
    /// invalid argument or a kind this filemar does not support). The result comes as an `EVENT_OPERATION` event with
    /// that id. See [`FmFileOperation`].
    pub file_operation: unsafe extern "C" fn(host: *mut c_void, operation: *const FmFileOperation) -> u64,
    /// Shows a notification in the window the user works in (`LOG_*` level: error, warning, information).
    pub notify: unsafe extern "C" fn(host: *mut c_void, level: u32, title: FmStr, text: FmStr),
    /// Shows a progress card for long work (with [`PROGRESS_STATUS_BAR`]: a bar in the status bar); returns its id
    /// (0: unknown flags). With [`PROGRESS_CANCELLABLE`] it can be cancelled: a click sends `EVENT_PROGRESS` and
    /// makes `progress_cancelled` true.
    pub progress_start: unsafe extern "C" fn(host: *mut c_void, title: FmStr, flags: u32) -> u64,
    /// Moves the progress (`fraction` 0..=1; below 0: unknown) and sets its text (empty: unchanged). Call it as often
    /// as you like: the host sends at most ten updates a second per card, the newest last.
    pub progress_update: unsafe extern "C" fn(host: *mut c_void, id: u64, fraction: f32, text: FmStr),
    /// Removes the progress card.
    pub progress_end: unsafe extern "C" fn(host: *mut c_void, id: u64),
    /// 1 when the user cancelled the progress, else 0. Does not block: poll it in a loop.
    pub progress_cancelled: unsafe extern "C" fn(host: *mut c_void, id: u64) -> u32,
    // ---- Places ([`places`], API 0.4) ----
    /// The plugin's id (from its manifest), e.g. for the paths of its virtual folders. Lives until `shutdown`.
    pub plugin_id: unsafe extern "C" fn(host: *mut c_void) -> FmStr,
    /// A section of the navigation pane; see [`FmSidebarSection`].
    pub register_sidebar_section: unsafe extern "C" fn(host: *mut c_void, section: *const FmSidebarSection) -> FmStatus,
    /// Sets the entries of one of the plugin's navigation pane sections, replacing the previous ones (none: the
    /// section is not shown). Callable at any time from any thread.
    pub set_sidebar_entries: unsafe extern "C" fn(
        host: *mut c_void,
        section: FmStr,
        entries: *const FmSidebarEntry,
        count: usize,
    ) -> FmStatus,
    /// A virtual folder; see [`FmVirtualFolder`].
    pub register_virtual_folder: unsafe extern "C" fn(host: *mut c_void, folder: *const FmVirtualFolder) -> FmStatus,
    // ---- Information (API 0.5) ----
    /// The selection of a list (null: the focused list of the window the user works in), handed to `sink` as one
    /// [`FmSelectionInfo`]. `NOT_FOUND` when there is no such list; `FAILED` when its paths exceed 32 MB (for
    /// `get_selections`: all lists together). Blocks until filemar answered.
    pub get_selection: unsafe extern "C" fn(
        host: *mut c_void,
        list: *const FmListRef,
        user: *mut c_void,
        sink: FmSelectionsSink,
    ) -> FmStatus,
    /// The selections of every list: each tab of each window and each shown second list. Blocks.
    pub get_selections: unsafe extern "C" fn(host: *mut c_void, user: *mut c_void, sink: FmSelectionsSink) -> FmStatus,
    /// filemar's built-in commands ([`FmCommandInfo`]) for `run_command`. Blocks.
    pub get_commands: unsafe extern "C" fn(host: *mut c_void, user: *mut c_void, sink: FmCommandsSink) -> FmStatus,
    /// The items of the trash, newest first ([`FmTrashItem`]). `UNSUPPORTED` where the platform has no trash to
    /// list. Blocks.
    pub get_trash: unsafe extern "C" fn(host: *mut c_void, user: *mut c_void, sink: FmTrashSink) -> FmStatus,
    // ---- File operations (API 0.5, [`ops`]) ----
    /// Cancels one of the plugin's file operations (as the user's Cancel on its card; its
    /// `EVENT_OPERATION` follows). `NOT_FOUND` when it ended already or is not the plugin's. Blocks.
    pub cancel_operation: unsafe extern "C" fn(host: *mut c_void, id: u64) -> FmStatus,
    /// Undoes the last step on the undo stack of `window` (empty: the window the user works in), like Ctrl+Z – the
    /// user's steps too. `NOT_FOUND` when there is nothing to undo or no such window. Blocks until the undo started.
    pub undo: unsafe extern "C" fn(host: *mut c_void, window: FmStr) -> FmStatus,
    /// Redoes the last undone step of `window`, like Ctrl+Y; as `undo`.
    pub redo: unsafe extern "C" fn(host: *mut c_void, window: FmStr) -> FmStatus,
    // ---- Tabs and windows (API 0.5, [`tabs`]) ----
    /// An action on a tab or one of its lists; see [`FmTabAction`]. Writes the outcome to `status` (may be null):
    /// `NOT_FOUND` for an unknown tab, group or column. Returns the new group's id for `TAB_NEW_GROUP`, else 0.
    /// Blocks.
    pub tab_action: unsafe extern "C" fn(host: *mut c_void, action: *const FmTabAction, status: *mut FmStatus) -> u64,
    /// `WINDOW_FOCUS` or `WINDOW_CLOSE` on `window` (empty: the window the user works in). Blocks.
    pub window_action: unsafe extern "C" fn(host: *mut c_void, window: FmStr, kind: u32) -> FmStatus,
    // ---- General (API 0.5, [`general`]) ----
    /// Runs one of filemar's commands by id ([`FmCommandInfo::id`]) in `window` (empty: the window the user works
    /// in), like its shortcut. `NOT_FOUND` for an unknown id, `UNSUPPORTED` while it is disabled, `FAILED` while a
    /// dialog or another overlay is open. Blocks.
    pub run_command: unsafe extern "C" fn(host: *mut c_void, window: FmStr, id: FmStr) -> FmStatus,
    /// Starts a search; see [`FmSearch`].
    pub start_search: unsafe extern "C" fn(host: *mut c_void, search: *const FmSearch) -> FmStatus,
    /// Opens the Properties dialog of `paths` (full paths) in the window the user works in.
    pub show_properties: unsafe extern "C" fn(host: *mut c_void, paths: FmStrList) -> FmStatus,
    /// Shows the "Open with" choice for the file `path`: a real file, or a node whose type has the role of a file
    /// ([`super::ROLE_FILE`]), which filemar fetches first.
    pub open_with: unsafe extern "C" fn(host: *mut c_void, path: FmStr) -> FmStatus,
    /// Opens a terminal in `folder` (empty: the folder of the focused list): `TERMINAL_*`.
    pub open_terminal: unsafe extern "C" fn(host: *mut c_void, folder: FmStr, place: u32) -> FmStatus,
    /// Types `text` into the active terminal of the tab `list` names (a terminal tab, or the tab's terminal panel)
    /// as if the user typed it (`"\r"` runs a line). `NOT_FOUND` when it has none. Blocks.
    pub terminal_send: unsafe extern "C" fn(host: *mut c_void, list: *const FmListRef, text: FmStr) -> FmStatus,
    /// Adds (`on` 1) or removes (`on` 0) `path` as a favorite of the kind `FAVORITE_*`. Blocks. The path of a node
    /// (API 0.9) adds it to the favorites with its label and type once its plugin said what it is (`kind`
    /// `FAVORITE_FOLDER` or `FAVORITE_FILE`; `FAVORITE_PINNED` is `UNSUPPORTED`).
    pub set_favorite: unsafe extern "C" fn(host: *mut c_void, path: FmStr, kind: u32, on: u32) -> FmStatus,
    /// Shows the preview of the file `path`: `PREVIEW_*`.
    pub show_preview: unsafe extern "C" fn(host: *mut c_void, path: FmStr, place: u32) -> FmStatus,
    // ---- Forms (API 0.9, [`form`]) ----
    /// Shows `text` as the error of the control `field` of the open dialog `dialog` (empty: no error); the default
    /// button stays off while a control has one. Nothing happens once the dialog is closed.
    pub dialog_field_error: unsafe extern "C" fn(host: *mut c_void, dialog: u64, field: FmStr, text: FmStr) -> FmStatus,
    /// The state of the open dialog `dialog` shown with `FORM_KEEP_OPEN`: `DIALOG_BUSY` / `DIALOG_ERROR` with
    /// `text`, or `DIALOG_CLOSE`. Nothing happens once the dialog is closed.
    pub dialog_state: unsafe extern "C" fn(host: *mut c_void, dialog: u64, state: u32, text: FmStr) -> FmStatus,
    /// Stores `value` (at most [`SECRET_MAX_BYTES`]) under `key` (an id) in the user's credential store, replacing
    /// what was stored there ([`form`]). Blocks until it is stored – the store may ask the user to unlock it first –,
    /// so call it from a thread of your own, never from `invoke` or `event`. `UNSUPPORTED`: there is no store (no
    /// keyring running); `FAILED`: the store refused (the plugin's log says why).
    pub secret_set: unsafe extern "C" fn(host: *mut c_void, key: FmStr, value: FmStr) -> FmStatus,
    /// Hands the value stored under `key` to `sink`, borrowed for the call (overwrite your copy once it is used).
    /// `NOT_FOUND`: nothing is stored. Blocks like `secret_set`.
    pub secret_get: unsafe extern "C" fn(host: *mut c_void, key: FmStr, user: *mut c_void, sink: FmStrSink) -> FmStatus,
    /// Removes the value stored under `key`; nothing stored is no error. Blocks like `secret_set`.
    pub secret_delete: unsafe extern "C" fn(host: *mut c_void, key: FmStr) -> FmStatus,
    // ---- Nodes (API 0.9, [`node`]) ----
    /// Registers a node type ([`FmNodeType`]), at any time from any thread; an id registered before is replaced.
    pub register_node_type: unsafe extern "C" fn(host: *mut c_void, node_type: *const FmNodeType) -> FmStatus,
    /// Registers a field ([`FmField`]), at any time from any thread; an id registered before is replaced.
    pub register_field: unsafe extern "C" fn(host: *mut c_void, field: *const FmField) -> FmStatus,
    /// Registers a profile ([`FmProfile`]), at any time from any thread; an id registered before is replaced and
    /// lists showing children with it follow. Its fields must be registered.
    pub register_profile: unsafe extern "C" fn(host: *mut c_void, profile: *const FmProfile) -> FmStatus,
    /// Registers a root ([`FmRoot`]); its node type and profile must be registered.
    pub register_root: unsafe extern "C" fn(host: *mut c_void, root: *const FmRoot) -> FmStatus,
    /// The path that names the node `address` in every call that takes a path (`navigate`, `select`, `refresh`,
    /// `nodes_changed`, …), handed to `sink`. Does not block.
    pub node_path: unsafe extern "C" fn(
        host: *mut c_void,
        address: *const FmAddress,
        user: *mut c_void,
        sink: FmStrSink,
    ) -> FmStatus,
    /// The node that `path` names – as selections, invocations and events name nodes –, handed to `sink`.
    /// `NOT_FOUND`: not a node of this plugin (e.g. a real file). Does not block.
    pub node_address:
        unsafe extern "C" fn(host: *mut c_void, path: FmStr, user: *mut c_void, sink: FmAddressSink) -> FmStatus,
    /// From any thread: children of the container `path` were added, changed or removed ([`FmNodeChanges`]). Lists
    /// showing them and children filemar holds change in place, keeping the selection and the scroll position.
    pub nodes_changed: unsafe extern "C" fn(host: *mut c_void, path: FmStr, changes: *const FmNodeChanges) -> FmStatus,
    /// From any thread: what the container `path` says about itself changed: lists showing its children, tabs and
    /// the address bar follow. Replaces the whole description.
    pub description_changed:
        unsafe extern "C" fn(host: *mut c_void, path: FmStr, description: *const FmDescription) -> FmStatus,
    /// The paths of every container of the plugin whose children a list shows or filemar holds. Blocks until
    /// filemar answered.
    pub get_held_nodes: unsafe extern "C" fn(host: *mut c_void, user: *mut c_void, sink: FmStrListSink) -> FmStatus,
    // ---- Answers to requests (API 0.9, [`request`]); all from any thread ----
    /// Children of a container (`children`) in any number of batches, `done` 1 with the last; or the one node of
    /// `stat`, with `done` 1. `NOT_FOUND` from every answer function: the job ended or was cancelled.
    pub answer_nodes:
        unsafe extern "C" fn(host: *mut c_void, job: u64, nodes: *const FmNode, count: usize, done: u32) -> FmStatus,
    /// A message instead of children (`children`), e.g. "Not connected", shown in the empty list; `command`: the
    /// id of one of the plugin's commands, shown as a button below it (empty: none). Ends the job.
    pub answer_message: unsafe extern "C" fn(host: *mut c_void, job: u64, text: FmStr, command: FmStr) -> FmStatus,
    /// What a node says about itself (`describe`); null: every field at its default.
    pub answer_description:
        unsafe extern "C" fn(host: *mut c_void, job: u64, description: *const FmDescription) -> FmStatus,
    /// The node a typed address names (`resolve`).
    pub answer_address: unsafe extern "C" fn(host: *mut c_void, job: u64, address: *const FmAddress) -> FmStatus,
    /// Bytes of what a node holds (`read`), at most `STREAM_CHUNK_MAX`; `end` 1, or no bytes: it ends there.
    pub answer_bytes:
        unsafe extern "C" fn(host: *mut c_void, job: u64, bytes: *const u8, count: usize, end: u32) -> FmStatus,
    /// The bytes of a `write` were taken, all of them; or the text of a `save` was written.
    pub answer_done: unsafe extern "C" fn(host: *mut c_void, job: u64) -> FmStatus,
    /// The request failed: why, in filemar's language – filemar shows it to the user. Ends every job.
    pub answer_error: unsafe extern "C" fn(host: *mut c_void, job: u64, text: FmStr) -> FmStatus,
    /// How far the open job `job` is: `fraction` 0..=1 (below 0: unknown), `done` of `total` units of the job's
    /// own (nodes, bytes; 0: not counted) and the item it works on (may be empty). Call it as often as you like:
    /// filemar gets at most ten a second per job, the newest last.
    pub job_progress: unsafe extern "C" fn(
        host: *mut c_void,
        job: u64,
        fraction: f64,
        done: u64,
        total: u64,
        item: FmStr,
    ) -> FmStatus,
    /// From any thread: up to `length` bytes (at most `STREAM_CHUNK_MAX`) from `offset` of the file `path` – a
    /// real file's full path, or the path of a node of any plugin (filemar asks its plugin) –, handed to `sink`
    /// once. Fewer bytes than asked without `end`: ask for the rest. Blocks until the bytes are there, however
    /// long the node's plugin takes, so call it from a thread of your own unless the file is a real one.
    /// `NOT_FOUND`: no such file, or its plugin does not run; `UNSUPPORTED`: its node type cannot be read
    /// (`CAN_READ`); `FAILED`: reading failed (the plugin's log says why); `DEADLOCK`: one of the plugin's own
    /// nodes read on the thread of its calls, which would have to answer; `CANCELLED`: filemar cancelled `job`,
    /// the job of the plugin this read serves (0: none).
    pub read: unsafe extern "C" fn(
        host: *mut c_void,
        job: u64,
        path: FmStr,
        offset: u64,
        length: u64,
        user: *mut c_void,
        sink: FmBytesSink,
    ) -> FmStatus,
    /// From any thread: the plugin is alive. Call it about once a second from the thread of a call that works for
    /// long without calling the host.
    pub beat: unsafe extern "C" fn(host: *mut c_void),
    // ---- Answers to requests about files (API 0.9, [`file`]); all from any thread ----
    /// An icon (`icon`), a thumbnail (`thumbnail`) or a preview that is an image (`preview`).
    pub answer_image: unsafe extern "C" fn(host: *mut c_void, job: u64, image: *const FmImage) -> FmStatus,
    /// A preview that is a document (`preview`), or what a file's tab shows read-only (`viewer`).
    pub answer_document: unsafe extern "C" fn(host: *mut c_void, job: u64, document: *const FmDocument) -> FmStatus,
    /// The rows of a Properties section (`properties`); none: the section is not shown.
    pub answer_rows: unsafe extern "C" fn(host: *mut c_void, job: u64, rows: *const FmRow, count: usize) -> FmStatus,
    /// The text a file's tab shows (`viewer`).
    pub answer_text: unsafe extern "C" fn(host: *mut c_void, job: u64, text: *const FmText) -> FmStatus,
    // ---- Jobs (API 0.9, [`job`]) ----
    /// Starts work of the plugin's own as a job and shows it ([`FmJobStart`]); writes its number to `job`. Report
    /// with `job_progress`, end it with `job_end`. `UNSUPPORTED`: an unknown flag.
    pub job_start: unsafe extern "C" fn(host: *mut c_void, start: *const FmJobStart, job: *mut u64) -> FmStatus,
    /// The work started with `job_start` is over – done, failed or cancelled: its card goes. `NOT_FOUND`: no such
    /// work of the plugin.
    pub job_end: unsafe extern "C" fn(host: *mut c_void, job: u64) -> FmStatus,
    /// Cancels a file operation the plugin asked for, as the user's Cancel on its card; its `EVENT_JOB_ENDED`
    /// follows. `NOT_FOUND`: it ended already or is not the plugin's. Blocks until filemar answered.
    pub job_cancel: unsafe extern "C" fn(host: *mut c_void, job: u64) -> FmStatus,
    // ---- File operations (API 0.9, [`ops`]): each writes the number of its job to `job` (may be null) ----
    // `INVALID_ARGUMENT`: something the operation needs is missing; `UNSUPPORTED`: an unknown flag, policy or
    // format, or a node where a real file is needed.
    /// Copies items into a folder.
    pub op_copy: FmOperationFn<FmTransfer>,
    /// Moves items into a folder.
    pub op_move: FmOperationFn<FmTransfer>,
    /// Copies each item to a full path of its own.
    pub op_copy_as: FmOperationFn<FmCopyAs>,
    /// Renames items as one undo step.
    pub op_rename: FmOperationFn<FmRename>,
    /// Moves items to the trash.
    pub op_trash: FmOperationFn<FmRemove>,
    /// Deletes items permanently; filemar asks the user first.
    pub op_delete: FmOperationFn<FmRemove>,
    /// Writes items into a new archive.
    pub op_compress: FmOperationFn<FmCompress>,
    /// Extracts archives into a folder.
    pub op_extract: FmOperationFn<FmExtract>,
    /// Creates a folder.
    pub op_new_folder: FmOperationFn<FmCreate>,
    /// Creates an empty file.
    pub op_new_file: FmOperationFn<FmCreate>,
    /// Creates links to items: shortcuts on Windows, symbolic links on Linux.
    pub op_link: FmOperationFn<FmLink>,
    /// Creates symbolic links to items.
    pub op_symlink: FmOperationFn<FmLink>,
    /// Restores items of the trash to their original places.
    pub op_restore: FmOperationFn<FmRestore>,
    /// Empties the trash; filemar asks the user first.
    pub op_empty_trash:
        unsafe extern "C" fn(host: *mut c_void, options: *const FmOperationOptions, job: *mut u64) -> FmStatus,
    /// Changes attributes and times of items.
    pub op_set_attributes: FmOperationFn<FmSetAttributes>,
    // ---- Dialogs and settings (API 0.9, [`form`]) ----
    /// Shows a dialog in the window the user works in ([`FmForm`]) and writes its id to `dialog`. The answer comes
    /// as an `EVENT_DIALOG` event with that id.
    pub show_form: unsafe extern "C" fn(host: *mut c_void, form: *const FmForm, dialog: *mut u64) -> FmStatus,
    /// A setting on the plugin's settings page, described as a control ([`FmControl`]: a text, a number, a check
    /// box or a drop-down; `UNSUPPORTED` for the other kinds and for flags).
    pub define_setting: unsafe extern "C" fn(host: *mut c_void, setting: *const FmControl) -> FmStatus,
    // ---- Tabs and lists (API 0.9, [`tabs`]); `tab` / `list` null: the focused list of the window the user works
    // in, and its tab. All block until filemar answered; `NOT_FOUND`: no such tab, list, group or column ----
    /// Makes the tab its window's active tab.
    pub tab_activate: unsafe extern "C" fn(host: *mut c_void, tab: *const FmListRef) -> FmStatus,
    /// Closes the tab (also a pinned one).
    pub tab_close: unsafe extern "C" fn(host: *mut c_void, tab: *const FmListRef) -> FmStatus,
    /// Pins the tab (`pinned` 1) or unpins it (0).
    pub tab_pin: unsafe extern "C" fn(host: *mut c_void, tab: *const FmListRef, pinned: u32) -> FmStatus,
    /// Moves the tab into the group `group` of its window ([`FmTabInfo::group_id`]); 0: takes it out of its group.
    pub tab_group: unsafe extern "C" fn(host: *mut c_void, tab: *const FmListRef, group: u64) -> FmStatus,
    /// Puts the tab into a new group named `name` and writes the group's id to `group` (may be null).
    pub tab_group_new:
        unsafe extern "C" fn(host: *mut c_void, tab: *const FmListRef, name: FmStr, group: *mut u64) -> FmStatus,
    /// Renames the group `group` of `window` (empty: the window the user works in).
    pub group_rename: unsafe extern "C" fn(host: *mut c_void, window: FmStr, group: u64, name: FmStr) -> FmStatus,
    /// Sets the list's view: `VIEW_*`, not `VIEW_DEFAULT`.
    pub list_set_view: unsafe extern "C" fn(host: *mut c_void, list: *const FmListRef, view: u32) -> FmStatus,
    /// Sorts the list by the column `by` (see [`COLUMN_PLUGIN_PREFIX`]) in the direction `order` (`SORT_*`).
    pub list_set_sort:
        unsafe extern "C" fn(host: *mut c_void, list: *const FmListRef, by: FmStr, order: u32) -> FmStatus,
    /// Groups the list by the column `by` (see [`COLUMN_PLUGIN_PREFIX`]); empty: no grouping. The list keeps it
    /// until the plugin or the user changes it; filemar's grouping setting no longer applies to that list.
    pub list_set_grouping: unsafe extern "C" fn(host: *mut c_void, list: *const FmListRef, by: FmStr) -> FmStatus,
    /// Sets the list's quick filter (filter box); empty: clears it.
    pub list_set_filter: unsafe extern "C" fn(host: *mut c_void, list: *const FmListRef, filter: FmStr) -> FmStatus,
    // ---- Selecting (API 0.9, [`select`]); all block until filemar answered and write the number of matched
    // items to `matched` (may be null) ----
    /// Selects the items that paths name; see [`FmSelectItems`].
    pub select_items:
        unsafe extern "C" fn(host: *mut c_void, items: *const FmSelectItems, matched: *mut u64) -> FmStatus,
    /// Selects the items whose names match a pattern; see [`FmSelectPattern`].
    pub select_pattern:
        unsafe extern "C" fn(host: *mut c_void, pattern: *const FmSelectPattern, matched: *mut u64) -> FmStatus,
    /// Selects every item the list shows (after filters).
    pub select_all: unsafe extern "C" fn(host: *mut c_void, list: *const FmListRef, matched: *mut u64) -> FmStatus,
    /// Clears the list's selection.
    pub select_none: unsafe extern "C" fn(host: *mut c_void, list: *const FmListRef) -> FmStatus,
    /// Inverts the list's selection; `matched`: the number of items the list shows.
    pub select_invert: unsafe extern "C" fn(host: *mut c_void, list: *const FmListRef, matched: *mut u64) -> FmStatus,
    // ---- A plugin's data of a folder (API 0.9, [`view`]): `folder` is a folder's full path or the path of a
    // container of nodes. Each call replaces its part and keeps the others; callable at any time from any
    // thread. `clear_folder_data` removes all of them ----
    /// The marks of the folder's items (`count` elements; none: no item has a mark). Items that are not in the
    /// folder are ignored.
    pub set_item_marks:
        unsafe extern "C" fn(host: *mut c_void, folder: FmStr, marks: *const FmItemMark, count: usize) -> FmStatus,
    /// The values the folder's items have for the plugin's field `field` (`count` elements; none: the field has
    /// no values there). The field is a column of the folder while it has values. `NOT_FOUND`: no such field.
    pub set_item_values: unsafe extern "C" fn(
        host: *mut c_void,
        folder: FmStr,
        field: FmStr,
        values: *const FmItemValue,
        count: usize,
    ) -> FmStatus,
    /// The text in the status bar while the folder is shown (e.g. `"Git: main"`); empty: none.
    pub set_folder_status: unsafe extern "C" fn(host: *mut c_void, folder: FmStr, text: FmStr) -> FmStatus,
    // ---- Information (API 0.9) ----
    /// The state of a list that shows nodes (`list` null: the focused list of the window the user works in),
    /// handed to `sink`: the nodes with their types and values. `NOT_FOUND` when there is no such list;
    /// `UNSUPPORTED` when it shows files (`get_list` reads those); `FAILED` when the nodes exceed 32 MB. Blocks
    /// until filemar answered.
    pub get_node_list: unsafe extern "C" fn(
        host: *mut c_void,
        list: *const FmListRef,
        user: *mut c_void,
        sink: FmNodeListSink,
    ) -> FmStatus,
    // ---- Context menu entries (API 0.9, [`command`]): one registration per place; the command must be
    // registered (`NOT_FOUND`) ----
    /// An entry in the context menu of selected files; see [`FmFileMenuItem`].
    pub register_file_menu_item: unsafe extern "C" fn(host: *mut c_void, item: *const FmFileMenuItem) -> FmStatus,
    /// An entry in the context menu of selected folders.
    pub register_folder_menu_item: unsafe extern "C" fn(host: *mut c_void, item: *const FmMenuEntry) -> FmStatus,
    /// An entry in the context menu of the folder background (nothing selected).
    pub register_background_menu_item: unsafe extern "C" fn(host: *mut c_void, item: *const FmMenuEntry) -> FmStatus,
    /// An entry in the context menu of drives; see [`FmDriveMenuItem`].
    pub register_drive_menu_item: unsafe extern "C" fn(host: *mut c_void, item: *const FmDriveMenuItem) -> FmStatus,
    /// An entry in the context menu of navigation pane entries that are neither drives nor the plugin's nodes.
    pub register_sidebar_menu_item: unsafe extern "C" fn(host: *mut c_void, item: *const FmMenuEntry) -> FmStatus,
    /// An entry in the context menu of the plugin's own nodes; see [`FmNodeMenuItem`].
    pub register_node_menu_item: unsafe extern "C" fn(host: *mut c_void, item: *const FmNodeMenuItem) -> FmStatus,
    // ---- Providers and icons (API 0.9, [`ui`], [`file`]): each kind of provider registers with what it needs ----
    /// A provider of the icons of file types, asked with [`FmPluginApi::icon`].
    pub register_icon_provider: unsafe extern "C" fn(host: *mut c_void, provider: *const FmFileTypes) -> FmStatus,
    /// A provider of thumbnails, asked with [`FmPluginApi::thumbnail`].
    pub register_thumbnail_provider: unsafe extern "C" fn(host: *mut c_void, provider: *const FmFileTypes) -> FmStatus,
    /// A provider of previews, asked with [`FmPluginApi::preview`]; see [`FmPreviewProvider`].
    pub register_preview_provider:
        unsafe extern "C" fn(host: *mut c_void, provider: *const FmPreviewProvider) -> FmStatus,
    /// A provider of a Properties section, asked with [`FmPluginApi::properties`]; see [`FmPropertiesProvider`].
    pub register_properties_provider:
        unsafe extern "C" fn(host: *mut c_void, provider: *const FmPropertiesProvider) -> FmStatus,
    /// A provider of what a file's own tab shows, asked with [`FmPluginApi::viewer`] and [`FmPluginApi::save`].
    pub register_viewer_provider: unsafe extern "C" fn(host: *mut c_void, provider: *const FmFileTypes) -> FmStatus,
    /// The drives of the kinds `drive_kinds` (`DRIVE_*` flags) are shown with the registered icon `icon` in the
    /// navigation pane and This PC; 0: the icon stands for no drives any more. When several icons name a kind, the
    /// first one registered wins. `NOT_FOUND`: no such icon.
    pub set_drive_icon: unsafe extern "C" fn(host: *mut c_void, icon: FmStr, drive_kinds: u32) -> FmStatus,
    // ---- Navigation pane (API 0.9, [`places`]) ----
    /// A section of the navigation pane that shows the children of one of the plugin's nodes; see
    /// [`FmNodeSection`].
    pub register_node_section: unsafe extern "C" fn(host: *mut c_void, section: *const FmNodeSection) -> FmStatus,
    // ---- Menus and levels (API 0.9, [`level`]) ----
    /// A menu of the plugin's own: a submenu or a button's drop-down; see [`FmMenu`]. Its parent must be registered
    /// (`NOT_FOUND`); a parent that would make a loop or nest deeper than [`MENU_DEPTH_MAX`] is
    /// `INVALID_ARGUMENT`.
    pub register_menu: unsafe extern "C" fn(host: *mut c_void, menu: *const FmMenu) -> FmStatus,
    /// An entry of the drop-down of a button: `parent` names the button's menu or one nested in it.
    pub register_dropdown_item: unsafe extern "C" fn(host: *mut c_void, item: *const FmMenuEntry) -> FmStatus,
    // ---- Surfaces (API 0.9, [`surface`]): `surface` and `control` are ids of the plugin's; `NOT_FOUND`: no such
    // surface or control ----
    /// Something the plugin shows itself: a view, a page of the preview pane or a pane of the navigation pane; see
    /// [`FmSurface`]. Registering an id again replaces it. `NOT_FOUND`: its icon, node's root or profile is not
    /// registered; `INVALID_ARGUMENT`: a place, content, target or control this version does not know.
    pub register_surface: unsafe extern "C" fn(host: *mut c_void, surface: *const FmSurface) -> FmStatus,
    /// Sets the value of a control of a widget surface in every window that shows it (no
    /// [`EVENT_SURFACE_CHANGED`] follows). `INVALID_ARGUMENT`: a value the control cannot take (a drop-down's
    /// value it does not offer).
    pub surface_set_value:
        unsafe extern "C" fn(host: *mut c_void, surface: FmStr, control: FmStr, value: FmStr) -> FmStatus,
    /// Turns a control of a widget surface on (`enabled` 1) or off (0): shown but not changeable.
    pub surface_set_enabled:
        unsafe extern "C" fn(host: *mut c_void, surface: FmStr, control: FmStr, enabled: u32) -> FmStatus,
    /// Shows `text` below a control of a widget surface as its error (empty: clears it); the buttons are off while
    /// a control has an error.
    pub surface_set_error:
        unsafe extern "C" fn(host: *mut c_void, surface: FmStr, control: FmStr, text: FmStr) -> FmStatus,
    // ---- Canvases (API 0.9, [`canvas`]): `surface` is a canvas surface of the plugin's (`NOT_FOUND`: none);
    // `window` the id of a window ([`FmWindowInfo::id`]) or empty for every window that shows it ----
    /// What the canvas shows from now on: in `window`, or in every window (empty; replaces what was shown in
    /// each). `INVALID_ARGUMENT`: a kind, color, count or value the list cannot have, more than
    /// [`CANVAS_ITEMS_MAX`] items or [`CANVAS_POINTS_MAX`] points; `NOT_FOUND`: an icon that is not registered.
    pub canvas_present:
        unsafe extern "C" fn(host: *mut c_void, surface: FmStr, window: FmStr, list: *const FmDisplayList) -> FmStatus,
    /// Moves and scales the items of the transform `transform` ([`FmCanvasTransform::id`]) of the shown list,
    /// without a new list: pan and zoom. A new list brings its own values again. `INVALID_ARGUMENT`: `scale` not
    /// above 0 or a value that is no number.
    pub canvas_transform: unsafe extern "C" fn(
        host: *mut c_void,
        surface: FmStr,
        window: FmStr,
        transform: FmStr,
        dx: f32,
        dy: f32,
        scale: f32,
    ) -> FmStatus,
    /// Hands over the image `image` of the canvas (every window), replacing one of the same id – the lists that
    /// show it are painted again; null `data`: removes it. `INVALID_ARGUMENT`: a size of 0 or above
    /// [`IMAGE_MAX_SIZE`], or more than [`CANVAS_IMAGES_MAX`] images.
    pub canvas_image:
        unsafe extern "C" fn(host: *mut c_void, surface: FmStr, image: FmStr, data: *const FmImage) -> FmStatus,
}

/// A file operation of API 0.9 ([`ops`]): what it works on, the options every operation takes (null: the
/// defaults – ask about conflicts, select nothing, the window the user works in) and where the number of its job
/// goes (may be null).
pub type FmOperationFn<T> = unsafe extern "C" fn(
    host: *mut c_void,
    operation: *const T,
    options: *const FmOperationOptions,
    job: *mut u64,
) -> FmStatus;
