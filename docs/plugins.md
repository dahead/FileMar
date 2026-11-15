# Plugins

filemar plugins are native libraries (`.dll` on Windows, `.so` on Linux) with a C ABI. They run in a separate
process, `filemar-plugin-host`, never inside filemar: a crashing plugin takes down only the host, filemar
restarts it, disables the plugin that caused it and loads the others again. A plugin that stops responding is
shown to the user, who waits or turns it off. Plugins run with the user's full rights.

Status: in development. API version **0.8**; the host also runs plugins built for an older minor of the same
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
`navigate` to such a file opens its tab, so a plugin can offer it in the context menu. filemar's own plugins Git, Blu-ray, File tags and the Duplicate finder (below) are done.

| Version | Adds |
|---|---|
| 0.1 | commands, context menu entries, log, storage folder, language |
| 0.2 | `show_status`, `subscribe` + `FmPluginApi::event` (folder events), `register_column`, `register_mark`, `set_folder_data` / `clear_folder_data`, `register_icon` (drive icons), `FmMenuItem::drive_kinds` |
| 0.3 | `register_button` / `register_toolbar`, `register_menu_bar_item`, `register_status_item` / `set_status_item`, `FmMark::icon` / `overlay`, `register_provider` + `FmPluginApi::provide`, `register_setting` / `get_setting` / `set_setting`, `show_dialog`, `get_list` / `get_windows` / `get_theme` / `get_clipboard`, `set_clipboard`, `navigate`, `select`, `refresh`, `open`, `file_operation`, `notify`, `progress_*`, `translate`, `app_version`; events `EVENT_SELECTION`, `EVENT_TAB`, `EVENT_THEME`, `EVENT_LANGUAGE`, `EVENT_APP` and the answers `EVENT_DIALOG`, `EVENT_OPERATION`, `EVENT_PROGRESS`, `EVENT_SETTING` |
| 0.4 | `FmColumn::flags` (`COLUMN_SORT`, `COLUMN_GROUP`, `COLUMN_FILTER`), several marks per item in `FmFolderData`, `register_sidebar_section` / `set_sidebar_entries`, `register_virtual_folder` + `PROVIDER_FOLDER` / `DATA_ITEMS` (`FmProvideRequest::argument`, `FmProvided::items`), `MENU_OWN_ENTRIES`, `plugin_id` |
| 0.5 | `FmListRef` (`PANE_*`) for `get_list`, `select` and the tab calls; `FmItem::path` / `group`; `get_selection` / `get_selections`, `get_commands`, `get_trash`; `FmSelect` (`SELECT_*` modes and items, `folder`, `focus`); `FmFileOperation` with every `OP_*`, `CONFLICT_*`, `OPF_SELECT`, `ARCHIVE_*` and `FmAttributes`; `cancel_operation`, `undo`, `redo`, `EVENT_OPERATION_PROGRESS`; `tab_action` (`TAB_*`), `window_action` (`WINDOW_*`); `run_command`, `start_search`, `show_properties`, `open_with`, `open_terminal`, `terminal_send`, `set_favorite`, `show_preview`; `PROGRESS_STATUS_BAR`; `FmFolderData` cells; `MARK_TINT_ROW`; `FmVirtualFolder` `VIRTUAL_EDITABLE`, sort, group by and view; `FmProvideRequest::reason` (`PROVIDE_FIRST` / `PROVIDE_REFRESH`), `FmProvided::selected`; `EVENT_SELECTION` for every list (tab, pane, focused item); `FmTabInfo` pinned, group id, view, kind |
| 0.7 | `PROVIDER_VIEWER` (a file's own tab), `DATA_TEXT` with `TEXT_EDITABLE` and `TEXT_MAX_BYTES` (`FmProvided::text`, `flags`), `PROVIDE_SAVE` with `FmProvideRequest::text` and the answers `DATA_SAVED` / `DATA_ERROR`; `TAB_KIND_FILE` |
| 0.8 | `navigate` (`NAV_CURRENT`, `NAV_NEW_TAB`) with the path of a file that a running viewer provider shows opens the file's own tab, or activates the tab already showing it |
| 0.6 | array elements start with `size` and are walked by it (`elements`); `FmItem::bytes`, `FmTrashItem::bytes` (were `size`); `FmSidebarEntry::color_dark`; `FOLDER_CHANGED` names the changed items in `paths`; `EVENT_SELECTION` carries the count in `value` and paths only up to `EVENT_PATHS_MAX`; the last of several dialog buttons is the cancel button; `translate` keeps only translations (an untranslated text comes back as the argument itself); calls after `shutdown` do nothing |

## Crates

| Crate | What |
|---|---|
| `filemar-plugin-api` | The public API: `abi` (the C ABI, `#[repr(C)]`) and a safe Rust SDK (`Plugin`, `Host`, `export_plugin!`). No dependencies; every plugin links it. |
| `filemar-plugin-host` | The host binary (`runtime`: loads libraries with `libloading`, one thread per plugin, implements `FmHostApi`; `host_api` with the plugin's registry, translations, queries and actions; `provide` copies providers' answers), filemar's side (`client`: `PluginHost`, supervisor, blame, `ProviderClient` and `Replier` for other threads), `manifest` and the internal IPC `protocol` (`data`: what the messages carry). |

## In filemar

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
api = "0.8"                 # plugin API the plugin is built for (major.minor)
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
| `tags` (File tags) | Colored tags stored in the files themselves, so they travel with renames, moves and copies: on Linux the extended attribute `user.xdg.tags` (the freedesktop convention, comma-separated – shared with other tools such as Dolphin), on Windows an NTFS stream of that name (writing it keeps the item's modification time). "Tags …" in the context menu of files and folders lists every tag – ✓ when all selected items have it, – when some do – and toggles the picked one (added to the items that lack it; removed when all have it), or makes a new tag (name, then color). The "Tags" column shows an item's tags in their colors and sorts, groups and filters (a quick filter chip "Tags"); a dot in the first tag's color sits on the item's icon in every view. The worker reads the tags of every folder a list shows (only folders with tagged items get data, so the column and chip show only there); when the watcher names the items that changed, only those are read again. The navigation pane section "Tags" lists "All tagged items" and each tag (with its number of items) – virtual folders with the "Folder" column, listed from an index in the plugin's storage folder (`index.tsv`; the attributes stay the truth: listed items are read again, and items that lost their tags or are gone drop out); their entries' menu has "New tag …", "Rename tag …", "Change tag color …" and "Delete tag …" (the last two rewrite every file the index knows to have the tag; a progress card from 200 files). Tags found in files that are not defined yet are added in gray. The first start defines the eight color tags (named in filemar's language). A file system without attributes (FAT, exFAT, some network shares) cannot hold tags: the status bar says so. Tags definitions in `tags.tsv`. |
| `bluray` (Blu-ray) | A disc icon for optical drives (navigation pane and This PC) and "Play with mpv" / "Play with VLC" in their context menu – only for the players found when it loads (`PATH` incl. the Flatpak exports `io.mpv.Mpv` / `org.videolan.VLC`; on Windows also `Program Files\mpv`, `Program Files\VideoLAN\VLC` and the user's `Programs`). A Blu-ray (`BDMV`) starts as `mpv bd:// --bluray-device=<drive>` / `vlc bluray:///<drive>`, a video DVD (`VIDEO_TS`) as `dvd://` (VLC's address percent-encoded); another disc gets a message. The disc is looked at and the player started on the plugin's own thread, so a disc that spins up does not hold up the command. |
| `dupes` (Duplicate finder) | "Find duplicates" (command bar button, context menu of files, folders and a folder's background, Tools menu) searches the selected folders and files, or the shown folder, on its own thread with a cancellable status bar progress: files of the same size, then the same XXH3-128 checksum of the first 64 KiB, then the same bytes, compared whole (each file once against the first file of every class; up to 4 threads each stage), so no checksum collision makes two files duplicates. Pseudo file systems below a searched folder (Linux `/proc`, `/sys`, `/dev`, the document portal, …) are not entered. Hard links of one file count once, links are not followed. Settings: smallest size (KB), hidden items, names to skip (wildcards). The result is the editable virtual folder "Duplicates" (new tab, or its tab activated): grouped by the column "Duplicate group" (cell text "Group 3 · 2 × 1.5 MB", most wasted space first), sorted by date; Delete works there and files that are gone drop out. It is kept in `result.txt` in the storage folder. "Select duplicates …" (Edit menu, in that folder) selects all copies but one per group: keep the oldest, the newest, the shortest path, or – after a search of several folders – the files in one of them. |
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
use filemar_plugin_api::{Command, Host, Invocation, MenuItem, MenuTargets, Plugin};

struct Hello { host: Host }

impl Plugin for Hello {
    fn load(host: Host) -> Result<Self, String> {
        host.register_command(&Command { id: "greet", title: "Say hello", ..Command::default() })
            .map_err(|e| e.to_string())?;
        host.register_menu_item(&MenuItem {
            id: "greet-menu", command: "greet", targets: MenuTargets::ITEMS, ..MenuItem::default()
        }).map_err(|e| e.to_string())?;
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

Marks per folder (API 0.2), in the way of the Git plugin (`plugins/git`):

```rust
use filemar_plugin_api::{Align, Color, Column, Event, Events, FolderData, Host, Mark, Plugin};

struct Status { host: Host }

impl Plugin for Status {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        host.register_column(&Column { id: "state", title: "Git", width: 44, align: Align::Center, ..Column::default() })
            .map_err(e)?;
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
            let marks = [("lib.rs", "modified")];
            let _ = host.set_folder_data(&FolderData { folder: &folder, marks: &marks, status: "Git: main" });
        });
    }
}

filemar_plugin_api::export_plugin!(Status);
```

A plugin that hands `Host` to threads of its own stops and joins them in its `Drop`. A thread left running cannot
crash the host – the host keeps the plugin's library and its side of the table until it exits, and calls after
`shutdown` do nothing – but it goes on running in a plugin that is gone. A plugin turned off and on again is
initialized again in the same library, so global variables keep their values. Plugins run with the user's rights: they start programs (`git`, `mpv`) with the standard library.

Buttons, a provider, a dialog and progress (API 0.3):

```rust
use filemar_plugin_api::{
    Button, Command, Dialog, DocLine, Document, Event, Host, Invocation, LineStyle, Plugin, ProvideRequest, Provided,
    Provider, ProviderKind,
};

struct Notes { host: Host }

impl Plugin for Notes {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        host.register_command(&Command { id: "count", title: "Count lines", ..Command::default() }).map_err(e)?;
        host.register_button(&Button { id: "count-button", command: "count", label: "Count", ..Button::default() })
            .map_err(e)?;
        let preview = Provider { id: "notes", kind: ProviderKind::Preview, extensions: &["note"], ..Provider::default() };
        host.register_provider(&preview).map_err(e)?;
        Ok(Notes { host })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        let host = self.host;
        let files: Vec<String> = invocation.selection().map(str::to_owned).collect();
        std::thread::spawn(move || {
            let progress = host.progress_start("Counting lines", true);
            let mut lines = 0;
            for (i, file) in files.iter().enumerate() {
                if host.progress_cancelled(progress) {
                    break;
                }
                lines += std::fs::read_to_string(file).map_or(0, |t| t.lines().count());
                host.progress_update(progress, Some((i + 1) as f32 / files.len() as f32), file);
            }
            host.progress_end(progress);
            let text = format!("{lines} lines");
            let _ = host.show_dialog(&Dialog::Message { title: "Count lines", text: &text, error: false });
        });
        Ok(())
    }

    fn event(&mut self, event: &Event<'_>) {
        if let Event::Dialog { .. } = event {
            self.host.info("the user read the result");
        }
    }

    fn provide(&mut self, request: &ProvideRequest<'_>) -> Option<Provided> {
        let text = std::fs::read_to_string(request.path).ok()?;
        let mut lines = vec![DocLine::new(LineStyle::Heading(1), "Note")];
        lines.extend(text.lines().map(|l| DocLine::new(LineStyle::Body, l)));
        Some(Provided::Document { document: Document { lines, wrap: true }, caption: String::new() })
    }
}

filemar_plugin_api::export_plugin!(Notes);
```

A sortable, filterable column, a navigation pane section and a virtual folder (API 0.4), in the way of a tag plugin:

```rust
use filemar_plugin_api::{
    Color, Column, Host, Plugin, ProvideRequest, Provided, ProviderKind, SidebarEntry, SidebarSection, VirtualFolder,
};

struct Tags { host: Host }

impl Plugin for Tags {
    fn load(host: Host) -> Result<Self, String> {
        let e = |e: filemar_plugin_api::Error| e.to_string();
        let column = Column { id: "tags", title: "Tags", sort: true, group: true, filter: true, ..Column::default() };
        host.register_column(&column).map_err(e)?;
        host.register_virtual_folder(&VirtualFolder { id: "tag", title: "Tags", ..VirtualFolder::default() })
            .map_err(e)?;
        host.register_sidebar_section(&SidebarSection { id: "tag-list", title: "Tags" }).map_err(e)?;
        let red = host.virtual_path("tag", "Red");
        let entry = SidebarEntry { label: "Red", path: &red, color: Color::rgb(0xE5484D), ..SidebarEntry::default() };
        host.set_sidebar_entries("tag-list", &[entry]).map_err(e)?;
        Ok(Tags { host })
    }

    fn provide(&mut self, request: &ProvideRequest<'_>) -> Option<Provided> {
        (request.kind == ProviderKind::Folder).then(|| {
            // Look the tag up in an index kept in memory: the call must return quickly.
            let paths = vec![format!("/home/me/{}.txt", request.argument)];
            Provided::Items { status: format!("{} files", paths.len()), paths }
        })
    }
}

filemar_plugin_api::export_plugin!(Tags);
```

Selecting, a file operation and a tab action (API 0.5). `invoke` runs on the plugin's thread, so the blocking calls
may wait there:

```rust
use filemar_plugin_api::{
    ArchiveFormat, Command, Conflict, Event, FileOperation, Host, Invocation, ListColumn, ListRef, OperationOptions,
    OperationResult, Plugin, Select, SelectItems, SelectMode, TabAction,
};

struct Pack { host: Host }

impl Plugin for Pack {
    fn load(host: Host) -> Result<Self, String> {
        host.register_command(&Command { id: "pack", title: "Pack the pictures", ..Command::default() })
            .map_err(|e| e.to_string())?;
        Ok(Pack { host })
    }

    fn invoke(&mut self, invocation: &Invocation<'_>) -> Result<(), String> {
        let host = self.host;
        let folder = invocation.folder();
        // Select the pictures of the shown folder (blocks until filemar answered; waits while the list loads).
        let select = Select {
            list: ListRef::ACTIVE,
            folder: Some(folder),
            mode: SelectMode::Replace,
            items: SelectItems::Pattern("*.jpg;*.png"),
            focus: None,
        };
        let matched = host.select(&select).map_err(|e| e.to_string())?;
        if matched == 0 {
            return Ok(());
        }
        // Compress them with filemar's engine: a file operation with its card, undoable with Ctrl+Z.
        let pictures = host.selection(&ListRef::ACTIVE).map_err(|e| e.to_string())?.paths;
        let sources: Vec<&str> = pictures.iter().map(String::as_str).collect();
        let archive = format!("{folder}/pictures.tar.xz");
        let operation =
            FileOperation::Compress { sources: &sources, archive: &archive, format: ArchiveFormat::TarXz, level: None };
        let options = OperationOptions { conflict: Conflict::KeepBoth, select: true, list: ListRef::ACTIVE };
        host.file_operation(&operation, &options).map_err(|e| e.to_string())?;
        // Show the newest files first in this tab.
        let sort = TabAction::SetSort { column: ListColumn::Modified, descending: true };
        host.tab_action(&ListRef::ACTIVE, &sort).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn event(&mut self, event: &Event<'_>) {
        if let Event::Operation { result: OperationResult::Failed(errors), .. } = event {
            self.host.show_status(errors, true);
        }
    }
}

filemar_plugin_api::export_plugin!(Pack);
```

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
- Data the host hands over (lists, windows, the clipboard) comes through a sink callback and is borrowed for that
  call; dialogs, file operations and progress cards return an id and answer later with an event.
- The host calls the plugin's functions from one thread at a time; the plugin may call the host's from any thread
  until `shutdown` returns. No call has a time limit, but a call must give a sign of life: every host function
  does, and `beat` (API 0.9) is one for long work without any – about once a second. A plugin that stays silent
  in a call is shown to the user, who waits or turns it off. Never let exceptions unwind across the ABI.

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
`runtime/api05_tests.rs` checks every 0.5 call, field and refusal of the host.

filemar's side of 0.5 is checked by the self-test group `plugins` (`crates/filemar/src/bench/checks/plugins*.rs`,
`FILEMAR_BENCH_ONLY=plugins`, headless on Linux with `scripts/headless.sh run`): it installs the fault plugin into a
temporary config (`FILEMAR_BENCH_FAULT`, else `target/fault-plugin/debug/`) and drives the API through its `api`
command – every `OP_*` on a temporary folder, the selection modes (also `navigate` followed by `select`), tab
actions, `run_command`, the status bar progress, tinted rows and cells, the "Text files" preselection and defaults,
Delete there with the refresh, Ctrl+Z / redo – and logs the 100k benchmarks (listing a 100k virtual folder with cell
texts, selecting all its paths and a pattern) and own memory against the 100 MB budget.
