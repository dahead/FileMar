# Plugins

filemar plugins are native libraries (`.dll` on Windows, `.so` on Linux) with a C ABI. They run in a separate
process, `filemar-plugin-host`, never inside filemar: a crashing plugin takes down only the host, filemar
restarts it, disables the plugin that caused it and loads the others again. A plugin that stops responding is
shown to the user, who waits or turns it off. Plugins run with the user's full rights.

Status: in development. API version **0.9**; the host also runs plugins built for an older minor of the same
major down to `API_MINOR_MIN` (today 0.8) without a rebuild. Done: the ABI, the Rust SDK, the host
process and filemar's supervisor of it, and filemar's side: plugin commands in the command palette, Tools → Plugins,
shortcuts and the context menus, the message when a plugin is turned off, shipping the host, Settings → Plugins
(install, remove, on / off, log, updates). API 0.2: status messages, folder events, list columns, item marks with
per-folder data, icons for drive kinds, context menu entries for drive kinds. API 0.3: buttons in the command bar and
toolbars of their own, menu bar entries, status bar items, icons and overlays of items, icon / thumbnail / preview /
Properties providers, a settings page per plugin, dialogs, information (lists, windows and tabs, theme, clipboard),
actions (navigate, select, refresh, open, clipboard, file operations through filemar's engine, notifications,
progress with Cancel), events (selection, tab, theme, language, start, exit), translations, filemar's version. API 0.4:
sorting, grouping and quick filters by a plugin's column, several marks per item, navigation pane sections with entries,
virtual folders, context menu entries for the plugin's own navigation pane entries, the plugin's id. API 0.5: any
window, tab or list can be addressed; full paths, groups and selections of every list, filemar's commands and the
trash; selecting by paths or patterns; every file operation of filemar's engine (conflict policies, progress, cancel,
undo and redo); tab and window actions; running commands, searching, Properties, Open with, terminals, favorites and
the preview; progress in the status bar, per-item cell texts, tinted rows and editable virtual folders. API 0.6
collects the changes of the code review of 2026-11-12 (table below). API 0.7: a file's own tab, opened from the
address bar and filled by a viewer provider (text the user may edit and save, or a read-only document). API 0.8:
`navigate` to such a file opens its tab, so a plugin can offer it in the context menu. API 0.9: an interface instead
of a file list – nodes of the plugin's own in filemar's lists, views, panes and canvases the plugin shows itself,
and one call, one struct and one answer per purpose for everything else. filemar's own plugins Git, Blu-ray, File
tags and the Duplicate finder (below) are done; they still use API 0.8.

| Version | Adds |
|---|---|
| 0.1 | commands, context menu entries, log, storage folder, language |
| 0.2 | `show_status`, `subscribe` + `FmPluginApi::event` (folder events), `register_column`, `register_mark`, `set_folder_data` / `clear_folder_data`, `register_icon` (drive icons), `FmMenuItem::drive_kinds` |
| 0.3 | `register_button` / `register_toolbar`, `register_menu_bar_item`, `register_status_item` / `set_status_item`, `FmMark::icon` / `overlay`, `register_provider` + `FmPluginApi::provide`, `register_setting` / `get_setting` / `set_setting`, `show_dialog`, `get_list` / `get_windows` / `get_theme` / `get_clipboard`, `set_clipboard`, `navigate`, `select`, `refresh`, `open`, `file_operation`, `notify`, `progress_*`, `translate`, `app_version`; events `EVENT_SELECTION`, `EVENT_TAB`, `EVENT_THEME`, `EVENT_LANGUAGE`, `EVENT_APP` and the answers `EVENT_DIALOG`, `EVENT_OPERATION`, `EVENT_PROGRESS`, `EVENT_SETTING` |
| 0.4 | `FmColumn::flags` (`COLUMN_SORT`, `COLUMN_GROUP`, `COLUMN_FILTER`), several marks per item in `FmFolderData`, `register_sidebar_section` / `set_sidebar_entries`, `register_virtual_folder` + `PROVIDER_FOLDER` / `DATA_ITEMS` (`FmProvideRequest::argument`, `FmProvided::items`), `MENU_OWN_ENTRIES`, `plugin_id` |
| 0.5 | `FmListRef` (`PANE_*`) for `get_list`, `select` and the tab calls; `FmItem::path` / `group`; `get_selection` / `get_selections`, `get_commands`, `get_trash`; `FmSelect` (`SELECT_*` modes and items, `folder`, `focus`); `FmFileOperation` with every `OP_*`, `CONFLICT_*`, `OPF_SELECT`, `ARCHIVE_*` and `FmAttributes`; `cancel_operation`, `undo`, `redo`, `EVENT_OPERATION_PROGRESS`; `tab_action` (`TAB_*`), `window_action` (`WINDOW_*`); `run_command`, `start_search`, `show_properties`, `open_with`, `open_terminal`, `terminal_send`, `set_favorite`, `show_preview`; `PROGRESS_STATUS_BAR`; `FmFolderData` cells; `MARK_TINT_ROW`; `FmVirtualFolder` `VIRTUAL_EDITABLE`, sort, group by and view; `FmProvideRequest::reason` (`PROVIDE_FIRST` / `PROVIDE_REFRESH`), `FmProvided::selected`; `EVENT_SELECTION` for every list (tab, pane, focused item); `FmTabInfo` pinned, group id, view, kind |
| 0.6 | array elements start with `size` and are walked by it (`elements`); `FmItem::bytes`, `FmTrashItem::bytes` (were `size`); `FmSidebarEntry::color_dark`; `FOLDER_CHANGED` names the changed items in `paths`; `EVENT_SELECTION` carries the count in `value` and paths only up to `EVENT_PATHS_MAX`; the last of several dialog buttons is the cancel button; `translate` keeps only translations (an untranslated text comes back as the argument itself); calls after `shutdown` do nothing |
| 0.7 | `PROVIDER_VIEWER` (a file's own tab), `DATA_TEXT` with `TEXT_EDITABLE` and `TEXT_MAX_BYTES` (`FmProvided::text`, `flags`), `PROVIDE_SAVE` with `FmProvideRequest::text` and the answers `DATA_SAVED` / `DATA_ERROR`; `TAB_KIND_FILE` |
| 0.8 | `navigate` (`NAV_CURRENT`, `NAV_NEW_TAB`) with the path of a file that a running viewer provider shows opens the file's own tab, or activates the tab already showing it |
| 0.9 | nodes: `register_node_type`, `register_field`, `register_profile`, `register_root`, `node_path` / `node_address`, `nodes_changed`, `description_changed`, `get_held_nodes`, `get_node_list`, `register_node_section`, `register_node_menu_item`; requests about nodes as jobs (`children`, `describe`, `resolve`, `stat`, `read`, `write`) and operations on nodes (`activate`, `search`, `rename`, `delete`, `create`, `transfer`) with the answers `answer_nodes`, `answer_message`, `answer_description`, `answer_address`, `answer_bytes`, `answer_done`, `answer_error`; requests about files as jobs (`icon`, `thumbnail`, `preview`, `properties`, `viewer`, `save`) with `answer_image`, `answer_document`, `answer_rows`, `answer_text` and one registration per kind of provider (`register_icon_provider` …); `read` (any file, real or a node), `beat`; jobs (`job_start`, `job_progress`, `job_end`, `job_cancel`, `EVENT_JOB_*`); one function per file operation (`op_copy` … `op_set_attributes`); `show_form` with `FmControl`s, `dialog_field_error`, `dialog_state`, `define_setting`, `secret_set` / `secret_get` / `secret_delete`; one call per tab and list action (`tab_activate` … `list_set_filter`) and per way of selecting (`select_items` … `select_invert`); folder data in three parts (`set_item_marks`, `set_item_values`, `set_folder_status`); one registration per context menu place (`register_file_menu_item` …), `register_menu`, `register_dropdown_item`, `FmButton::menu`, `set_drive_icon`; icons with several images (`FmIcon::dark`); `on_event` with one struct per event; level profiles (`FmProfile::commands`, `FmTakeover`, the plugin's items per level); surfaces (`register_surface`, `surface_set_value` / `_enabled` / `_error`, `EVENT_SURFACE_*`) and canvases (`canvas_present`, `canvas_transform`, `canvas_image`, `EVENT_CANVAS_*`); `process = "own"` in `plugin.toml` |

## Crates

| Crate | What |
|---|---|
| `filemar-plugin-api` | The public API: `abi` (the C ABI, `#[repr(C)]`) and a safe Rust SDK (`Plugin`, `Host`, `export_plugin!`). No dependencies; every plugin links it. |
| `filemar-plugin-host` | The host binary (`runtime`: loads libraries with `libloading`, one thread per plugin, implements `FmHostApi`; `host_api` with the plugin's registry, translations, queries and actions; `provide` copies providers' answers), filemar's side (`client`: `PluginHost`, supervisor, blame, `ProviderClient` and `Replier` for other threads), `manifest` and the internal IPC `protocol` (`data`: what the messages carry). |

## In filemar

What filemar does with a plugin and its contributions, by the API version that brought them. The calls that 0.9
replaces keep serving plugins built for 0.8 as described here; a plugin of 0.9 uses their successors.

- **Folders:** `<config>/plugins/<folder>/` holds an installed plugin, `<config>/plugin-data/<id>/` its data
  (`<config>` is filemar's config folder, `FILEMAR_CONFIG_DIR`). filemar's own plugins come with the program, in
  the program's plugin folder (`<prefix>/lib/filemar/plugins` when the program is in a `bin` folder, else `plugins`
  next to it; `plugins/bundled.rs`): installers and the self-update replace them with the program, so they always
  fit its API. They are off until the user turns them on (setting `plugins_on`) or the setup turned them all on
  (`setup.toml` in that folder with `enabled = true`: `install.sh --enable-plugins`, `install.ps1
  -EnablePlugins`); `plugins_off` wins over both. A copy of one in the user's folder (a plugin update, or added by
  the user) is used instead when it can run here and is at least as new; it runs unless turned off, like every
  plugin there. A plugin update of a plugin that comes with filemar goes into the user's folder (and stays off if
  that plugin was off). Both folders are read once at start, on a worker thread. The host process (`filemar-plugin-host`, next to the `filemar` program) starts only while at
  least one plugin should run; the self-test (`FILEMAR_BENCH`) starts plugins only for its group `plugins` (the
  fault plugin, see Tests).
- **Commands** get filemar's id `plugin.<plugin id>.<command id>`. They show in the command palette (Ctrl+P and
  Ctrl+Shift+P, `<plugin name> › <title>`) and in Tools → Plugins (a submenu per plugin when there are several).
  A plugin's default shortcut counts only where no built-in command, no shortcut the user set and no plugin loaded
  earlier has the keys; the user's shortcut for the id in the settings (`shortcuts`, GPUI notation) wins.
- **Context menu entries** appear in a group of their own above Properties: `FILES` / `FOLDERS` when every
  selected item is such an item (files also need one of the item's `extensions`, if it names any), `BACKGROUND`
  in the free space of a list, `DRIVES` for drives in This PC and the navigation pane (with `drive_kinds` only
  for those kinds: fixed, removable, optical, network; several drives in This PC must all be of one such kind),
  `SIDEBAR` for the other navigation pane entries (not for virtual folders such as the trash). Linux reports a
  mounted disc (`udf` / `iso9660` or `/dev/sr*` below `/media` or `/run/media`) as an optical drive.
- **Invocation:** from the list, `folder` is the list's folder, `selection` the selected items and `focused` the
  current item; from the navigation pane, `selection` is the entry and `folder` its parent. Commands never run
  on the UI thread; filemar only waits for the answer (`CallDone`).
- **Folder events and data (0.2):** a plugin that subscribed to `EVENT_FOLDER` gets an event when a list shows a
  folder (`FOLDER_SHOWN`), the user refreshes it (`FOLDER_REFRESHED`) or the watcher sees items change
  (`FOLDER_CHANGED`) – real folders only, not virtual folders, archives or search results; right after
  subscribing it gets the folders shown at that moment. filemar collects these events per folder in one place
  (`plugins/folder_events.rs`): however many lists show a folder, each event comes once; a folder that keeps
  changing (a download, a build) comes at most every 2 s (`CHANGE_INTERVAL`) – the changes within the interval as one
  `FOLDER_CHANGED` at its end. `FOLDER_SHOWN` and `FOLDER_REFRESHED` come at once. A `FOLDER_CHANGED` names the
  items that changed in `paths` (0.6: names, not paths; a renamed item under both names; within an interval every
  name once), so a plugin can read just those; it is empty when the names are not known or more than
  `EVENT_PATHS_MAX` (10,000) changed – then the plugin reads the whole folder. It answers whenever it is ready with `set_folder_data`
  for the whole folder: a mark id per item name and a status bar text. filemar keeps that data (256 folders, the
  least recently set go first), shares it with the lists showing the folder and paints from it; nothing is asked
  per row. A mark shows its `text` in its column (in its color, its `label` as tooltip) and, with
  `MARK_COLOR_NAME`, colors the item's name in every view (the first plugin that colors a name wins). Status bar
  texts follow the list's own (`·` separated). Events count as calls: a plugin that stays in `event` without a
  sign of life is shown to the user as not responding.
- **Columns (0.2)** of a plugin show in the details view in the folders it has data for (even without marks),
  after the built-in columns. The column menu (right click on the header) lists them below the built-in ones
  (hide / show: setting `hidden_plugin_columns`); dragging one puts it after the built-in column left of it
  (`plugin_column_after`); widths are kept like the built-in ones (`column_widths`, key
  `plugin.<plugin id>.<column id>`). Sorting, grouping and filtering by them came with 0.4 (below).
- **Drive icons (0.2):** an icon registered with `drive_kinds` replaces the folder icon of those drives in the
  navigation pane and in This PC (straight RGBA up to 256 × 256, scaled down; the first plugin icon for a kind
  wins).
- **Messages:** `show_status` puts a short text into the status bar of the most recently used window (as an error
  for `LOG_ERROR` / `LOG_WARN`); a failed command shows "“<title>” failed: <the error it logged>" in the status bar of the window
  it ran in; a plugin that did not start shows why in the status bar. A plugin that crashed the host, or that
  did not respond and that the user gave up on, is turned off (settings `plugins_off`: `Crashed` / `Hung`; `User`
  for plugins the user turned off) and stays off across restarts; after a crash a dialog names it and offers
  "Turn it on again". The log of each plugin (its last 200 lines)
  is kept in memory for Settings → Plugins; errors and warnings also go to stderr.
- **Settings → Plugins** lists every installed plugin with an on / off check box (off: `plugins_off` = `User`),
  version and state (running, off, turned off after a crash or hang, not compatible, did not start, damaged
  manifest); its details show description, author, web site, folders, its commands with their shortcuts, the
  update state and its log (newest line first). "Add plugin …" opens the system's file dialog for a package (a ZIP)
  or a `plugin.toml`; the file is unpacked into a staging folder and checked (manifest, compatible, library
  present), then a card shows name, version, author, web site and the warning that a plugin runs with the user's
  rights, with "Install" (or "Replace version x" for an installed id). "Remove" moves the plugin's folder to the
  trash (its data folder stays). A plugin that comes with filemar has no "Remove" (its details say "Comes with
  filemar."); a newer copy of one in the user's folder has "Remove update", which brings back the one that comes
  with filemar. The keyboard shortcuts page lists the plugin commands in a section of their own.
- **Changing files while filemar runs** (`plugins/manage.rs`): a loaded library cannot be replaced (Windows locks
  it; on Linux a Rust library stays mapped after `dlclose`, and loading the same path again would give the old
  code), so installing, replacing and removing first stop the host: filemar sends an empty plugin list, the
  supervisor ends the host process and answers `HostEvent::Idle`, a worker swaps the folders (old one renamed
  aside, new one renamed in, old one deleted; undone if the rename fails) and scans the plugin folder again, and
  the host starts with the new set. Unfinished installs live in dot folders (`.staging-*`, `.old-*`,
  `.download-*`) that the scan skips and the next start removes.

- **Buttons and toolbars (0.3):** a button runs one of the plugin's commands; without a toolbar it sits in the
  command bar after filemar's own buttons (and the custom commands), with a toolbar in that toolbar. The plugins'
  toolbars share one row below the command bar (a divider between them, the toolbar's title as tooltip); View →
  Toolbars (menu bar and the command bar's View ▾) shows and hides each (setting `hidden_plugin_toolbars`, key
  `plugin.<plugin id>.<toolbar id>`). A button shows its icon (a registered icon) and / or its label; its tooltip is
  the command's title with its shortcut and description.
- **Menu bar (0.3):** `register_menu_bar_item` puts a command into one of the menu bar's menus (File, Edit, View, Go,
  Tabs, Favorites, Tools, Help), after filemar's entries below a separator. Tools → Plugins still lists every command.
- **Status bar items (0.3)** sit at the right end of every window's status bar, before the file operations' summary:
  icon, text, tooltip; a click runs their command. `set_status_item` changes text and tooltip; like
  `progress_update` it is paced by the host (see Actions).
- **Item icons and overlays (0.3):** a mark can name an icon drawn instead of the item's icon and an overlay drawn
  small at the lower right of the item's icon, in every view; from the folder data like the other mark parts (the
  first plugin that gives one wins).
- **Providers (0.3)** answer `FmPluginApi::provide` for some extensions (or every file; folders with
  `PROVIDE_FOLDERS`); the first provider registered for a type wins, and filemar's own is used when the plugin
  hands over nothing. They run on the plugin's thread like a command (same time limit) and are asked from filemar's
  workers, never the UI thread: icons (`PROVIDER_ICON`, once per extension and size, kept for the session) and
  thumbnails (`PROVIDER_THUMBNAIL`, when the list shows thumbnails) by the icon workers, previews
  (`PROVIDER_PREVIEW`: an image or a styled document – headings, body, monospace, bullets, quotes, code lines with
  spans in text, secondary, accent, code and syntax styles) by the preview workers (pane and quick look), Properties
  sections (`PROVIDER_PROPERTIES`: label / value rows under the provider's title, every plugin's in turn) by the
  dialog's worker. When icon or thumbnail providers come or go, filemar's image cache starts over.
- **A file's own tab (0.7, `PROVIDER_VIEWER`, files only):** when the user enters the path of a file with one of
  the provider's extensions in the address bar, filemar opens a new tab for it (where the setting "Open new tabs"
  says) instead of showing the file's folder, and asks the provider on a worker of the tab: `PROVIDE_FIRST` when
  the tab opens, `PROVIDE_REFRESH` on F5. The answer is a text (`DATA_TEXT`, up to `TEXT_MAX_BYTES`; with
  `TEXT_EDITABLE` the tab's switch "Allow editing" makes it editable, Ctrl+S or Save then sends `PROVIDE_SAVE` with
  the whole text in `FmProvideRequest::text`: the plugin writes the file and answers `DATA_SAVED`, or `DATA_ERROR`
  with the reason in `caption`), a read-only document (`DATA_DOCUMENT`, drawn like a preview) or `DATA_ERROR`. The
  `caption` shows in the tab's bar (e.g. "UTF-8 · Unix (LF)"). filemar hosts the editor and never touches the file
  itself. The tab is saved with the session (`TabState::file_view`), moves to other windows with its unsaved text,
  and asks before it closes with unsaved changes (Save, Don't save, Cancel); closing many tabs at once leaves it
  open. A file's tab does not navigate: a folder chosen there, Up and "Show in folder" open in a new tab. It shows
  no command bar, navigation pane, preview pane or second list – the file gets the whole width. A file that is
  already open in a tab of the window is not opened twice: that tab is shown and reads the file again (not over
  unsaved changes). Without a running viewer for the type the address bar opens the file with its default
  application, like Explorer; a restored tab whose plugin is off says so and loads once the plugin runs. A plugin
  opens a file's tab with `navigate` (0.8, `NAV_CURRENT` / `NAV_NEW_TAB`), e.g. from its own context menu entry
  limited to its extensions.
- **Settings (0.3):** a plugin registers check boxes, text and number fields and drop-downs; with at least one, its
  details in Settings → Plugins have "Settings …", which shows the plugin's own page. filemar stores the values
  (setting `plugin_settings`, only what differs from the default), hands them over when the plugin loads and sends
  `EVENT_SETTING` when the user changes one (a text field when it loses the focus or Enter is pressed; a number out of
  its range is refused with a message). `set_setting` stores a value from the plugin.
- **Dialogs (0.3)** are drawn by filemar in the window the user works in: a message, a question with buttons, a text
  field, a list to pick from. `show_dialog` returns an id at once; the answer comes as `EVENT_DIALOG`. Esc, the
  close button and the cancel button – the last of several buttons of a question, a text field or a list – answer
  as cancelled: button -1, no text, no choice. A plugin acts on the button it means, never on the choice alone. When another dialog is open, the plugin's is answered as cancelled and the status bar says so.
- **Information (0.3):** `get_list` (the active or the second list of the window the user works in: folder, the
  shown items in their order with size, times and attributes, the selection, the focused item), `get_windows` (every
  window with its tabs and groups, the second list's folder, which one is focused) and `get_clipboard` (text, files,
  cut) ask filemar and block the calling thread until it answered (filemar's UI answers
  at once, the clipboard's files are read on a worker). `get_theme` returns the colors the host keeps (filemar sends
  them when the theme changes).
- **Actions (0.3)** run in the window the user works in: `navigate` (current list, new tab, new window, second
  list; an item to select there), `select`, `refresh`, `open` (files with their application, folders in the list),
  `set_clipboard`, `file_operation` (copy, move, trash: filemar's engine with its panel, conflict questions and undo
  in that window; delete: filemar asks the user first; rename: undoable; the result comes as `EVENT_OPERATION` with
  the errors), `notify` (a card at the lower right for 6 s, in the level's color), `progress_start` / `_update` /
  `_end` (a card with a bar that never moves back and, if the plugin allows it, Cancel: `EVENT_PROGRESS` and
  `progress_cancelled`). The host paces `progress_update` per card and `set_status_item` per item
  (`runtime/pace.rs`): the first goes out at once, those within the next 100 ms are merged and the newest goes out
  when they end (an update without text keeps the text before it) – a plugin may call them as often as it likes,
  filemar redraws for them at most ten times a second.
- **Events (0.3):** `EVENT_SELECTION` once a list's selection rests (250 ms) – with the number of selected items in
  `value` and, up to `EVENT_PATHS_MAX` (10,000) items, their paths (0.6; more: none, `get_selection` reads them), `EVENT_TAB` when a window shows
  another tab, `EVENT_THEME` and `EVENT_LANGUAGE` (every plugin's host side is updated; only subscribers are
  called), `EVENT_APP`: `APP_STARTED` right after the plugin subscribed (filemar is running by then), `APP_EXITING`
  when filemar quits – the host then shuts the plugins down (filemar waits up to 3 s).
- **Translations (0.3):** `i18n/<language>.po` next to the library, a gettext catalog (`msgid` English, `msgstr` the
  language's), maps English texts to the language's; for "pt_BR" the host falls back to `pt.po`. Plural and context entries are not used by the API. The host
  translates what the plugin registers (titles, labels, descriptions, tooltips, choices) and sends it again when the
  language changes; `translate` translates any text. A translation lives until `shutdown`; a text without one
  comes back as it is and lives only as long as the argument (0.6), so changing texts do not pile up in the host.

- **Sorting, grouping and quick filters (0.4)** work on a column's marks (`FmColumn::flags`), from the folder data –
  nothing is asked per row. `COLUMN_SORT`: "Sort by <title>" in the command bar's Sort ▾ and View → Sort by (shown in
  folders where the plugin has data, and while the list is sorted by it), and a click on the column's header sorts
  (again: the other direction). The value is the item's mark texts in the column joined with ", ", compared in natural
  order, case-insensitively; items without a mark come last in both directions; folders stay first. The sort belongs
  to the tab like the built-in one (session: `sort_plugin`); a built-in sort key ends it. `COLUMN_GROUP`: "Group by
  <title>" in View → Group by (setting `group_by_plugin`, details view only like the built-in groups): one group per
  mark – the item's first mark in the column – named by its label (else its text), in natural order, then
  "Unspecified" for items without one. `COLUMN_FILTER`: a chip named by the column's title after the built-in quick
  filter chips (in folders where the plugin has data); its menu lists the column's marks the shown items have, with
  their counts and colors, and picking one shows only the items with that mark ("Tags: Red"); reset with the other
  chips when the folder changes.
- **Several marks per item (0.4):** a name listed several times in `FmFolderData` gets every mark listed for it, in
  that order (a repeated mark once). The column shows their texts one after the other in their colors (", " between
  them; the labels as tooltip); the name color, icon and overlay come from the first mark that has one.
- **Navigation pane sections (0.4):** `register_sidebar_section` adds a section; `set_sidebar_entries` sets its
  entries at any time (none: the section is not shown). The plugins' sections follow filemar's own as one block
  ("Plugins" in Settings → Pinned's section list and in "Move up" / "Move down": the block moves as a whole); each
  has its own header that collapses with a click and whose menu hides it (setting `hidden_plugin_sections`, key
  `plugin.<plugin id>.<section id>`; Sections ▸ lists every plugin section to show it again). An entry shows its icon
  (a registered icon), else a dot in its color (`color_dark` in a dark theme, 0.6), else a folder icon; its tooltip, else its path. A click shows its path
  (a folder or a virtual folder), a middle click in a new tab; its context menu has Open, Open in new tab / window and
  the plugin's menu items for `MENU_OWN_ENTRIES` (invoked with the entry's path as the selection; a real folder also
  gets the folder entries and other plugins' `MENU_SIDEBAR` items).
- **Virtual folders (0.4):** `register_virtual_folder` names a folder `::Plugin:<plugin id>/<folder id>`, optionally
  followed by `/` and an argument of the plugin's choice (`::Plugin:tags/tag/Red`; `Host::virtual_path` builds it).
  Showing or refreshing it asks the plugin on the list's worker (`FmPluginApi::provide`, kind `PROVIDER_FOLDER`,
  `provider` = the folder's id, `path` = the whole path, `argument`); it answers with `DATA_ITEMS`: the items' full
  paths and a status bar text (an empty list for an empty folder – no answer means an error message in the list).
  filemar reads the items' metadata itself and leaves out paths that do not exist; the items keep their real paths,
  so opening, Quick look, Copy, Copy path, the Properties, "Open file location" (the item's folder with it selected)
  and plugin commands work on the real files. Nothing can be created, pasted, renamed, deleted or dropped in a
  virtual folder (like the trash), unless the plugin made it editable (0.5, below). The tab and window title show the argument's last part (else the folder's
  title), the address bar "<title> › <argument>", tab and address bar use the folder's icon; `VIRTUAL_FOLDER_COLUMN`
  adds the "Folder" column. Folder data for a virtual folder names its items by their full paths. A virtual folder
  is not cached (it is read each time it is shown) and gets no folder events; the plugin refreshes it with
  `refresh(<its path>)` – a path without an argument refreshes it with every argument, in every window. While the
  plugin does not run, the list says so; when it registers the folder, lists showing one of its virtual folders read
  it again.

- **Addressing (0.5):** calls that act on a list, a tab or a window take an `FmListRef` (SDK `ListRef`): a window id
  (`get_windows`; empty: the window the user works in, or the window of the tab), a tab id (0: the window's active
  tab) and a pane – `PANE_ACTIVE` (the list with the focus; for a tab that is not active, that tab's own list),
  `PANE_TAB` (the tab's own list), `PANE_SECOND` (the window's second list, reported with its window's active tab).
  Tab ids are unique in the process and never 0. A tab whose list does not exist yet (restored, never shown) or a
  terminal tab has no items and no selection; changing its list answers `NOT_FOUND`.
- **Blocking calls (0.5):** the information queries, `select`, `cancel_operation`, `undo`, `redo`, `tab_action`,
  `window_action`, `run_command`, `terminal_send` and `set_favorite` wait for filemar's answer, however long it
  takes, and return a real status: `NOT_FOUND` for a window, tab, list, group, column or command
  that does not exist, `UNSUPPORTED` for what this filemar or platform cannot do, `INVALID_ARGUMENT` for what the
  host refuses without asking filemar, `FAILED` otherwise (also while a dialog or overlay is open, for `run_command`).
  Calling them from `invoke` blocks the plugin's thread, which is allowed.
- **Information (0.5):** `get_list` items carry their full real `path` (also in search results, the trash and
  virtual folders) and, while the view is grouped, their `group`. `get_selection` (one list) and `get_selections`
  (every tab's list and every second list: window, tab, pane, folder, full paths in the shown order, the focused item,
  which list is active) read selections; `get_windows`' tabs say whether they are pinned, their group id (stable
  while the group exists), view and kind (folder, terminal, virtual). `get_commands` lists filemar's commands as the
  command palette does (id, title, shortcut, enabled in the window the user works in); `get_trash` the trash (an
  opaque id, original path, deletion time, size, folder or not; read on a worker). A list or selection is handed
  over only up to 32 MB of names, paths and group names (`MAX_REPLY_TEXT`, about 200,000 items with long paths;
  `get_selections` counts every list together): beyond that the call fails with `FAILED` and the plugin's log says
  why, and `EVENT_SELECTION` is not sent for that selection (the log says so too; with more than `EVENT_PATHS_MAX`
  selected items it is sent without paths).
- **Selecting (0.5):** `select` replaces, adds to, removes from or toggles the selection of any list with items given
  by full path (names are not accepted: they are ambiguous in virtual folders), all items, none, the inverse or name
  patterns (`*.jpg;*.png`), and can focus an item. With `folder` set it answers `NOT_FOUND` unless the list shows
  that folder. While the list loads (right after `navigate`, say) the answer waits for the load, so a plugin can
  navigate and select without polling. The answer says how many items matched.
  Search results are not waited for. Matching in a real folder compares only names below it, without allocating per
  item, so selecting 100,000 paths is fast. `EVENT_SELECTION` now comes for every list (tab, pane, the focused item).
- **File operations (0.5):** `file_operation` runs every kind of filemar's engine like the user's own operations
  (a card at the bottom of the file list) in the window `list` names, on that window's undo stack: copy, move,
  copy to a new name (`OP_COPY_AS`, also a duplicate in the same folder), trash, delete, rename one item or many in
  any folders (one undo step), compress
  (zip, tar, tar.gz, tar.xz, tar.zst; level 0–9 – tar.zst stores at 0 and is zstd's "fastest" above), extract (every
  format filemar reads), new folder / file at a full path, links (`OP_LINK`: shell links where the platform has them,
  else symbolic links) and symbolic links, restore from the trash (ids from `get_trash`), empty the trash, set
  attributes and times (`FmAttributes`; on Linux hidden and the creation time fail per item). Conflicts follow
  `conflict`: ask (filemar's dialog), skip, replace or keep both. `OPF_SELECT` selects the results in `list` when
  done (otherwise a plugin's operation never moves the user's selection). Permanent deletion and emptying the trash
  always ask the user first; Cancel ends them `RESULT_CANCELLED`. Subscribers of `EVENT_OPERATION_PROGRESS` get the
  progress (fraction, bytes, current item; at most 4 per second per operation); `EVENT_OPERATION` with the result
  and errors always comes. `cancel_operation` cancels one of the plugin's operations. `undo` / `redo` act on a
  window's undo stack like Ctrl+Z / Ctrl+Y (`NOT_FOUND` when there is nothing to revert or a revert runs). After every
  operation, lists showing the trash and plugin folders with an item below a changed folder are read again.
- **Tabs and windows (0.5):** `tab_action` activates, closes, pins and unpins a tab, moves it into a group, makes a
  new group (returns its id), ungroups it, renames its group, and sets its list's view, sort (a built-in column or
  `plugin:<column id>` of the calling plugin), grouping (kept by that list whatever the grouping setting says, until
  the user picks another) or quick filter. `window_action` focuses or closes a window (closing the last one behaves
  like its close button).
- **General (0.5):** `run_command` runs any of filemar's commands by id in a window (`UNSUPPORTED` while it is
  disabled); `start_search` searches a list (navigating first if `folder` differs) in the folder, subfolders or
  contents; `show_properties`, `open_with` (filemar's dialog), `open_terminal` (a terminal tab, the shell panel or the
  system's terminal; empty folder: the focused list's), `terminal_send` (text to the active shell of a tab),
  `set_favorite` (favorite folder, favorite file or pinned entry, on or off; through Settings → Places, so system pins
  follow) and `show_preview` (pins a path in quick look or the preview pane until the user moves on). Properties and
  Open with are not shown while another dialog is open; the status bar says so.
- **Status bar progress (0.5):** `progress_start` with `PROGRESS_STATUS_BAR` shows the progress in every window's
  status bar instead of a card: "title – text" with a slim bar and a ✕ when cancellable; several show "{} tasks" with
  one bar over their mean and a tooltip listing them.
- **Cell texts and tinted rows (0.5):** `FmFolderData` can give an item a text in one of the plugin's columns (name,
  column, text) instead of registering one mark per value; it is drawn instead of the marks, and sorting, groups
  (named by it, in natural order; a cell and a mark with the same label share a group) and the quick filter chip use
  it. A mark with `MARK_TINT_ROW` tints the item's row with its color in every view (the selection replaces it).
- **Editable virtual folders (0.5):** with `VIRTUAL_EDITABLE`, delete, rename, cut, copy and drag act on the items'
  real paths; New, Paste, drops, links, Compress and the like stay off in every virtual folder. An inline rename keeps
  the item in place. `FmProvideRequest::reason` is `PROVIDE_FIRST` the first time a list shows the folder, else
  `PROVIDE_REFRESH`; `FmProvided::selected` replaces the selection after loading (usually sent for `PROVIDE_FIRST`
  only); a refresh keeps the user's selection minus what is gone. The folder's default sort, grouping and view apply
  when it is first shown.

## Nodes (API 0.9)

A plugin of API 0.9 shows anything it thinks of in filemar's lists – SFTP folders, SQL tables, commits, a box of
tools – as **nodes**. The general part of the API presumes no files: no size, dates, extension or file / folder /
link is built in. What files have is one set of definitions like any plugin's, which the SDK ships ready to register
(`files`). Nothing in filemar touches the disk with the path of a node; local folders keep every performance target.

### Node types, fields, nodes, profiles and roots

- A **node type** (`register_node_type`, `FmNodeType`, SDK `NodeType`) says what a node is (`table`, `commit`,
  `share`): its label (the Type column, Properties, "New"), its icon (empty: a folder for a container, else the icon
  of the extension of the node's label), an overlay drawn small over its nodes' icons (one of the plugin's icons or
  filemar's link arrow `ICON_LINK`), whether it is a **container** (entering one shows its children), its **role**
  and its **capabilities**. The role says which of filemar's own items its nodes behave like: `ROLE_OWN` – the
  plugin's matter (Enter activates them where the type allows it, else nothing) –, `ROLE_FILE` – treated like a real
  file (Enter, the context menu, Open with, drags into other programs) – or `ROLE_FOLDER` – entered and copied out
  like a real folder. The capabilities say what filemar may ask of the type's nodes: `CAN_READ`, `CAN_WRITE` and
  `CAN_SEEK` (what they hold, below), `CAN_ACTIVATE`, `CAN_RENAME`, `CAN_DELETE`, `CAN_COPY`, `CAN_MOVE`, and for a
  container `CAN_SEARCH`, `HAS_TRASH` and the node types the user can create in it (`creates`, at most 32, listed by
  "New" in this order). A command whose capability a selected node's type lacks is off.
- A **field** (`register_field`, `FmField`, `Field`) is one kind of value nodes carry: its title, a description, the
  width and alignment of its column, `FIELD_SORT` (the sort menus; a click on the header sorts), `FIELD_GROUP` (View →
  Group by: a group per distinct value) and `FIELD_FILTER` (a quick filter chip listing the values the shown nodes
  have), and its kind, by which filemar formats and compares the values: `FIELD_TEXT` (natural order),
  `FIELD_NUMBER` (digit grouping), `FIELD_SIZE` (bytes, shown like a file's size), `FIELD_TIME` (seconds since the
  Unix epoch, shown like a file's date), `FIELD_PATH` (the full path of a real file or folder the node stands for:
  opening, copying and Properties act on it), `FIELD_LENGTH` (the bytes the node holds: a conflict compares it, a
  copy counts its progress and resumes by it), `FIELD_CHANGED` and `FIELD_CREATED` (times that a copy carries over).
- A **node** (`FmNode`, `Node`) has an id, a label (empty: the id), a node type and values – one per field of the
  profile of its container, in that order (`Value::None` for none). `hidden` shows it only with "Hidden items",
  `has_children` lets it expand in the navigation pane's tree. A node whose value of a path field names a real file
  is that file to filemar (size, times and operations from the disk; Delete, Rename and Cut only where its type has
  `CAN_DELETE`, `CAN_RENAME` and `CAN_MOVE`, carried out by filemar on the file; its marks are set by the file's full
  path); any other node has no size or date of its own.
- A **profile** (`register_profile`, `FmProfile`, `Profile`) says how the children of a container are shown: the
  fields shown as columns, the Type column (`type_column`) and the Location column (`location_column`, for nodes
  that lie deeper – search matches), the sort of the first show (a field or `SORT_BY_LABEL`, `descending`), the
  grouping (`group_by`) and the view; `counts` (`PROFILE_COUNTS`) lets the status bar count the nodes. It also says
  what filemar offers around the level and which surfaces show there. Registering an id again
  replaces it, and lists showing children with it follow.
- A **root** (`register_root`, `FmRoot`, `Root`) is where a hierarchy of nodes starts: its title (address bar, tab,
  window title), its icon, its **scheme** (the start of its addresses in the address bar, `memdb://users`; owned by
  the first plugin that registers it), the separator that joins the ids in the address bar (`/`, `.`), the node
  type of the root itself (a container) and the profile of every container that names none. With `cache`
  (`ROOT_CACHE`) filemar keeps the children of visited containers (below).

Every registration may come at any time, from any thread; a profile's fields, a root's node type and profile must be
registered first. Their ids share the plugin's one id space with its other contributions.

### Addresses, paths and stable ids

A node is named by its **address**: its root and its chain – the ids of the containers on the way down and its own
id last, each any string (SDK `Address`: `root`, `chain`, `child`, `parent`, `id`). filemar keeps an address as a
path string of its own – in the history, tabs, the session, selections, invocations, events and favorites –:
`node_path` makes it from an address, `node_address` reads it back (none for a real path). Never build or parse
it yourself. Every call that takes a path takes the path of a node too: `navigate`, `open`, `refresh`,
`select_items`, `nodes_changed`, `description_changed`, the folder data calls, Copy path, `show_properties`,
`show_preview`, `set_favorite` and `open_with` (a node of a file's role).

**Node ids must stay stable across restarts.** Sessions, the history, favorites and restored tabs store the chains
and ask for the same ids after the next start. An id is unique among the children of its container: take the name
the thing has where it lives (the file name, the table name, the commit hash), never a counter or a position.

### Requests about nodes

What filemar asks about nodes is one function per request in the plugin's table (`FmPluginApi`; in the SDK a method
of `Plugin`), each with a struct of its own that holds exactly what the request needs, and each a **job**: the
request carries its job number, and the plugin answers it during the call or later, from any thread, with the host's
answer function of that request. In the SDK a method returns `Answer::Now(…)`, or `Answer::Later` and calls the
`Host::answer_*` function with the request's `job` later; `Answer::Error(text)` shows the text to the user,
`Answer::Refused` lets filemar say in its own words that the plugin does not answer.

| Request | Asked when | Answered with |
|---|---|---|
| `children` (`ChildrenRequest`: node, `refresh`, `place`) | a list (`PLACE_LIST`), the navigation pane (`PLACE_NAVIGATION`) or a surface (`PLACE_PANE`) shows a container; `refresh` on F5 | `answer_nodes` in any number of batches (`done` with the last), or `answer_message`: a text such as "Not connected" in the empty list, with one of the plugin's commands as a button below it |
| `describe` (`DescribeRequest`) | a list shows a container, filemar needs a node's address text | `answer_description` (`Description`): the title (tab, window title, breadcrumb), the address bar's text, the status bar's text, the profile of its children, children to select |
| `resolve` (`ResolveRequest`: base, text) | the user typed an address with the root's scheme, or one relative to the shown container | `answer_address` |
| `stat` (`StatRequest`) | filemar needs one node as it is now (its type, its values: before a read, a copy, Properties) | `answer_nodes` with that node and `done` |
| `read` (`ReadRequest`: node, offset, length) | bytes of what a node holds (`CAN_READ`), at most `STREAM_CHUNK_MAX` (16 MiB) | `answer_bytes` (`end` with the last bytes; fewer than asked are fine) |
| `write` (`WriteRequest`: node, offset, bytes, flags, values) | bytes into a node (`CAN_WRITE`): `create` a missing node, `truncate`, `finish` commits, `discard` drops what was written; the last write carries the node's values (the times of what is copied) | `answer_done` |

The request function returns `OK` when the plugin took the request; any other status ends the job without an answer,
and an answer of another request's kind is refused. A function left null is a request the plugin does not answer:
`children` shows an empty list, `describe` the defaults, the others fail. The methods run on the plugin's thread like
a command and must return quickly – long work answers later from a thread of the plugin's own.

No request has a time limit: a wait ends with the answer, an error, its owner's cancel or the end of the plugin. When
nobody waits any more (the user left the folder, closed the dialog), `EVENT_JOB_CANCELLED` says so and later answers
are dropped. While it works the plugin reports `job_progress` (at most ten a second reach filemar); a wait longer
than 400 ms shows “Waiting for `<plugin>` …” with that progress and a way to cancel in the status bar. The heartbeat
watches the plugin meanwhile: a plugin that stays silent in a call is shown to the user, who waits or turns it off.

### Children that filemar holds

With `cache` filemar keeps the children of the containers a list visited and shows them again without asking; the
plugin keeps them up to date. Without it filemar asks each time a list shows a container. Either way:

- `nodes_changed(path, changes)` – from any thread – adds, changes (matched by chain and id) and removes children of
  the container `path` in every list showing them and in what filemar holds, keeping the selection and the scroll
  position;
- `description_changed(path, description)` replaces what a container says about itself: tabs, the address bar and
  the status bar follow;
- `refresh(path)` makes the lists showing a container ask for its children again;
- `get_held_nodes` lists the containers whose children a list shows or filemar holds, and `EVENT_NODE_RELEASED` says
  when a container needs no updates any more.

### What nodes hold: streams

What a node holds is read and written in chunks at offsets – anywhere with `CAN_SEEK`, else only from its start to
its end. filemar keeps up to four reads of 1 MiB on their way (one where the type cannot seek) and one write. Copies
of nodes it read whole live in a cache in filemar's private temporary folder (at most 512 MiB, the copies unused
longest go first; a copy stays valid while the node's values stay the same) and serve previews, thumbnails, the text
viewer and programs that open a node.

A plugin reads any file the same way with `read(path, offset, length)`: a real file's full path is read in the host,
the path of a node of any plugin is asked for through filemar. It blocks until the bytes are there, so call it from a
thread of your own; one of the plugin's own nodes read on the thread of its calls fails with `DEADLOCK` (that thread
would have to answer). `read_for(job, …)` (C: the `job` argument) ties the read to a job of the plugin it serves:
cancelling that job ends the read (`CANCELLED`).

### How filemar shows nodes

- **Lists** show nodes in every view, like files: columns of the profile's fields formatted by their kinds, sorting,
  grouping and quick filters by fields and by the labels of the node types, the Type column with the type's label.
  The tooltip and Properties of a node show its label, its type's label, its address and its values under the titles
  of their fields, followed by the sections of properties providers.
- **Icons** have several images – sizes, and one for dark themes (`FmIcon::dark`); registering an icon's id again
  adds an image – and filemar draws the one that fits. A node type's overlay is drawn over its nodes' icons; the file
  set's `link` has filemar's link arrow.
- **The navigation pane** shows the children of a node as a section (`register_node_section(id, title, node)`, asked
  with `PLACE_NAVIGATION`, read again after `nodes_changed`); a node with `has_children` expands there into its
  children, which filemar holds while it is expanded. A click on a node there activates it.
- **Previews, thumbnails and a node's own tab:** providers are asked about nodes with contents as about files (found
  by the extension of the node's label; they read with `read`). Where no provider answers and the type has
  `CAN_READ`, filemar's own preview, thumbnails of images (setting "Thumbnails for the items of plugins", off by
  default) and text viewer work on what the node holds; `navigate` to such a node opens its tab.

### Operations on nodes

What the user does with nodes is carried out by the plugin, one function and struct per operation, each a job like
every request; filemar asks the user (the inline name, the confirmation of a delete), the plugin does the work.

| Operation | Does | Needs | Answered with |
|---|---|---|---|
| `activate` (`ActivateRequest`: nodes, target – default, new tab, new window) | what a double click, Enter or "Open" on the nodes means | `CAN_ACTIVATE` | `answer_done` |
| `search` (`SearchRequest`: container, query) | the nodes below a container that match what the user typed into the search box (with their `chain`) | `CAN_SEARCH` | `answer_nodes` in batches |
| `rename` (`RenameRequest`: node, name) | F2: another name | `CAN_RENAME` | `answer_address`: the node as it is named now |
| `delete` (`DeleteRequest`: nodes, `trash`) | Delete: removes nodes with everything below them, into the plugin's trash when its container has `HAS_TRASH` and the user did not ask for good (after filemar's confirmation) | `CAN_DELETE` | `answer_done` |
| `create` (`CreateRequest`: container, node type, name) | "New" with an inline name | the container's `creates` | `answer_address`: the new node |
| `transfer` (`TransferRequest`: sources, target, `moving`) | cut, copy and paste and drags inside one root | `CAN_COPY`, `CAN_MOVE` | `answer_done` |

Without `CAN_ACTIVATE`, activating enters a container and opens a node whose contents filemar can read (a node of a
file's role with a program, below; another in its tab). Enter, a double click, "Open in new tab / window", a click in
the navigation pane, a typed address and the plugin's own `open` all activate. filemar does not read the lists again
after an operation: the plugin says what changed with `nodes_changed` for every container it touched. An operation
that reports `job_progress` shows as a card among filemar's file operations, with Pause (`EVENT_JOB_PAUSED`,
`EVENT_JOB_RESUMED`) and Cancel (`EVENT_JOB_CANCELLED`: stop and leave what is done). There is no undo for
operations of a plugin.

**Copy and move between real folders and nodes** go through filemar's file operations and the nodes' streams: real
files and folders into a container (written as nodes of the first type the container's type creates that can be
written; containers made with `create`), nodes out of their root into a real folder (named by their labels made valid
for the file system) and between the roots of plugins. Cut, copy and paste and drags work in every direction (files
and other roots' nodes are copied unless Shift is held); two levels of one root stay the plugin's `transfer`.
Conflicts offer Replace, Skip, Keep both and Resume (where the target is a shorter copy and both sides can start at an
offset: `FIELD_LENGTH`, `CAN_SEEK`); progress, Pause and Cancel as for any copy (a cancelled node is discarded, a
cancelled local file never takes its target's place); the times travel in the fields of the kinds `FIELD_CHANGED` and
`FIELD_CREATED`; a move removes each source once everything below it arrived (a container in one `delete`).

**Other programs:** Enter, the plugin's `open`, a click in the navigation pane and Open with on a node of a file's
role fetch it through filemar's cache into a folder of its own in the private temporary folder – under its label
made valid, dated by its time – and open it with a program. Opened again while unchanged, the same copy opens. A copy
saved in the program is written back to the node (a card when fetching or saving takes long; when the node changed
in the meantime filemar asks: Replace the item / Keep the item); a node whose type cannot be written opens
read-only. Nodes dragged out of the window leave as copies fetched while the drag lasts (copy only): on Windows once
they are ready, on Wayland only if they are ready when the pointer leaves the window.

### Levels: what filemar offers around them

While a list shows the children of one of the plugin's containers (a **level**), the plugin decides what filemar
offers around it, all in the level's profile:

- **filemar's commands** (`commands`, ids as `get_commands` lists them: `"Copy"`, `"View(Details)"`,
  `"SortBy(Name)"`; `files::COMMANDS` are a file manager's): only these of the commands about the level and its
  nodes are offered – in the command bar, the menu bar, the context menus, the command palette and as shortcuts;
  the others are hidden there, not disabled. Commands about the window, its tabs and panes and filemar itself (New
  tab, Back, Settings) always stay. A named command that needs what the container lacks (New: `creates`; search:
  `CAN_SEARCH`) stays hidden; one the selected nodes' types do not allow is left out of their context menu and
  disabled elsewhere.
- **Commands taken over** (`takeovers`, `FmTakeover`: filemar's command, the plugin's command, a title): filemar's
  command keeps its place, shortcut and icon, may carry the plugin's title and runs the plugin's command with the
  level as the folder and the selected nodes as the selection.
- **The plugin's own items:** the buttons, menu bar entries, background context menu entries and status bar items
  the profile names (`buttons`, `menu_bar_items`, `background_items`, `status_items`) show in its levels only. A level
  shows no other plugin items and no plugin toolbars or custom commands. The context menu of nodes holds the
  plugin's entries for their node types (`register_node_menu_item`, SDK `MenuPlace::Nodes`).
- **Favorites:** where the profile names `AddToFavorites` or `ToggleFavorite`, nodes and the shown container become
  favorites (setting `favorite_nodes`, with label and type); the navigation pane opens them like `open`.
- **Surfaces** the profile names (`surfaces`) show in its levels: views, preview pane pages and navigation pane
  panes of the plugin's own.

### Example: a root of files

The file set (`files::register`) registers the node types `file`, `link` and `folder` (roles file and folder) and the
fields `size`, `modified` and `created`; `files::COMMANDS` offers what a file manager offers. Nodes of it can be read,
previewed, opened with programs and copied to real folders:

```rust
use filemar_plugin_api::files::{self, Contents, Edits, MODIFIED, SIZE};
use filemar_plugin_api::{
    Address, Answer, Bytes, Children, ChildrenRequest, Host, Node, Plugin, Profile, ReadRequest, Root, StatRequest,
    Value,
};

/// What the box holds: the ids from the top down, and the bytes of a file (`None`: a folder).
const TREE: &[(&[&str], Option<&[u8]>)] = &[
    (&["docs"], None),
    (&["docs", "readme.txt"], Some(b"Hello from the box\n")),
    (&["todo.txt"], Some(b"- write the plugin\n")),
];

/// The node at `chain` with the values of the profile "box": size, date modified.
fn node(chain: &[&str], bytes: Option<&[u8]>) -> Node {
    let id = chain.last().copied().unwrap_or_default();
    match bytes {
        None => Node { has_children: true, ..Node::new(files::FOLDER, id) },
        Some(b) => Node::new(files::FILE, id).with([files::size(b.len() as u64), files::time(1_700_000_000)]),
    }
}

fn find(chain: &[String]) -> Option<(&'static [&'static str], Option<&'static [u8]>)> {
    TREE.iter().copied().find(|(c, _)| c.iter().eq(chain.iter()))
}

struct FileBox;

impl Plugin for FileBox {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        // The node types `file`, `link` and `folder` and the fields size, modified and created.
        let contents = Contents { can_read: true, can_seek: true, ..Contents::default() };
        files::register(&host, contents, Edits::default()).map_err(e)?;
        host.register_profile(&Profile {
            id: "box",
            fields: &[SIZE, MODIFIED],
            commands: files::COMMANDS,
            counts: true,
            ..Profile::default()
        })
        .map_err(e)?;
        let root = Root {
            id: "box", title: "Box", scheme: "box", separator: "/",
            node_type: files::FOLDER, profile: "box", cache: true, ..Root::default()
        };
        host.register_root(&root).map_err(e)?;
        // The box's top level as a section of the navigation pane.
        host.register_node_section("box-places", "Box", &Address::root("box")).map_err(e)?;
        Ok(FileBox)
    }

    fn children(&mut self, request: &ChildrenRequest) -> Answer<Children> {
        let at = &request.node.chain;
        let inside = |c: &[&str]| c.len() == at.len() + 1 && c.iter().zip(at).all(|(a, b)| a == b);
        let nodes = TREE.iter().filter(|(c, _)| inside(c)).map(|(c, b)| node(c, *b)).collect();
        Answer::Now(Children::Nodes(nodes))
    }

    fn stat(&mut self, request: &StatRequest) -> Answer<Node> {
        if request.node.chain.is_empty() {
            return Answer::Now(Node::new(files::FOLDER, "").with([Value::None, Value::None]));
        }
        find(&request.node.chain).map_or(Answer::Error("No such item".into()), |(c, b)| Answer::Now(node(c, b)))
    }

    fn read(&mut self, request: &ReadRequest) -> Answer<Bytes> {
        let Some((_, Some(held))) = find(&request.node.chain) else { return Answer::Error("No such file".into()) };
        let start = (request.offset as usize).min(held.len());
        let stop = start.saturating_add(request.length as usize).min(held.len());
        Answer::Now(Bytes { bytes: held[start..stop].to_vec(), end: stop == held.len() })
    }
}

filemar_plugin_api::export_plugin!(FileBox);
```

### Example: node types of the plugin's own

A database with tables and rows: containers of its own, a number and a size as fields, a profile per level (the
table describes itself with the profile of its rows), a context menu entry for tables and an update without reading
the level again:

```rust
use filemar_plugin_api::{
    Answer, Children, ChildrenRequest, Command, DescribeRequest, Description, Field, FieldKind, Host,
    Invocation, MenuEntry, MenuPlace, Node, NodeChanges, NodeType, Plugin, Profile, Root,
};
use std::collections::BTreeMap;

struct Tables { host: Host, tables: BTreeMap<String, Vec<i64>> }

impl Tables {
    fn table(id: &str, rows: usize) -> Node {
        Node::new("table", id).with([(rows as i64).into()])
    }

    fn row(id: usize, amount: i64) -> Node {
        Node::new("row", format!("r{id}")).with([amount.into()])
    }
}

impl Plugin for Tables {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        let container = |id, label| NodeType { id, label, container: true, ..NodeType::default() };
        host.register_node_type(&container("database", "Database")).map_err(e)?;
        host.register_node_type(&container("table", "Table")).map_err(e)?;
        host.register_node_type(&NodeType { id: "row", label: "Row", ..NodeType::default() }).map_err(e)?;
        let field = |id, title, kind| Field { id, title, kind, sort: true, ..Field::default() };
        host.register_field(&field("rows", "Rows", FieldKind::Number)).map_err(e)?;
        host.register_field(&field("amount", "Amount", FieldKind::Size)).map_err(e)?;
        let commands = &["Refresh", "Properties", "CopyPath", "View(Details)"];
        let tables = Profile { id: "tables", fields: &["rows"], type_column: true, commands, ..Profile::default() };
        host.register_profile(&tables).map_err(e)?;
        let rows = Profile { id: "rows", fields: &["amount"], sort: "amount", descending: true, ..Profile::default() };
        let rows = Profile { commands, ..rows };
        host.register_profile(&rows).map_err(e)?;
        let root = Root {
            id: "db", title: "Database", scheme: "memdb", separator: ".",
            node_type: "database", profile: "tables", ..Root::default()
        };
        host.register_root(&root).map_err(e)?;
        host.register_command(&Command { id: "add-row", title: "Add row", ..Command::default() }).map_err(e)?;
        let entry = MenuEntry { id: "add-row-menu", command: "add-row", ..MenuEntry::default() };
        host.register_menu_entry(&entry, MenuPlace::Nodes(&["table"])).map_err(e)?;
        let tables = BTreeMap::from([("users".to_owned(), vec![5, 2048]), ("orders".to_owned(), vec![300])]);
        Ok(Tables { host, tables })
    }

    fn children(&mut self, request: &ChildrenRequest) -> Answer<Children> {
        let nodes = match request.node.chain.as_slice() {
            [] => self.tables.iter().map(|(id, rows)| Self::table(id, rows.len())).collect(),
            [table] => match self.tables.get(table) {
                Some(rows) => rows.iter().enumerate().map(|(i, a)| Self::row(i, *a)).collect(),
                None => return Answer::Error("No such table".into()),
            },
            _ => return Answer::Error("No such table".into()),
        };
        Answer::Now(Children::Nodes(nodes))
    }

    // A table shows its rows with the profile "rows"; the root keeps its own.
    fn describe(&mut self, request: &DescribeRequest) -> Answer<Description> {
        let profile = if request.node.chain.len() == 1 { "rows" } else { "" };
        Answer::Now(Description { profile: profile.into(), ..Description::default() })
    }

    // Run on a table node: the selection holds the paths of the selected nodes.
    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        for path in invocation.selection() {
            let Some(address) = self.host.node_address(path) else { continue };
            let Some(rows) = address.id().and_then(|table| self.tables.get_mut(table)) else { continue };
            rows.push(1);
            let added = [Self::row(rows.len() - 1, 1)];
            let _ = self.host.nodes_changed(path, &NodeChanges { added: &added, ..NodeChanges::default() });
            // The table's own value "rows" changed in the level above it.
            let changed = [Self::table(address.id().unwrap_or_default(), rows.len())];
            if let Some(top) = address.parent().and_then(|a| self.host.node_path(&a).ok()) {
                let _ = self.host.nodes_changed(&top, &NodeChanges { changed: &changed, ..NodeChanges::default() });
            }
        }
        Ok(())
    }
}

filemar_plugin_api::export_plugin!(Tables);
```

## Surfaces (API 0.9)

A **surface** is something the plugin shows itself, registered once (`register_surface`, `FmSurface`, SDK `Surface`)
with where it shows, what it holds and around which lists. A surface shows the same in every window; registering its
id again replaces it (the values of its controls start anew).

- **Where** (`place`): a view of the list area (`SURFACE_VIEW`) – picked in the View menu, the command palette and per
  tab, with the tabs, the address bar and the navigation pane around it –, a page of the preview pane
  (`SURFACE_PREVIEW_PANE`, picked in a row of pages) or a pane at the bottom of the navigation pane
  (`SURFACE_NAVIGATION_PANE`).
- **What** (`content`): **nodes** (`SURFACE_NODES`, `FmNodeContent`, SDK `NodeSurface`: a node, a profile and a list
  or a tree) – the node's children asked with `PLACE_PANE`, with the profile's fields as columns in the list area;
  selection, double click and Enter open, a middle click opens a new tab, the context menu holds Open, the plugin's
  node entries and Properties, and `nodes_changed` applies –; **widgets** (`SURFACE_WIDGETS`, `FmWidgetContent`) –
  the controls of a dialog docked, plus a text editor (`CONTROL_EDITOR`, monospace, taking the height left) and
  buttons (`CONTROL_BUTTON`) –; or a **canvas** the plugin draws (`SURFACE_CANVAS`, below).
- **Around which lists** (`targets`): lists of real folders (`SURFACE_FOLDERS`) and the levels of the plugin's roots
  whose profile names the surface (`SURFACE_ROOTS`, `FmProfile::surfaces`). In those levels the profile decides the
  views: the plugin's views it names and filemar's built-in views only where its commands name them
  (`"View(Details)"`); a level whose profile names no built-in view shows the first view it names. In real folders a
  plugin's views come in addition to filemar's.

The plugin hears where a surface shows: `EVENT_SURFACE_SHOWN` (window, folder) when it starts showing in a window
and when the list it accompanies there shows another folder (a pane of the navigation pane only while it is open, a
page of the preview pane only while it is picked), `EVENT_SURFACE_HIDDEN` when no window shows it any more. Widgets
are live in both directions: the plugin sets values, states and errors at any time (`surface_set_value`,
`surface_set_enabled`, `surface_set_error`), the user's changes come as `EVENT_SURFACE_CHANGED` (after a pause in
typing; a check box or a drop-down at once) and a button as `EVENT_SURFACE_BUTTON` with the values of every control.
A button is off while a control is wrong (a required one empty, a number out of its range, the plugin's error). The
selection of nodes – and of a canvas's items – comes as `EVENT_SURFACE_SELECTION` once it rests. While a surface has
the keyboard, filemar's commands about the list do not run.

### Canvases

A canvas shows a **display list** the plugin hands over (`canvas_present(surface, window, list)`, SDK
`canvas::DisplayList`), for one window or every window that shows it. filemar keeps the newest list per window and
paints it as often as the window needs; nothing is painted while no new list comes, so an animation is the plugin
sending lists at its own pace (filemar paints only the newest).

- **Items**, drawn in order, each an element of its own type: rectangle (fill, border, corner radius), line through
  points, filled polygon (with a border), text (size, alignment, filemar's or the monospace font), icon (one of the
  plugin's icons or `filemar:link`) and image; and items that cover the next `count` items: a clip, a transform (pan
  and zoom: `dx`, `dy`, `scale`, named so `canvas_transform` can move it without a new list) and an opacity.
- **Coordinates** are logical pixels with (0, 0) at the canvas's top left corner; `EVENT_CANVAS_SIZE` tells the size
  and the scale. **Colors** are references to the theme's roles (`ThemeColor`: text, accent, selection, …) or to the
  list's palette of `{ light, dark }` pairs, so a list follows the theme.
- **Images** are handed over once by id (`canvas_image`, at most 64 per canvas, straight RGBA) and shown by image
  elements; a plugin rendering with an engine of its own shows its frames this way. 3D stays in the plugin: it
  projects its scene onto polygons and sorts them by depth itself.
- **Limits:** at most 100,000 items and 1,000,000 points per list (refused above); filemar paints at most 20,000
  drawing elements of a list to keep the frame time (the plugin's log says so, once per list).
- **Hit areas** (`Hit`: id, target, tooltip): the item's shape (a line's within 3 pixels) under its clips; the
  topmost answers. The id comes with the pointer events, the tooltip shows when the pointer rests on it, and a
  **target** – a node's path or a real path – makes the item filemar's: a click selects it (Ctrl adds or removes;
  an accent frame), a double click opens it as the list opens it, the context menu is the node's in its level or the
  menu of real files and folders.
- **Input** comes as events of their own kinds, always delivered: `EVENT_CANVAS_POINTER_DOWN` / `_UP` / `_MOVE`
  (moves while a button is held; with `CanvasSurface::hover` also while none is), `_WHEEL`, `_KEY_DOWN` / `_KEY_UP`
  (filemar's shortcuts first), `_SIZE`, `_FOCUS`, `_VISIBILITY` (per window; a hidden tab stops it: stop animating
  where it shows nowhere) and `_MOTION` (reduced motion: show changes at once).

### Example: a docked query

A view with an editor, a number, a button and a result, checked while the user types:

```rust
use filemar_plugin_api::{
    Control, ControlKind, Event, Host, Plugin, Surface, SurfaceContent, SurfacePlace, SurfaceTargets,
};

struct Query { host: Host }

impl Plugin for Query {
    fn load(host: Host) -> Result<Self, String> {
        let controls = [
            Control { id: "sql", kind: ControlKind::Editor, label: "Query", value: "select 1", ..Control::default() },
            Control {
                id: "limit", kind: ControlKind::Number { range: Some((1.0, 1000.0)) },
                label: "Limit", value: "100", required: true, ..Control::default()
            },
            Control { id: "run", kind: ControlKind::Button, label: "Run", ..Control::default() },
            Control { id: "result", label: "Result", enabled: false, ..Control::default() },
        ];
        host.register_surface(&Surface {
            id: "query",
            title: "Query",
            icon: "",
            place: SurfacePlace::View,
            content: SurfaceContent::Widgets(&controls),
            targets: SurfaceTargets { folders: true, roots: false },
        })
        .map_err(|e| e.to_string())?;
        Ok(Query { host })
    }

    fn event(&mut self, event: &Event<'_>) {
        match event {
            Event::SurfaceChanged { surface: "query", control: "sql", value, .. } => {
                let error = if value.trim().is_empty() { "Type a query" } else { "" };
                let _ = self.host.surface_set_error("query", "sql", error);
            }
            Event::SurfaceButton { surface: "query", button: "run", .. } => {
                let sql = event.value("sql").unwrap_or_default();
                let limit = event.value("limit").unwrap_or_default();
                let _ = self.host.surface_set_value("query", "result", &format!("ran {sql} (at most {limit} rows)"));
            }
            _ => {}
        }
    }
}

filemar_plugin_api::export_plugin!(Query);
```

### Example: a canvas

A page of the preview pane that draws the largest files of the shown folder as bars; each bar is that file to
filemar (click, double click, context menu):

```rust
use filemar_plugin_api::canvas::{DisplayList, Hit, Point, Rect, Rectangle, Text, ThemeColor};
use filemar_plugin_api::{CanvasSurface, Event, Host, Plugin, Surface, SurfaceContent, SurfacePlace, SurfaceTargets};
use std::collections::HashMap;

/// The folder and the size of the canvas in each window that shows it.
struct Chart { host: Host, shown: HashMap<String, (String, f32, f32)> }

/// One bar per file of `folder`, as high as the file is large; a bar is that file to filemar.
fn bars(folder: &str, width: f32, height: f32) -> DisplayList {
    let mut files: Vec<(String, u64)> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let bytes = e.metadata().ok().filter(|m| m.is_file())?.len();
            Some((e.path().to_string_lossy().into_owned(), bytes))
        })
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.1));
    files.truncate(20);
    let mut list = DisplayList::default();
    let largest = files.first().map_or(1, |f| f.1.max(1)) as f32;
    let step = width / files.len().max(1) as f32;
    for (i, (path, bytes)) in files.into_iter().enumerate() {
        let h = (height - 24.0) * bytes as f32 / largest;
        let rect = Rect::new(i as f32 * step + 2.0, height - h, step - 4.0, h);
        let bar = Rectangle { rect, radius: 2.0, fill: ThemeColor::Accent.into(), ..Rectangle::default() };
        let tooltip = format!("{bytes} bytes");
        list.push_hit(bar, Hit { id: i as u64 + 1, target: path, tooltip });
    }
    list.push(Text { at: Point { x: 4.0, y: 4.0 }, text: "Largest files".into(), ..Text::default() });
    list
}

impl Plugin for Chart {
    fn load(host: Host) -> Result<Self, String> {
        host.register_surface(&Surface {
            id: "chart",
            title: "Sizes",
            icon: "",
            place: SurfacePlace::PreviewPane,
            content: SurfaceContent::Canvas(CanvasSurface { hover: false }),
            targets: SurfaceTargets { folders: true, roots: false },
        })
        .map_err(|e| e.to_string())?;
        Ok(Chart { host, shown: HashMap::new() })
    }

    fn event(&mut self, event: &Event<'_>) {
        let window = match event {
            Event::SurfaceShown { surface: "chart", window, folder } => {
                self.shown.entry(window.to_string()).or_default().0 = folder.to_string();
                *window
            }
            Event::CanvasSize { surface: "chart", window, width, height, .. } => {
                let shown = self.shown.entry(window.to_string()).or_default();
                (shown.1, shown.2) = (*width, *height);
                *window
            }
            Event::SurfaceHidden { surface: "chart" } => return self.shown.clear(),
            _ => return,
        };
        let Some((folder, width, height)) = self.shown.get(window).cloned() else { return };
        if folder.is_empty() || width == 0.0 {
            return;
        }
        // Events return at once: read the folder and draw on a thread of your own.
        let (host, window) = (self.host, window.to_owned());
        std::thread::spawn(move || {
            let _ = host.canvas_present("chart", Some(&window), &bars(&folder, width, height));
        });
    }
}

filemar_plugin_api::export_plugin!(Chart);
```

## More of API 0.9

The rule of 0.9 is one call per purpose and one type per purpose: every request, answer, event, operation and action
is a type of its own with exactly its fields. Besides nodes and surfaces that gives:

- **Events** come one struct per kind through `on_event(kind, event)` (SDK: `Plugin::event` with the variants of
  `Event`). `subscribe` takes the kinds a plugin may choose (`EVENT_FOLDER`, `EVENT_SELECTION`, `EVENT_TAB`,
  `EVENT_THEME`, `EVENT_LANGUAGE`, `EVENT_APP`, `EVENT_JOB_PROGRESS`); the answers to the plugin's own dialogs, jobs,
  settings and surfaces and the canvas events always come. A kind the plugin does not know is not for it.
- **Dialogs** (`show_form`, `FmForm`, SDK `Form`): a title, a text (as information, a warning or an error), buttons
  (the first is the default, the last of several the cancel button; none: OK, and Cancel when there are controls) and
  any number of controls (`FmControl`, SDK `Control`): text, password (masked, never logged or kept), several lines,
  number with a range, check box, drop-down, file or folder with Browse, note, heading and one "Advanced" expander
  (filemar remembers whether it is open); each with a label, a starting value, a placeholder, a hint, `required`
  and `enabled`. The answer is `EVENT_DIALOG` with the button and the values of the controls (none when cancelled;
  SDK `Event::value`). filemar refuses the default button while a required control is empty or a number is out of
  its range; a plugin checks more itself: changes of its `live` controls come as `EVENT_DIALOG_CHANGED` and
  `dialog_field_error` shows its verdict below the control. With `keep_open` (`FORM_KEEP_OPEN`) the dialog stays
  open after a button, busy, until `dialog_state` says Busy with a text, Error with a text (input kept, send again)
  or Close – a login dialog that connects.
- **Settings** (`define_setting`): a control on the plugin's settings page (text, number, check box or drop-down).
  filemar stores the values; `get_setting` (SDK `setting`, `setting_bool`) reads them, `EVENT_SETTING` tells changes.
- **Stored secrets** (`secret_set`, `secret_get`, `secret_delete`): passwords go into the user's credential store –
  the Windows Credential Manager, the Secret Service on Linux (GNOME Keyring, KWallet, KeePassXC) –, never into the
  storage folder, as `filemar plugin <plugin id>: <key>`. They block (the store may ask the user to unlock it):
  call them from a thread of your own. `UNSUPPORTED`: no store is running.
- **Jobs** – one vocabulary for everything that takes long:

  | A job is | It starts with | Progress | It ends with |
  |---|---|---|---|
  | a request of filemar (about nodes or files) | the request, which carries its number | `job_progress` | the plugin's answer |
  | work the plugin starts itself | `job_start` (title, cancellable, in the status bar instead of a card) | `job_progress` | `job_end` |
  | a file operation the plugin asked for | its function (`op_copy`, …) | `EVENT_JOB_PROGRESS` (subscribed) | `EVENT_JOB_ENDED` (result, one "path: error" per failed item) |

  `EVENT_JOB_CANCELLED` comes when the user cancels a job the plugin works on or nobody waits for a request any more
  (the plugin stops and, for its own work, calls `job_end`); `job_cancel` cancels a file operation the plugin asked
  for. Job numbers are unique among all jobs of a plugin and never 0.
- **File operations:** one function and struct per operation of filemar's engine – `op_copy`, `op_move`,
  `op_copy_as`, `op_rename` (one undo step), `op_trash`, `op_delete` (filemar asks the user first), `op_compress`,
  `op_extract`, `op_new_folder`, `op_new_file`, `op_link`, `op_symlink`, `op_restore`, `op_empty_trash` (asks first)
  and `op_set_attributes` – each with `FmOperationOptions` (conflict policy, `OPF_SELECT`, the list whose window
  runs it) and a job (SDK: `Host::operation` with a `FileOperation`). They run like the user's operations: a card,
  conflict questions, undo in that window. `INVALID_ARGUMENT`: something missing; `UNSUPPORTED`: an unknown flag,
  policy or format, or a node where the operation needs a real file.
- **Requests about files:** a provider of each kind registers with what that kind needs – `register_icon_provider`,
  `register_thumbnail_provider`, `register_viewer_provider` (`FmFileTypes`: an id and extensions, none for every
  file), `register_preview_provider` (also for folders) and `register_properties_provider` (a section title, also
  for folders) – and is asked with a function of its own, a job like the requests about nodes: `icon`, `thumbnail`
  (`answer_image`), `preview` (`answer_image` or `answer_document`), `properties` (`answer_rows`; none: no section),
  `viewer` (`answer_text` – editable with `Text::editable` – or `answer_document`) and `save` (`answer_done`). A
  function that refuses leaves the file to filemar (its own icon, thumbnail or preview). filemar asks from its
  workers, never the UI thread; every wait ends with its reason (thumbnails with their list, a preview with the
  selection, a viewer with its tab, Properties with the dialog), and each plugin has one open request per kind, so a
  silent plugin holds up only requests to itself – an icon or a thumbnail over the limit is asked for again when it
  is drawn next. A document may hold pictures (`LINE_IMAGE`, SDK `DocLine::picture`). `set_drive_icon` shows a
  registered icon for drives of some kinds.
- **Tabs and lists:** one call per action – `tab_activate`, `tab_close`, `tab_pin`, `tab_group`, `tab_group_new`,
  `group_rename`, `list_set_view`, `list_set_sort`, `list_set_grouping`, `list_set_filter` – and per way of selecting
  – `select_items` (paths, also of nodes, and the item to focus), `select_pattern`, `select_all`, `select_none`,
  `select_invert` (SDK `SelectIn`: the list, the folder it must show, replace / add / remove / toggle). All block
  until filemar answered (selecting waits while the list loads) and say `NOT_FOUND` for a tab, list, group or column
  that does not exist. `get_node_list` reads a list that shows nodes (the nodes in the shown order with their types,
  values and chains, the fields the values follow, the plugin they are of); `get_list` reads lists of files.
- **A plugin's data of a folder** in three calls that each replace their part, for a real folder or a container of
  nodes, at any time from any thread: `set_item_marks` (marks per item, items named by full path, several per item),
  `set_item_values` (the values of one of the plugin's fields: a column of the folder while it has values, formatted
  by the field's kind) and `set_folder_status` (the status bar text); `clear_folder_data` removes all of them.
- **Context menu entries,** one registration per place: `register_file_menu_item` (extensions), `_folder_`,
  `_background_`, `_drive_` (drive kinds), `_sidebar_` and `_node_menu_item` (node types) – SDK
  `register_menu_entry` with a `MenuPlace`. Every entry may name a `parent`: a menu of the plugin's own
  (`register_menu`) that shows as a submenu wherever entries name it, nested up to 8 deep. A button with a menu
  (`FmButton::menu`) has a drop-down (only the drop-down when it names no command, else a command with an arrow);
  `register_dropdown_item` (SDK `MenuPlace::Dropdown`) fills it.
- **The heartbeat:** `beat` is a sign of life for a call that works long without calling the host.

## A plugin's folder

```
<config>/plugins/<folder>/
    plugin.toml
    libtags.so | tags.dll
    i18n/de.po          # optional: translations (gettext catalog)
```

`plugin.toml`:

```toml
id = "tags"                 # ASCII letters, digits, _ - . (max 64), starting with a letter or digit, no dot at
                            # the end, not a name Windows reserves (con, nul, com1, …); unique in any case
name = "File tags"
version = "1.0.0"
author = "…"                # optional
description = "…"           # optional
url = "https://…"           # optional, home page
update_url = "https://…"    # optional
update_key = "ssh-ed25519 …" # needed for updates: the publisher's public key
api = "0.9"                 # plugin API the plugin is built for (major.minor)
library = "tags"            # file name without lib prefix / .so / .dll
platforms = ["linux", "windows"]
process = "shared"          # optional: "shared" (default) or "own" – a host process of its own
```

`process = "own"` is for plugins with heavy libraries (database drivers, SSH, 3D): the plugin runs alone in a
`filemar-plugin-host` process of its own, so its crash or hang takes down no other plugin. It costs the memory of
one more process; the API is the same in both. Settings → Plugins says so in the plugin's details.

A plugin built for a newer API version than filemar's, another major or a minor below `API_MINOR_MIN` (today 0.8) is
not loaded. A plugin built for an older minor runs unchanged and uses only what its version knows: its smaller
structs are read with the newer fields as zero (the old behavior), and no event, reason or flag newer than its
version reaches it. So a plugin raises `api` only when it uses something new. Fields filemar does not know are ignored, so a manifest written for a later version can be read. The plugin's data lives in its
own storage folder (handed over by the host; kept across updates).

## Distributing a plugin

A **package** is a ZIP holding the plugin's folder – `plugin.toml` and the library – at its root or inside one
folder (`tags/plugin.toml`, `tags/libtags.so`). Users install it with Settings → Plugins → Add plugin …; it lands in
`<config>/plugins/<id>/`. One package per platform (the library differs).

**Updates:** `update_url` (a web address or a file path) names a JSON file with the newest version:

```json
{
  "version": "1.2.0",
  "notes": "What changed",
  "packages": {
    "linux-x86_64":   { "url": "tags-1.2.0-linux-x86_64.zip",   "sha256": "…", "size": 123456 },
    "windows-x86_64": { "url": "tags-1.2.0-windows-x86_64.zip", "sha256": "…", "size": 123456 }
  }
}
```

Keys are `<os>-<arch>` as in filemar's own releases; `url` is absolute or relative to the JSON file; `sha256` (of
the ZIP) is required, `size` and `notes` are optional. A version not newer than the installed one, or no package
for the platform, means no update. Settings → Plugins checks with "Check for updates" (all plugins) or "Check for
updates" in a plugin's details, and – with "Check for plugin updates when filemar starts" (setting
`check_plugin_updates`, off by default) – once after the start, saying in the status bar when updates were found.
"Update to x" downloads the ZIP, verifies the checksum and that it is the same plugin id, and installs it like a
new package (host stopped and started again; filemar keeps running).

**Signed updates:** the update file must be signed by the plugin's publisher, or filemar refuses the update. The
installed `plugin.toml` names the public key in `update_key` – an Ed25519 SSH public key as in a `.pub` file
(several keys: one per line) – and the signature lies next to the update file as `<update_url>.sig`, made with

```sh
ssh-keygen -Y sign -f <private key> -n filemar-update tags.json     # writes tags.json.sig
```

The update file names the SHA-256 of each package, so the signature covers the packages. A plugin without
`update_key` takes no updates (the user installs a new package by hand). Web addresses must be `https://`, an
update file from the web cannot name a local path, and a package larger than its `size` is refused. A new package
may name another `update_key`; it counts from the next update on.

## filemar's own plugins (`plugins/`)

Each folder below `plugins/` is a plugin crate of the workspace (`cdylib`, only the public API) with its
`plugin.toml` and `i18n/de.po`. They come with filemar – every package carries them, installed in the program's
plugin folder and off until turned on – and are also released on their own: they update through their `update_url` (the Codeberg
release `plugins`), and other users can add a package from Settings → Plugins.
`scripts/plugins.py build` writes filemar's release key (`assets/update-key.pub`) as `update_key` into each
package's `plugin.toml`, and `plugins.py publish` signs the update files with it (`docs/releases.md`, "Signing").

| Plugin | What it does |
|---|---|
| `git` (Git) | In a repository: the column "Git" (sortable, groupable – "Modified", "Untracked", … – and a quick filter chip) with the item's state (`M` modified, `A` added, `U` untracked, `R` renamed, `D` deleted, `C` conflict, `!` ignored), the item's name in the state's color in every view (a folder takes the most important state below it; the items inside an untracked or ignored folder take its state, which git reports only for the folder; on Windows the folder is matched regardless of case), and "Git: <branch> (ahead 1)" in the status bar. `git status --porcelain=v1 -z -b --ignored -- .` runs on the plugin's thread for every folder event (requests that pile up meanwhile run once; `GIT_OPTIONAL_LOCKS=0`; stopped after 30 s or when the plugin unloads; no console window on Windows). It runs in every repository the user shows, also one of unknown origin, so the ways a repository's own configuration starts programs are closed (`plugins/git/src/safe.rs`): `core.fsmonitor` is off, the filter drivers the repository defines are overridden (with the user's own definition of that driver, else switched off – a `git config` call lists them first), missing objects are not fetched (`GIT_NO_LAZY_FETCH=1`), submodules are not looked into (`--ignore-submodules=all`), no prompts. Needs `git` 2.26 or newer in `PATH`. Was built into filemar until phase 22. |
| `tags` (File tags) | Colored tags stored in the files themselves, so they travel with renames, moves and copies: on Linux the extended attribute `user.xdg.tags` (the freedesktop convention, comma-separated – shared with other tools such as Dolphin), on Windows an NTFS stream of that name (writing it keeps the item's modification time). "Tags …" in the context menu of files and folders lists every tag – ✓ when all selected items have it, – when some do – and toggles the picked one (added to the items that lack it; removed when all have it), or makes a new tag (name, then color). The "Tags" column shows an item's tags in their colors and sorts, groups and filters (a quick filter chip "Tags"); a dot in the first tag's color sits on the item's icon in every view. The worker reads the tags of every folder a list shows (only folders with tagged items get data, so the column and chip show only there); when the watcher names the items that changed, only those are read again. The root `tags://` holds "All tagged items" and a node per tag (with its number of items, drawn with the tag's dot), and the navigation pane section "Tags" shows them; a tag's list holds its items as nodes that stand for the real files and folders (columns "Tags" and "Path"; opened, copied and shown like files, not deleted, renamed or cut there), listed from an index in the plugin's storage folder (`index.tsv`; the attributes stay the truth: listed items are read again, and items that lost their tags or are gone drop out); the menu of these nodes has "New tag …", "Rename tag …", "Change tag color …" and "Delete tag …" (the last two rewrite every file the index knows to have the tag; a progress in the status bar from 200 files). A tag's node keeps its address when the tag is renamed. Tags found in files that are not defined yet are added in gray. The first start defines the eight color tags (named in filemar's language). A file system without attributes (FAT, exFAT, some network shares) cannot hold tags: the status bar says so. Tags definitions in `tags.tsv`. |
| `bluray` (Blu-ray) | A disc icon for optical drives (navigation pane and This PC) and "Play with mpv" / "Play with VLC" in their context menu – only for the players found when it loads (`PATH` incl. the Flatpak exports `io.mpv.Mpv` / `org.videolan.VLC`; on Windows also `Program Files\mpv`, `Program Files\VideoLAN\VLC` and the user's `Programs`). A Blu-ray (`BDMV`) starts as `mpv bd:// --bluray-device=<drive>` / `vlc bluray:///<drive>`, a video DVD (`VIDEO_TS`) as `dvd://` (VLC's address percent-encoded); another disc gets a message. The disc is looked at and the player started on the plugin's own thread, so a disc that spins up does not hold up the command. |
| `dupes` (Duplicate finder) | "Find duplicates" (command bar button, context menu of files, folders and a folder's background, Tools menu) searches the selected folders and files, or the shown folder, on its own thread with a cancellable status bar progress: files of the same size, then the same XXH3-128 checksum of the first 64 KiB, then the same bytes, compared whole (each file once against the first file of every class; up to 4 threads each stage), so no checksum collision makes two files duplicates. Pseudo file systems below a searched folder (Linux `/proc`, `/sys`, `/dev`, the document portal, …) are not entered. Hard links of one file count once, links are not followed. Settings: smallest size (KB), hidden items, names to skip (wildcards). The result is the root "Duplicates" (`dupes://`, new tab, or its tab activated): its nodes stand for the real files (columns "Duplicate group" – "Group 3 · 2 × 1.5 MB", most wasted space first –, "Size", "Modified" and "Path"), grouped by group, sorted by date; Delete, Rename and Cut work there on the files (the node type allows them) and files that are gone drop out. It is kept in `result.txt` in the storage folder. "Select duplicates …" (Edit menu, in that folder) selects all copies but one per group: keep the oldest, the newest, the shortest path, or – after a search of several folders – the files in one of them. |
| `markdown` (Markdown) | `.md` and `.markdown` files rendered with headings, bullet lists (two spaces of indentation are one level), quotes, fenced code blocks, inline code and **bold**, in two places: the preview pane and quick look (a preview provider; the file is read up to 256 KB and 3,000 lines), and a tab of the file's own, read-only (a viewer provider, caption "Markdown · read-only"; read up to 4 MB and 19,990 lines), which opens when the file's path is entered in the address bar or with "Open in new tab" in the context menu of Markdown files (a tab already showing the file is activated and reads it again). A cut document ends with "Only the beginning of the file is shown.". Without the plugin filemar shows Markdown as plain text. The preview was built into filemar until phase 23. |
| `code-preview` (Code and data preview) | Preview providers (preview pane and quick look) for source code – light syntax highlighting of comments, strings, numbers and keywords with one tokenizer per comment style (`//`, `#`, `--`, `<!-- -->`) for about 60 extensions –, JSON (`json`, `jsonc`: pretty-printed when the whole file was read and parses, keys, strings, numbers and `true` / `false` / `null` colored), CSV / TSV (an aligned table of up to 300 rows, cells up to 32 characters, the header in the accent color; caption "2 rows, 3 columns"), ZIP files (the paths inside with their sizes, up to 1,000, read from the ZIP directory only; caption "ZIP file: 2 files, 4.9 KB unpacked") and common binary formats without a system preview (`bin`, `dat`, `o`, `obj`, `a`, `lib`, `so`, `class`, `pyc`, `wasm`, `db`, `sqlite`, `dmp`: a hex dump of the first 4 KB). Text is read up to 256 KB and 3,000 lines; a cut preview ends with "Only the beginning of the file is shown.". A file with NUL bytes is left to filemar. Without the plugin filemar shows code, JSON and tables as plain text, and other binary files without a system thumbnail as "No preview for this file type". Was built into filemar until phase 23. |
| `text-editor` (Text editor) | A `.txt` file opens in a tab of its own (a viewer provider) when its path is entered in the address bar or with "Open in new tab" in the context menu of text files (a tab already showing the file is activated and reads it again): read-only at first, the switch "Allow editing" in the tab's bar makes it editable, Ctrl+S saves. Reads UTF-8 (with or without a byte order mark) and Latin-1, Windows (CRLF) and Unix (LF) line breaks, and saves in the same format, writing the file in place so it keeps its permissions and links; a character Latin-1 cannot hold is refused with a message. Files over 8 MB show only their beginning, read-only. |
| `media-columns` (Media columns) | The columns "Dimensions" (width × height of images – PNG, JPEG, GIF, BMP, WebP, TIFF, ICO, HEIC / HEIF, AVIF, PSD, TGA, EXR via `imagesize` – and of MP4 / MOV videos from `tkhd`) and "Duration" (MP4 / M4V / M4A / MOV / 3GP from `mvhd`, WAV, FLAC, MP3 from the Xing / Info frame count or the constant bit rate) in the details view, read from the file headers only (a few KB, never the whole file). For every folder event the plugin's thread reads the folder: only files with one of these extensions are looked at, a file whose size and modification time are unchanged is not read again (cells of the last 64 folders kept, also of files without facts), cloud placeholders (OneDrive) are skipped so nothing is downloaded, and when the watcher names the changed items only those are read. A large folder's cells go to filemar every 300 ms while it is read; the newest folder goes first, a folder being read gives way and continues afterwards. A folder without media facts gets no data, so the columns show only where there are values. Both sort as text in natural order (a duration of an hour or more sorts by its hours). Were built into filemar (read for the painted rows only) until phase 23. |
| `compare` (Compare) | "Compare the two lists" (View menu; opens the second list if needed) compares the folder of the active tab with the folder of the second list, per window, on the plugin's own thread: both folders are read from disk (not the lists' items, so hidden items count too) and matched by name (on Windows regardless of case); an item only on one side, newer, older (modification times more than 2 s apart) or different (same time but another size, or a file and a folder of one name) gets a mark – its row tinted in the mark's color and its text in the column "Compare" (sorts, groups, quick filter chip "Compare") –, folders compare by existence only, and the status bar gives the totals ("Compare: 2 only here · 1 newer", or "same contents"). It follows when either list shows another folder, the tab changes or items change (folder events), and ends when the second list closes or the command runs again. The marks are folder data, so other tabs showing one of the two folders show them too. "Select differences" (Edit menu) selects the items of the active list that are only here, newer or different. "Compare files" (context menu of files, command palette) takes two selected files – in one list, or one in each of the two lists – and compares them on a thread of the plugin's own with a cancellable status bar progress: files of different sizes are reported at once without reading; otherwise byte by byte (the message names the offset of the first difference) or, with the setting "Ask how to compare files" (off by default) and a dialog, by the SHA-256, SHA-1, MD5, SHA-384 or SHA-512 checksums of both, shown one below the other. Was built into filemar (the folder compare) until phase 23; the conflict dialog's "Compare contents" of file operations stays in filemar. |

Building and publishing (`scripts/plugins.py`, Windows and Linux; the version is the one in `plugin.toml`, its
`Cargo.toml` must say the same):

- `python scripts/plugins.py stage DIR [ID …]` – release build, each plugin unpacked into `DIR/<id>/` (manifest
  with `update_key`, library, `i18n/`), nothing in `dist/`. `scripts/build.*` stage all of them into
  `publish/plugins/`, from where the packages and installers take them. `CARGO_TARGET_DIR` is honored.
- `python scripts/plugins.py build [--notes TEXT] [--install DIR] [ID …]` – release build, then per plugin
  `dist/plugins/<id>-<version>-<os>-<arch>.zip` and the update file `dist/plugins/<id>.json` (packages of other
  targets of the same version stay in it). `--install DIR` unpacks the packages into `DIR/<id>/`, e.g.
  `$(scripts/headless.sh dir)/config/plugins` for a headless check.
- `python scripts/plugins.py publish --codeberg | --share DIR [--dry-run]` – packages first, then the update files
  merged with the published ones (Windows and Linux build on different machines), then packages of older versions
  are removed. Claude only runs `--dry-run` (same rule as pushing).

## Writing a plugin in Rust

```toml
[lib]
crate-type = ["cdylib"]

[dependencies]
filemar-plugin-api = { path = "…/crates/filemar-plugin-api" }
```

```rust
use filemar_plugin_api::{Command, Host, Invocation, MenuEntry, MenuPlace, Plugin};

struct Hello { host: Host }

impl Plugin for Hello {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        host.register_command(&Command { id: "greet", title: "Say hello", ..Command::default() }).map_err(e)?;
        // A context menu entry of selected files (no extensions: every file).
        let entry = MenuEntry { id: "greet-menu", command: "greet", ..MenuEntry::default() };
        host.register_menu_entry(&entry, MenuPlace::Files(&[])).map_err(e)?;
        Ok(Hello { host })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        let n = invocation.selection().len();
        self.host.show_status(&format!("Hello to {n} items"), false);
        Ok(())
    }
}

filemar_plugin_api::export_plugin!(Hello);
```

Marks per folder, in the way of the Git plugin (`plugins/git`):

```rust
use filemar_plugin_api::{Align, Color, Event, Events, Field, Host, Mark, Plugin};
use std::path::Path;

struct Status { host: Host }

impl Plugin for Status {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        // A field is a column of the folders where the plugin's marks show their texts in it.
        let state = Field { id: "state", title: "Git", width: 44, align: Align::Center, ..Field::default() };
        host.register_field(&Field { sort: true, group: true, filter: true, ..state }).map_err(e)?;
        host.register_mark(&Mark {
            id: "modified", column: "state", text: "M", label: "Modified",
            color: Color::rgb(0xD29922), color_name: true, ..Mark::default()
        }).map_err(e)?;
        host.subscribe(Events::FOLDER).map_err(e)?;
        Ok(Status { host })
    }

    fn event(&mut self, event: &Event<'_>) {
        let Event::Folder { folder, .. } = event else { return };
        let (host, folder) = (self.host, folder.to_string());
        // Return at once; read the folder's state on a thread of your own.
        std::thread::spawn(move || {
            let file = Path::new(&folder).join("lib.rs").to_string_lossy().into_owned();
            let _ = host.set_item_marks(&folder, &[(&file, "modified")]);
            let _ = host.set_folder_status(&folder, "Git: main");
        });
    }
}

filemar_plugin_api::export_plugin!(Status);
```

A plugin that hands `Host` to threads of its own stops and joins them in its `Drop`. A thread left running cannot
crash the host – the host keeps the plugin's library and its side of the table until it exits, and calls after
`shutdown` do nothing – but it goes on running in a plugin that is gone. A plugin turned off and on again is
initialized again in the same library, so global variables keep their values. Plugins run with the user's rights: they start programs (`git`, `mpv`) with the standard library.

A preview provider, a job with progress and Cancel, and a dialog:

```rust
use filemar_plugin_api::{
    Answer, Command, DocLine, Document, Event, FileTypes, Form, Host, Invocation, JobShow, LineStyle, MenuEntry,
    MenuPlace, Plugin, Preview, PreviewRequest,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

struct Notes { host: Host, cancelled: Arc<AtomicU64> }

impl Plugin for Notes {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        host.register_command(&Command { id: "count", title: "Count lines", ..Command::default() }).map_err(e)?;
        let entry = MenuEntry { id: "count-menu", command: "count", ..MenuEntry::default() };
        host.register_menu_entry(&entry, MenuPlace::Files(&["note"])).map_err(e)?;
        host.register_preview_provider(&FileTypes { id: "notes", extensions: &["note"] }, false).map_err(e)?;
        Ok(Notes { host, cancelled: Arc::default() })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        let (host, cancelled) = (self.host, Arc::clone(&self.cancelled));
        let files: Vec<String> = invocation.selection().map(str::to_owned).collect();
        let show = JobShow { cancellable: true, status_bar: false };
        let job = host.job_start("Counting lines", show).map_err(|e| e.to_string())?;
        std::thread::spawn(move || {
            let mut lines = 0;
            for (i, file) in files.iter().enumerate() {
                if cancelled.load(Ordering::Relaxed) == job {
                    break;
                }
                lines += std::fs::read_to_string(file).map_or(0, |t| t.lines().count());
                let (done, total) = (i as u64 + 1, files.len() as u64);
                let _ = host.job_progress(job, Some(done as f64 / total as f64), done, total, file);
            }
            let _ = host.job_end(job);
            let text = format!("{lines} lines");
            let _ = host.show_form(&Form { title: "Count lines", text: &text, ..Form::default() });
        });
        Ok(())
    }

    fn event(&mut self, event: &Event<'_>) {
        match event {
            Event::JobCancelled { job } => self.cancelled.store(*job, Ordering::Relaxed),
            Event::Dialog { .. } => self.host.info("the user read the result"),
            _ => {}
        }
    }

    // Asked on the plugin's thread: answer at once only when that is quick, else `Answer::Later` and
    // `host.answer_document(request.job, …)` from a thread of your own.
    fn preview(&mut self, request: &PreviewRequest<'_>) -> Answer<Preview> {
        let Ok(text) = std::fs::read_to_string(request.path) else { return Answer::Refused };
        let mut lines = vec![DocLine::new(LineStyle::Heading(1), "Note")];
        lines.extend(text.lines().map(|l| DocLine::new(LineStyle::Body, l)));
        Answer::Now(Preview::Document { document: Document { lines, wrap: true }, caption: String::new() })
    }
}

filemar_plugin_api::export_plugin!(Notes);
```

Selecting, a file operation and a list setting. `invoke` runs on the plugin's thread, so the blocking calls may wait
there:

```rust
use filemar_plugin_api::{
    ArchiveFormat, Command, Conflict, Event, FileOperation, Host, Invocation, JobResult, ListColumn, ListRef,
    OperationOptions, Plugin, SelectIn, SelectMode,
};
use std::path::Path;

struct Pack { host: Host }

impl Plugin for Pack {
    fn load(host: Host) -> Result<Self, String> {
        host.register_command(&Command { id: "pack", title: "Pack the pictures", ..Command::default() })
            .map_err(|e| e.to_string())?;
        Ok(Pack { host })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        let (host, folder) = (self.host, invocation.folder());
        let e = |e: filemar_plugin_api::Error| e.to_string();
        // Select the pictures of the shown folder (blocks until filemar answered; waits while the list loads).
        let within = SelectIn { list: ListRef::ACTIVE, folder: Some(folder), mode: SelectMode::Replace };
        if host.select_pattern(&within, "*.jpg;*.png").map_err(e)? == 0 {
            return Ok(());
        }
        // Compress them with filemar's engine: a file operation with its card, undoable with Ctrl+Z.
        let pictures = host.selection(&ListRef::ACTIVE).map_err(e)?.paths;
        let sources: Vec<&str> = pictures.iter().map(String::as_str).collect();
        let archive = Path::new(folder).join("pictures.tar.xz").to_string_lossy().into_owned();
        let operation =
            FileOperation::Compress { sources: &sources, archive: &archive, format: ArchiveFormat::TarXz, level: None };
        let options = OperationOptions { conflict: Conflict::KeepBoth, select: true, list: ListRef::ACTIVE };
        host.operation(&operation, &options).map_err(e)?;
        // Show the newest files first in this list.
        host.list_set_sort(&ListRef::ACTIVE, ListColumn::Modified, true).map_err(e)?;
        Ok(())
    }

    fn event(&mut self, event: &Event<'_>) {
        if let Event::JobEnded { result: JobResult::Failed, errors, .. } = event {
            self.host.show_status(&errors.join("\n"), true);
        }
    }
}

filemar_plugin_api::export_plugin!(Pack);
```

These examples are built against the SDK of API 0.9 (`api = "0.9"` in `plugin.toml`).

`crates/filemar-plugin-host/tests/fault-plugin` is a complete (test) plugin that uses the whole API: commands `ok`
(with a status message and a status bar item that counts its runs), `fail`, `crash` and `hang`, context menu
entries for `ok` (files and folders, optical drives) and `fail` (background); a column "Fault" with a mark for
`.txt` files (green names, a green dot as overlay, status bar text "Fault plugin: n text files") and a disc icon for
optical drives; a toolbar "Fault tools" (`ok`, Dialogs, Progress, Query), a command bar button "Fault", menu bar
entries (Go, Help → Fault notification), a status bar item following the selection, providers for `.fault` files
(icon, thumbnail, preview) and `.txt` files (a Properties section), four settings, a dialog chain (question → text
field → choice → message), a cancellable progress card, a query of the list, windows, clipboard and theme shown in
the status bar, "Fault navigate" (its storage folder in a new tab), "Fault copy names" (clipboard), "Fault copy to
storage" (a copy through filemar's engine, its result in the status bar) and German texts in `i18n/de.po`. API 0.4: the
"Fault" column sorts, groups and filters, `.txt` files whose name has an "e" get a second mark ("E"), and a navigation
pane section "Fault places" holds the virtual folder "Text files" (every `.txt` file of the folders shown so far, with
the "Folder" column and the marks; refreshed when a new folder is shown) and the plugin's storage folder (a dot);
`ok` is in the menu of those entries. API 0.5: the query also asks for every list's selection and selects a path,
"Fault status bar progress" (toolbar: Status bar) shows a cancellable progress in the status bar, names with an "e"
tint their rows, a column "Initial" holds each `.txt` file's first letter as a cell text (sorts, groups, filters),
and "Text files" is editable, sorts by "Initial", groups by "Fault", shows details and preselects the names with an
"e" the first time a list shows it; the command `api` makes one 0.5 call that the self-test wrote into its storage
folder and writes the answer back (`api.rs`, `api_ops.rs`), and "All files" lists a whole folder with a cell text per
item (the 100k benchmark). To try
it in filemar, build it (`cargo build --manifest-path crates/filemar-plugin-host/tests/fault-plugin/Cargo.toml`) and
put `libfilemar_fault_plugin.so`, `i18n/` and a `plugin.toml` (`api = "0.5"`, `library = "filemar_fault_plugin"`)
into a folder below `<config>/plugins/`.

## Writing a plugin in another language

Export two C functions (see `crates/filemar-plugin-api/src/abi/` for every type and rule; its rustdoc is the
reference):

```c
uint32_t filemar_plugin_api_version(void);                       // (major << 16) | minor
const FmPluginApi *filemar_plugin_init(const FmHostApi *host);   // null: did not start
```

- Strings are `FmStr { const uint8_t *ptr; size_t len; }`, UTF-8, not NUL-terminated, borrowed for the call.
- Lists (`FmStrList`) and pixels (`FmIcon::rgba`) are borrowed for the call too; the host copies them.
- Every struct passed by pointer starts with `size_t size` (the host checks it covers the whole struct). So does
  every array element (`FmItem`, `FmDocLine`, …, 0.6): walk an array by its elements' `size`, not by your own
  `sizeof`, so a later version can add fields at the end; elements smaller than yours are refused.
- Data the host hands over (lists, windows, the clipboard, paths of nodes) comes through a sink callback and is
  borrowed for that call. Dialogs (`show_form`) and file operations (`op_*`, `job_start`) write an id or a job
  number and answer later with an event (`on_event`: the kind and the struct of that kind).
- filemar's requests (`children`, `read`, `preview`, …) carry a job number: return `OK` when you take one, then
  answer it – during the call or later, from any thread – with the host's answer function of that request
  (`answer_nodes`, `answer_bytes`, `answer_image`, …) or `answer_error`. Any other status ends the job unanswered.
- The host calls the plugin's functions from one thread at a time; the plugin may call the host's from any thread
  until `shutdown` returns. No call has a time limit, but a call must give a sign of life: every host function
  does, and `beat` (API 0.9) is one for long work without any – about once a second. A plugin that stays silent
  in a call is shown to the user, who waits or turns it off. Never let exceptions unwind across the ABI.

## Reference of API 0.9

Every function of the two tables, with its name in the Rust SDK and the version that brought it. The C types, flags
and every rule of a call are in the rustdoc of `crates/filemar-plugin-api/src/abi/`. A call marked *replaced* still
serves plugins built for 0.8 and will be removed once filemar's own plugins are ported (then `API_MINOR_MIN` becomes
9); a plugin of 0.9 uses the call named there.

Status codes (`FmStatus`, SDK `Error`): `OK`, `INVALID_ARGUMENT` (refused by the host without asking filemar),
`NOT_FOUND` (no such window, tab, list, node, job, contribution …), `UNSUPPORTED` (this filemar, platform or node
type cannot do it), `FAILED` (the plugin's log says why), `DEADLOCK` (a read of the plugin's own node on the thread
of its calls), `CANCELLED` (the job a read serves was cancelled).

### The plugin's functions (`FmPluginApi`, SDK `Plugin`)

The host calls them from one thread at a time; each must return quickly. Requests and operations answer during the
call or later from any thread (SDK `Answer`); a null function is a request the plugin does not answer.

| Function | SDK | Since | What |
|---|---|---|---|
| `filemar_plugin_api_version` | `export_plugin!` | 0.1 | exported: the API version the library was built for |
| `filemar_plugin_init` | `Plugin::load` | 0.1 | exported: registers the contributions and returns the table (null: did not start) |
| `invoke` | `invoke` | 0.1 | runs one of the plugin's commands (`FmInvocation`: command, folder, selection, focused item) |
| `shutdown` | `Drop` | 0.1 | the last call: stop every thread of the plugin |
| `event` | `event` | 0.2 | *replaced* by `on_event`: an event as one struct for every kind (`FmEvent`) |
| `provide` | `provide` | 0.3 | *replaced* by the requests about nodes and files: providers and virtual folders of 0.8 |
| `children` | `children` | 0.9 | the children of a container → `answer_nodes` in batches or `answer_message` |
| `describe` | `describe` | 0.9 | what a node says about itself → `answer_description` |
| `resolve` | `resolve` | 0.9 | the node a typed address names → `answer_address` |
| `stat` | `stat` | 0.9 | one node as it is now → `answer_nodes` with it |
| `read` | `read` | 0.9 | bytes of what a node holds → `answer_bytes` |
| `write` | `write` | 0.9 | bytes into a node → `answer_done` |
| `activate` | `activate` | 0.9 | a double click or Enter on nodes (`CAN_ACTIVATE`) → `answer_done` |
| `search` | `search` | 0.9 | the nodes below a container matching a text (`CAN_SEARCH`) → `answer_nodes` |
| `rename` | `rename` | 0.9 | another name for a node (`CAN_RENAME`) → `answer_address` |
| `delete` | `delete` | 0.9 | removes nodes, into the plugin's trash or for good (`CAN_DELETE`) → `answer_done` |
| `create` | `create` | 0.9 | a new node in a container (`creates`) → `answer_address` |
| `transfer` | `transfer` | 0.9 | copies or moves nodes inside their root (`CAN_COPY`, `CAN_MOVE`) → `answer_done` |
| `icon` | `icon` | 0.9 | the icon of a file type → `answer_image` |
| `thumbnail` | `thumbnail` | 0.9 | the thumbnail of a file or node → `answer_image` |
| `preview` | `preview` | 0.9 | the preview of a file, folder or node → `answer_image` or `answer_document` |
| `properties` | `properties` | 0.9 | the rows of a Properties section → `answer_rows` |
| `viewer` | `viewer` | 0.9 | what a file's own tab shows → `answer_text` or `answer_document` |
| `save` | `save` | 0.9 | writes the text edited in a file's tab → `answer_done` |
| `on_event` | `event` | 0.9 | an event: its kind (`EVENT_*`) and the struct of that kind |

### The host's functions (`FmHostApi`, SDK `Host`)

Callable from any thread until `shutdown` returns. "Blocks" means: waits for filemar's answer, however long it takes.

**General**

| Function | SDK | Since | What |
|---|---|---|---|
| `api_major`, `api_minor` | `api_version` | 0.1 | the host's API version (fields of the table) |
| `log` | `log`, `error`, `warn`, `info` | 0.1 | a line in the plugin's log (Settings → Plugins; errors and warnings also on stderr) |
| `storage_dir` | `storage_dir` | 0.1 | the plugin's own folder for its data, kept across updates |
| `language` | `language` | 0.1 | filemar's language (a BCP 47 tag) |
| `app_version` | `app_version` | 0.2 | filemar's version |
| `translate` | `translate` | 0.3 | a text in filemar's language from the plugin's catalog |
| `plugin_id` | `plugin_id` | 0.4 | the plugin's id from its manifest |
| `unregister` | `unregister` | 0.1 | removes one of the plugin's contributions by id |
| `subscribe` | `subscribe` | 0.2 | the events the plugin wants (`EVENT_FOLDER` … `EVENT_JOB_PROGRESS`) |
| `beat` | `beat` | 0.9 | a sign of life during long work without other host calls |
| `show_status` | `show_status` | 0.2 | a short text in the status bar (as an error for `LOG_ERROR` / `LOG_WARN`) |
| `notify` | `notify` | 0.3 | a card at the lower right for 6 s |

**Commands, menus, buttons, status bar**

| Function | SDK | Since | What |
|---|---|---|---|
| `register_command` | `register_command` | 0.1 | a command: id, title, description, default shortcut |
| `register_menu_item` | `register_menu_item` | 0.1 | *replaced* by the per-place calls below: a context menu entry with `MENU_*` targets |
| `register_file_menu_item` | `register_menu_entry` + `MenuPlace::Files` | 0.9 | an entry of the context menu of selected files (extensions) |
| `register_folder_menu_item` | `MenuPlace::Folders` | 0.9 | an entry of the context menu of selected folders |
| `register_background_menu_item` | `MenuPlace::Background` | 0.9 | an entry of the context menu of a folder's background |
| `register_drive_menu_item` | `MenuPlace::Drives` | 0.9 | an entry of the context menu of drives (drive kinds) |
| `register_sidebar_menu_item` | `MenuPlace::Sidebar` | 0.9 | an entry of the context menu of navigation pane entries |
| `register_node_menu_item` | `MenuPlace::Nodes` | 0.9 | an entry of the context menu of the plugin's nodes (node types) |
| `register_menu_bar_item` | `register_menu_bar_item`; 0.9: `MenuPlace::MenuBar` | 0.3 | an entry of a menu bar menu (0.9: may name a `parent`) |
| `register_menu` | `register_menu` | 0.9 | a menu of the plugin's own: a submenu or a button's drop-down, nested up to 8 deep |
| `register_dropdown_item` | `MenuPlace::Dropdown` | 0.9 | an entry of a button's drop-down |
| `register_button` | `register_button` | 0.3 | a button of the command bar or of a toolbar (0.9: `menu`, a drop-down) |
| `register_toolbar` | `register_toolbar` | 0.3 | a toolbar of the plugin's own below the command bar |
| `register_status_item` | `register_status_item` | 0.3 | an item at the right of the status bar that runs a command |
| `set_status_item` | `set_status_item` | 0.3 | changes a status bar item's text and tooltip (paced by the host) |

**Lists of real folders: columns, marks, icons, folder data**

| Function | SDK | Since | What |
|---|---|---|---|
| `register_column` | `register_column` | 0.2 | *replaced* by `register_field` (a field is a column where it has values or marks) |
| `register_mark` | `register_mark` | 0.2 | a mark: text in a field's column, color, name color, tinted row, icon, overlay |
| `register_icon` | `register_icon` | 0.2 | an icon image (RGBA up to 256 × 256; 0.9: again with another size or `dark` adds an image) |
| `set_drive_icon` | `set_drive_icon` | 0.9 | the drives of some kinds are shown with a registered icon (0.8: `FmIcon::drive_kinds`) |
| `set_folder_data` | `set_folder_data` | 0.2 | *replaced* by the three calls below: marks, cells and status of a folder at once |
| `set_item_marks` | `set_item_marks` | 0.9 | the marks of a folder's items (full paths or nodes' paths) |
| `set_item_values` | `set_item_values` | 0.9 | the values of a folder's items for one of the plugin's fields |
| `set_folder_status` | `set_folder_status` | 0.9 | the status bar text while the folder is shown |
| `clear_folder_data` | `clear_folder_data` | 0.2 | removes the plugin's data of one folder or of all |

**Providers (requests about files)**

| Function | SDK | Since | What |
|---|---|---|---|
| `register_provider` | `register_provider` | 0.3 | *replaced* by the per-kind calls below: a provider of any kind, asked with `provide` |
| `register_icon_provider` | `register_icon_provider` | 0.9 | icons of file types, asked with `icon` |
| `register_thumbnail_provider` | `register_thumbnail_provider` | 0.9 | thumbnails, asked with `thumbnail` |
| `register_preview_provider` | `register_preview_provider` | 0.9 | previews (also of folders), asked with `preview` |
| `register_properties_provider` | `register_properties_provider` | 0.9 | a Properties section with a title (also for folders), asked with `properties` |
| `register_viewer_provider` | `register_viewer_provider` | 0.9 | a file's own tab, asked with `viewer` and `save` |
| `answer_image` | `answer_image` | 0.9 | an icon, a thumbnail or a preview that is an image |
| `answer_document` | `answer_document` | 0.9 | a preview that is a document, or a read-only tab |
| `answer_rows` | `answer_rows` | 0.9 | the rows of a Properties section |
| `answer_text` | `answer_text` | 0.9 | the text a file's tab shows (editable or not, a caption) |

**Nodes**

| Function | SDK | Since | What |
|---|---|---|---|
| `register_node_type` | `register_node_type` | 0.9 | what a node is: label, icon, overlay, container, role, capabilities, `creates` |
| `register_field` | `register_field` | 0.9 | one kind of value: title, kind, column look, sort / group / filter |
| `register_profile` | `register_profile` | 0.9 | how a level is shown and what filemar offers around it |
| `register_root` | `register_root` | 0.9 | where a hierarchy starts: title, scheme, separator, node type, profile, cache |
| `node_path` | `node_path` | 0.9 | the path string of an address (does not block) |
| `node_address` | `node_address` | 0.9 | the address a path names; `NOT_FOUND` for real paths (does not block) |
| `nodes_changed` | `nodes_changed` | 0.9 | children of a container added, changed or removed, applied in place |
| `description_changed` | `description_changed` | 0.9 | what a container says about itself changed |
| `get_held_nodes` | `held_nodes` | 0.9 | the containers whose children a list shows or filemar holds (blocks) |
| `register_node_section` | `register_node_section` | 0.9 | a navigation pane section showing the children of a node |
| `answer_nodes` | `answer_nodes` | 0.9 | children in batches (`done` with the last), the node of a `stat`, search matches |
| `answer_message` | `answer_message` | 0.9 | a text instead of children, with a command button; ends the job |
| `answer_description` | `answer_description` | 0.9 | the answer of `describe` |
| `answer_address` | `answer_address` | 0.9 | the answer of `resolve`, `rename` and `create` |
| `answer_bytes` | `answer_bytes` | 0.9 | the answer of `read` (at most 16 MiB, `end`) |
| `answer_done` | `answer_done` | 0.9 | the answer of `write`, `save`, `activate`, `delete`, `transfer` |
| `answer_error` | `answer_error` | 0.9 | any request failed: why, shown to the user |
| `read` | `read`, `read_for` | 0.9 | bytes of any file, real or a node of any plugin (blocks) |
| `register_virtual_folder` | `register_virtual_folder`, `virtual_path` | 0.4 | *replaced* by roots: a folder of real paths the plugin lists |
| `register_sidebar_section` | `register_sidebar_section` | 0.4 | *replaced* by `register_node_section` |
| `set_sidebar_entries` | `set_sidebar_entries` | 0.4 | *replaced* by `register_node_section` and `nodes_changed` |

**Jobs and file operations**

| Function | SDK | Since | What |
|---|---|---|---|
| `job_start` | `job_start` | 0.9 | work of the plugin's own as a job with a card or in the status bar |
| `job_progress` | `job_progress` | 0.9 | how far an open job is (fraction, done of total, item) |
| `job_end` | `job_end` | 0.9 | the plugin's own work is over |
| `job_cancel` | `job_cancel` | 0.9 | cancels a file operation the plugin asked for (blocks) |
| `op_copy`, `op_move` | `operation` + `FileOperation::Copy` / `Move` | 0.9 | copies / moves items into a folder |
| `op_copy_as` | `FileOperation::CopyAs` | 0.9 | copies each item to a full path of its own |
| `op_rename` | `FileOperation::Rename` / `RenameMany` | 0.9 | renames one item or many as one undo step |
| `op_trash`, `op_delete` | `FileOperation::Trash` / `Delete` | 0.9 | to the trash / for good (filemar asks first) |
| `op_compress`, `op_extract` | `FileOperation::Compress` / `Extract` | 0.9 | zip, tar, tar.gz, tar.xz, tar.zst / every format filemar reads |
| `op_new_folder`, `op_new_file` | `FileOperation::NewFolder` / `NewFile` | 0.9 | a folder / an empty file at a full path |
| `op_link`, `op_symlink` | `FileOperation::Link` / `Symlink` | 0.9 | shortcuts on Windows, symbolic links on Linux / symbolic links |
| `op_restore`, `op_empty_trash` | `FileOperation::Restore` / `EmptyTrash` | 0.9 | restores items of the trash / empties it (asks first) |
| `op_set_attributes` | `FileOperation::SetAttributes` | 0.9 | attributes and times of items |
| `file_operation` | `file_operation` | 0.3 | *replaced* by the `op_*` functions: every operation in one struct |
| `cancel_operation` | `cancel_operation` | 0.5 | *replaced* by `job_cancel` |
| `progress_start`, `progress_update`, `progress_end`, `progress_cancelled` | the same | 0.3 | *replaced* by `job_start`, `job_progress`, `job_end` and `EVENT_JOB_CANCELLED` |
| `undo`, `redo` | `undo`, `redo` | 0.5 | Ctrl+Z / Ctrl+Y on a window's undo stack (blocks) |

**Dialogs, settings, secrets**

| Function | SDK | Since | What |
|---|---|---|---|
| `show_form` | `show_form` | 0.9 | a dialog of any controls; the answer is `EVENT_DIALOG` |
| `dialog_field_error` | `dialog_field_error` | 0.9 | the plugin's verdict below a control of an open dialog |
| `dialog_state` | `dialog_state` | 0.9 | busy, error or close for a dialog that stays open |
| `define_setting` | `define_setting` | 0.9 | a setting on the plugin's page, described as a control |
| `get_setting`, `set_setting` | `setting`, `setting_bool`, `set_setting` | 0.3 | reads / stores a setting's value |
| `secret_set`, `secret_get`, `secret_delete` | the same | 0.9 | a value in the user's credential store (blocks) |
| `show_dialog` | `show_dialog` | 0.3 | *replaced* by `show_form` |
| `register_setting` | `register_setting` | 0.3 | *replaced* by `define_setting` |

**Information**

| Function | SDK | Since | What |
|---|---|---|---|
| `get_list` | `list` | 0.3 | a list of files: folder, items, selection, focused item (blocks) |
| `get_node_list` | `node_list` | 0.9 | a list of nodes: nodes with types, values and chains, its fields (blocks) |
| `get_selection`, `get_selections` | `selection`, `selections` | 0.5 | the selection of one list / of every list (blocks) |
| `get_windows` | `windows` | 0.3 | every window with its tabs and groups (blocks) |
| `get_commands` | `commands` | 0.5 | filemar's commands as the command palette shows them (blocks) |
| `get_trash` | `trash` | 0.5 | the items of the trash (blocks) |
| `get_theme` | `theme` | 0.3 | the theme's colors |
| `get_clipboard`, `set_clipboard` | `clipboard`, `set_clipboard` | 0.3 | text and files of the clipboard |

**Actions, tabs, lists, selecting**

| Function | SDK | Since | What |
|---|---|---|---|
| `navigate` | `navigate` | 0.3 | shows a folder or a node (current list, new tab, new window, second list; an item to select); a file a viewer shows opens its tab (0.8) |
| `open` | `open` | 0.3 | opens a file with its program, a folder in the list, activates a node (0.9) |
| `open_with` | `open_with` | 0.5 | filemar's Open with dialog for a file or a node of a file's role |
| `refresh` | `refresh` | 0.3 | lists showing a folder or container read it again |
| `run_command` | `run_command` | 0.5 | runs one of filemar's commands in a window (blocks) |
| `start_search` | `start_search` | 0.5 | searches a list in the folder, subfolders or contents |
| `show_properties` | `show_properties` | 0.5 | the Properties of files or nodes |
| `show_preview` | `show_preview` | 0.5 | pins a file or node in quick look or the preview pane |
| `open_terminal`, `terminal_send` | the same | 0.5 | a terminal tab, panel or the system's terminal / text to a tab's shell |
| `set_favorite` | `set_favorite` | 0.5 | a favorite folder, file, pinned entry or node (0.9), on or off |
| `window_action` | `window_action` | 0.5 | focuses or closes a window (blocks) |
| `tab_activate`, `tab_close`, `tab_pin` | the same | 0.9 | one tab action each (blocks) |
| `tab_group`, `tab_group_new`, `group_rename` | the same | 0.9 | a tab into a group, out of it, into a new one; renames a group (blocks) |
| `list_set_view`, `list_set_sort`, `list_set_grouping`, `list_set_filter` | the same | 0.9 | one list setting each (blocks) |
| `tab_action` | `tab_action` | 0.5 | *replaced* by the tab and list calls above |
| `select_items`, `select_pattern` | the same | 0.9 | selects by paths (with the item to focus) / by name patterns (blocks) |
| `select_all`, `select_none`, `select_invert` | the same | 0.9 | all, none, the inverse (blocks) |
| `select` | `select` | 0.3 | *replaced* by the `select_*` calls above |

**Surfaces and canvases**

| Function | SDK | Since | What |
|---|---|---|---|
| `register_surface` | `register_surface` | 0.9 | a view, a preview pane page or a navigation pane pane with nodes, widgets or a canvas |
| `surface_set_value` | `surface_set_value` | 0.9 | a control's value in every window |
| `surface_set_enabled` | `surface_set_enabled` | 0.9 | a control on or off |
| `surface_set_error` | `surface_set_error` | 0.9 | an error below a control (buttons off meanwhile) |
| `canvas_present` | `canvas_present` | 0.9 | the display list a canvas shows, in one window or every window |
| `canvas_transform` | `canvas_transform` | 0.9 | pans and zooms a named transform of the shown list |
| `canvas_image` | `canvas_image` | 0.9 | hands over (or removes) an image of the canvas by id |

### Events

`on_event` brings the kind and the struct of that kind; SDK `Plugin::event` brings `Event`. Kinds marked
"subscribe" come only after `subscribe`; the others always come.

| Kind | SDK `Event::` | Since | When |
|---|---|---|---|
| `EVENT_FOLDER` (subscribe) | `Folder` | 0.2 | a list shows a real folder, it is refreshed, or items in it changed (names of the changed items) |
| `EVENT_SELECTION` (subscribe) | `Selection` | 0.3 | a list's selection rests: the count, paths up to 10,000, the focused item |
| `EVENT_TAB` (subscribe) | `Tab` | 0.3 | a window shows another tab |
| `EVENT_THEME`, `EVENT_LANGUAGE` (subscribe) | `Theme`, `Language` | 0.3 | the theme or the language changed |
| `EVENT_APP` (subscribe) | `App` | 0.3 | filemar started (right after subscribing) or is exiting |
| `EVENT_JOB_PROGRESS` (subscribe) | `JobProgress` | 0.9 | a file operation of the plugin made progress |
| `EVENT_DIALOG` | `Dialog` | 0.3 | a dialog closed: the button and the values of its controls |
| `EVENT_DIALOG_CHANGED` | `DialogChanged` | 0.9 | the user changed a live control |
| `EVENT_SETTING` | `Setting` | 0.3 | the user changed one of the plugin's settings |
| `EVENT_JOB_CANCELLED` | `JobCancelled` | 0.9 | a job was cancelled, or nobody waits for a request any more |
| `EVENT_JOB_PAUSED`, `EVENT_JOB_RESUMED` | `JobPaused`, `JobResumed` | 0.9 | the user paused / resumed a job on its card |
| `EVENT_JOB_ENDED` | `JobEnded` | 0.9 | a file operation of the plugin ended: result and errors |
| `EVENT_NODE_RELEASED` | `NodeReleased` | 0.9 | no list shows or holds a container's children any more |
| `EVENT_SURFACE_SHOWN`, `EVENT_SURFACE_HIDDEN` | `SurfaceShown`, `SurfaceHidden` | 0.9 | a surface starts showing in a window (or beside another folder) / shows nowhere |
| `EVENT_SURFACE_CHANGED` | `SurfaceChanged` | 0.9 | the user changed a control of a widget surface |
| `EVENT_SURFACE_BUTTON` | `SurfaceButton` | 0.9 | the user pressed a button of a widget surface: the values of every control |
| `EVENT_SURFACE_SELECTION` | `SurfaceSelection` | 0.9 | the selection of a node surface or a canvas rests |
| `EVENT_CANVAS_POINTER_DOWN`, `_UP`, `_MOVE` | `CanvasPointerDown`, `CanvasPointerUp`, `CanvasPointerMove` | 0.9 | mouse buttons and moves over a canvas: position, buttons, modifiers, hit id, clicks |
| `EVENT_CANVAS_WHEEL` | `CanvasWheel` | 0.9 | the wheel or touchpad over a canvas |
| `EVENT_CANVAS_KEY_DOWN`, `_KEY_UP` | `CanvasKeyDown`, `CanvasKeyUp` | 0.9 | keys while a canvas has the keyboard and filemar has no shortcut for them |
| `EVENT_CANVAS_SIZE` | `CanvasSize` | 0.9 | a canvas's size and scale in a window |
| `EVENT_CANVAS_FOCUS`, `EVENT_CANVAS_VISIBILITY` | `CanvasFocus`, `CanvasVisibility` | 0.9 | a canvas got or lost the keyboard / started or stopped showing in a window |
| `EVENT_CANVAS_MOTION` | `CanvasMotion` | 0.9 | whether changes should show at once instead of animating |
| `EVENT_OPERATION`, `EVENT_OPERATION_PROGRESS` | `Operation`, `OperationProgress` | 0.3, 0.5 | *replaced* by `EVENT_JOB_ENDED` and `EVENT_JOB_PROGRESS` |
| `EVENT_PROGRESS` | `ProgressCancelled` | 0.3 | *replaced* by `EVENT_JOB_CANCELLED` |

## Crashes and the heartbeat

Starting the host is a handshake: filemar starts the process and waits for its connection and its `Hello` (build
and token) for at most 5 s (`HostConfig::connect`) – before the connection stands there is nothing to ask –, then
answers `Welcome`; a host that reads anything else first ends. A host that cannot connect ends with an error, and
filemar reports why (`Stopped`). Each plugin confirms its start the same way: `Loaded` with success or the reason
it did not start.

After that nothing has a time limit: a load, a command, an event, an unload and a query of a plugin take as long
as they take. Instead, filemar asks for a heartbeat while the host owes an answer (`client::Heartbeat`: a `Ping`
every second, answered by a `Pong`). A plugin answers a request by having called any host function since the last
one (`beat` does nothing else), by not running a call, or by waiting in the host's code for filemar (a query, the
credential store, a file) – so a call that waits for another plugin never counts against the one that waits. The
`Pong` names the plugins that ran a call through the whole interval without a sign of life. After 5 unanswered
requests in a row (`plugin_heartbeat_misses` in the settings file, not in the settings window) filemar shows a bar
in every window: "The plugin “X” is not responding." with **Wait** and **Turn off**. Wait: the bar goes and comes
again after as many more unanswered requests. Turn off: the plugin's host process is ended and started again without
the plugin, which is disabled (`Hung`). The bar goes by itself when the plugin answers again. The shared host
process, when it does not answer the pings at all, gets the same bar ("The plugins are not responding.", **Wait** /
**Restart plugins**); for a process of a plugin's own (`process = "own"`) it is that plugin's bar. While a plugin
does not respond, provider calls for it (icons, thumbnails, previews, properties) end without an answer instead of
holding up their workers; jobs wait on and are cancelled by whoever started them.

Every host process – the shared one and each of a plugin's own – is watched, restarted and stopped on its own;
a crash or a hang of one ends only its plugins (`HostLost` names them), the others run on. When the shared process
dies, the plugins with a request in flight are the suspects: a single suspect is disabled at once; with several,
each gets a strike and two strikes disable. A crash on a plugin's own thread outside any call has no suspect; the
process is just restarted. In a process of its own the plugin is the only suspect, in a call or not. After three
restarts within a minute a process stays off until the plugin list changes (`Stopped` names its plugins). filemar
gets all of this as `client::HostEvent`s (`HostLost`, `Disabled`, `NotResponding`, `Responding`, `Stopped`, …) and
removes the contributions of the plugins concerned. The query numbers filemar sees carry the generation of the
process that asked, so replies find their process. An empty plugin list ends every host process (waiting until they
are gone) and is answered with one `Idle`.

## Shipping

`filemar-plugin-host` ships next to `filemar` in every package (Windows ZIP, Linux tarball and release ZIP,
AppImage under `usr/bin/`, `.deb` in `/usr/bin`); `install.sh` installs both. filemar's own plugins ship with them
(`plugins/<id>/` next to the program in the ZIPs and the tarball, `usr/lib/filemar/plugins/` in the AppImage and
the `.deb`; `install.sh` puts them into `<prefix>/lib/filemar/plugins`, `install.ps1` into `plugins\` next to
`filemar.exe`). The self-update replaces all of them together (the manifest lists the host under `companions` and
the plugins' files under `plugin_files`): a host of another build is refused by the handshake. Build both with `cargo build` at the workspace root (or `-p filemar -p
filemar-plugin-host`); `cargo run -p filemar` builds only filemar.

## Tests

`cargo test -p filemar-plugin-host`: unit tests, the runtime with SDK plugins linked into the test (columns, marks,
icons, events, folder data; a plugin of another API version is refused; API 0.3 with filemar's side played by the
test: UI contributions, queries answered while the plugin waits, actions, providers, the events that answer dialogs,
settings and progress), `tests/own_process.rs` (plugins in processes of their own: crashes and hangs end only
their process, queries across processes, one `Idle`, a plugin moved into a process of its own), and
`tests/host_process.rs` with the real host process and the fault plugin (built into
`target/tmp/fault-plugin` by the test itself: commands `ok`, `crash`, `hang`, a folder event answered from the
plugin's thread, queries answered through `PluginHost::reply`, a preview through `ProviderClient`, the exit event
before the host ends; a storage folder named `crash-on-load` / `hang-on-load` fails while loading; a hanging call
and a hanging load are reported as not responding, waited for and given up on, and `busy` – three seconds in one
call with `beat` – is not reported).
`runtime/api05_tests.rs` checks every 0.5 call, field and refusal of the host; the other `runtime/*_tests.rs`
check those of 0.9 (forms, nodes, streams, requests about files, jobs and the re-cut calls, operations on nodes,
levels, surfaces, canvases).

filemar's side of 0.5 is checked by the self-test group `plugins` (`crates/filemar/src/bench/checks/plugins*.rs`,
`FILEMAR_BENCH_ONLY=plugins`, headless on Linux with `scripts/headless.sh run`): it installs the fault plugin into a
temporary config (`FILEMAR_BENCH_FAULT`, else `target/fault-plugin/debug/`) and drives the API through its `api`
command – every `OP_*` on a temporary folder, the selection modes (also `navigate` followed by `select`), tab
actions, `run_command`, the status bar progress, tinted rows and cells, the "Text files" preselection and defaults,
Delete there with the refresh, Ctrl+Z / redo – and logs the 100k benchmarks (listing a 100k virtual folder with cell
texts, selecting all its paths and a pattern) and own memory against the 100 MB budget.

API 0.9 is checked by the same group with the test fixture `crates/filemar-plugin-host/tests/vfs-plugin` (its own
workspace, never shipped; `FILEMAR_BENCH_VFS`, else `target/vfs-plugin/debug/`, run in a host process of its own;
`bench/checks/plugins_vfs*.rs`). It uses the whole of 0.9: a form with every kind of control, live checks and a form
that stays open while it connects, stored secrets; the root `memfs://` (the file set: late batches, a message,
100,000 nodes, typed addresses, nodes changed in place, descriptions, profiles per container, deeper nodes,
progress, a preselection) with streams (reads and writes in chunks, a node type that cannot seek, a cancelled read,
`read` of real files and nodes); `memdb://` (node types and fields of its own); providers of every kind for
`.vfsdoc` files; the re-cut calls (jobs, a file operation, folder data in parts, the ways of selecting, tab and list
calls, a list read as nodes, node menu entries, a node section); `memlook://` (icons with several images,
overlays, children per place, previews of nodes); `memops://` (activate, search, rename, delete, create, copy and
move); `memxfer://` (copies between real folders and nodes, Resume, times, opened in programs and written back);
`memui://` (a profile that decides commands, menus, buttons and status bar items); `memsurf://` (node views, a
widget view with an editor and a button, a navigation pane tree, a preview pane page) and `memcanvas://` (canvases
with hit areas and input). The self-test also notes the throughput of streams and copies through nodes.
`scripts/test.sh --groups plugins` runs formatting, clippy, the tests, the build and this group in one go.
