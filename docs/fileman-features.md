<!--
Copied unchanged from FileMan (`../fileman/FEATURES.md`, commit 6d7ce24, FileMan 0.22).
filemar implements every feature listed here, for Windows and Linux; the product name is always "filemar".
Windows-only features get a Linux counterpart or are offered on Windows only, see PLAN.md §1.2.
To update: copy the new FileMan FEATURES.md over the part below this comment and adjust the commit above.

filemar goes beyond this list (kept here, not in the copied text, so a new copy does not lose it):
- Redo (Ctrl+Y, also Ctrl+Shift+Z; Edit menu) for every undoable operation; a partly failed undo can be redone for
  the part it reverted.
- Undo also covers new files, links, restoring from the trash, attribute changes, compressing and extracting.
- Compressing (ZIP) and extracting run as tasks of the operations panel with progress and Cancel. The engine also
  writes tar, tar.gz, tar.xz and tar.zst; so far only plugins use these (`OP_COMPRESS`).
- Plugins (docs/plugins.md), API 0.5.
-->

# FileMan – Features

Fast, lightweight File Explorer replacement for Windows (.NET 10, WPF, Fluent design). Single EXE, no external packages.
Keyboard shortcuts: **F1** in the app. Details and build/deploy instructions: [README.md](README.md).

## Windows and session

- Multiple windows in one process (like Firefox), each with its own tabs – Ctrl+N, File → New window
- Session restore: all windows with tabs, groups and position are restored on start (can be turned off),
  also after a Windows restart ("Restart apps after signing in")
- Reopen closed window (File menu); closing the last window or Ctrl+Q exits
- Folders opened from outside open as a tab in the most recently active window; launching without a folder opens a new window
- Single instance or multiple instances (setting)
- Full screen: F11; Shift+F11 cycles window → full screen with tab bar → full screen with the current tab only
- Colored window border, resize grip in the status bar
- Tray icon (one for all windows), minimize to tray, "never exit" (keeps running in the tray), start minimized
- Start with Windows (autostart)
- Fast exit: window disappears at once, shells are terminated together, watchdog after 4 s

## Tabs

- Tabs in the title bar: Ctrl+T (new, address bar ready), Ctrl+W / Ctrl+F4 (close), Ctrl+Tab / Ctrl+Shift+Tab,
  Ctrl+1…9, middle-click opens/closes
- Reopen closed tab (Ctrl+Shift+T), duplicate tab, move tab to a new window, close other tabs / tabs to the right
- Reorder tabs by drag & drop; confirmation before closing many tabs at once
- Tabs show the folder color (tinted icon and background)
- Free space next to the tabs moves the window, double-click maximizes
- Restored tabs read their folder only when first clicked
- The tab bar slides instead of jumping; while the mouse is over it, tabs never grow (close button/chip stays under the mouse)

## Tab groups

- Add a tab to a new or existing group, remove it from its group, new tab in group
- Colored chip with the group name; one continuous line in the group color under the chip and all its tabs, members tinted
- Click on the chip collapses/expands – the tabs slide into the chip (with tab count) and back out
- Right-click on the chip: rename, color, move left/right, move to another or a new window, ungroup, close group
- Drag a group by its chip to move it as a whole – also onto another window's tab bar
- Settings → Tab groups: groups of all windows in tab bar order – create (with a new tab in the current folder), rename,
  recolor, reorder, move to another/new window, delete (tabs stay) or close with their tabs

## Tab sessions

- Tabs → Tab sessions: save the tabs of a window under a name (including groups, view, sorting, history and shells)
- Load into a new window, add to the current window, or replace its tabs (replaced tabs can be reopened)
- Update ("Save current tabs here"), rename, delete

## Views and display

- Views: Details (default), List, Tiles, medium and large icons – all virtualized (smooth with 100,000 files)
- Details: sortable, reorderable columns; show/hide columns via right-click on the header; column widths remembered
- Zoom with Ctrl+mouse wheel or Ctrl+Plus/Minus: List – Details – Tiles – medium – large icons, growing from 64 to 256 px
- Thumbnails (pictures, documents, text) – off by default, View → Show thumbnails
- Folder colors per folder (context menu "Folder color"), shown in all views, the address bar, the sidebar and the tab
- Show hidden items (Ctrl+H)
- Themes: follow Windows, Light, Dark, and color schemes Graphite, Midnight, Slate, Cyberpunk, Neon, Miami, Sand, Sage –
  switches instantly in all windows
- Language: US English or German (defaults to the Windows display language)
- Software rendering (VM/RDP) detected: flat menus without animation, animations at 20 frames/s

## Navigation

- Breadcrumb address bar with subfolder picker; edit address with Alt+D / Ctrl+L / F4
- Back / Forward / Up (Alt+Left/Right/Up), refresh (F5, Ctrl+R)
- Recently visited folders (Alt+Down)
- Quick jump (Ctrl+P / Ctrl+K): folders, tabs and commands; Ctrl+Shift+P: commands only (all menu bar commands)
- Type-ahead in every view: typing jumps to the matching item, repeating a letter cycles through matches
- Focus cycle with Tab/F6: address bar → filter → sidebar → file list → shell
- Network shares (`\\server`), This PC
- Shortcuts to folders open directly

## Sidebar

- Pinned folders (can be imported from Explorer), Favorites (files and folders, Ctrl+D), Quick access
- OneDrive personal/business, SharePoint/Teams libraries (with OneDrive status column), drives

## Network drives

- Sidebar and This PC show every mapped drive with its state; disconnected/unreachable drives are grayed out with a red X
- Checks with a 2.5 s time limit in parallel – an unreachable server never blocks; re-checked on network change and every 90 s
- Remembered drives are reconnected automatically when their server answers
- Map / disconnect network drive (Tools menu, Windows dialogs); drive context menu: Reconnect, Disconnect

## Second list (dual pane)

- Second file list on the right (Ctrl+Shift+D) with its own folder, history and drag & drop
- F5 copies, F6 moves the selection to the folder of the other list; "Copy/Move to second list" in the context menu

## File operations

- Copy / cut / paste (compatible with Explorer), drag & drop, also virtual files (RDP, Outlook attachments)
- Delete to the Recycle Bin or permanently, rename (F2), new folder (Ctrl+Shift+N), new text document, create shortcut
- Operations run in the background; "File operations" window with progress, pause/resume and cancel per operation
- Target conflicts resolved inline (Replace, Skip, Keep both, for all); errors can be selected and copied
- Undo (Ctrl+Z) for rename, move, copy, new folder and delete to the Recycle Bin
- Rename multiple (F2 with several items): search/replace (literal or regex), pattern with `{name}`, `{n}`, `{date}`,
  `{today}`, case conversion, live preview with conflict marking, one undo step
- Copy path (Ctrl+Shift+C)
- Select all, invert selection, selection rectangle with the mouse (also in Details next to the name), Ctrl extends

## Search and filter

- Filter the current folder (Ctrl+F / Ctrl+E / F3, wildcards `*` and `?`)
- Search in subfolders (Ctrl+Shift+F), results with a "Folder" column
- Full-text search (Ctrl+Shift+I): finds files containing the text, "Match" column with the first matching line;
  skips binary files, files over 50 MB and OneDrive online-only files
- Quick filters: size, date modified, files/folders only, one file type – shown as removable chips

## ZIP files

- Open ZIP files like folders (also nested), read-only
- Copying or dragging items out extracts them first
- Extract here, Extract to …, Compress to ZIP; protected against zip slip, never overwrites existing files

## Open and run

- Open via double-click/Enter, Open with …, Run as administrator, open in new tab/window, open file location
- Open in Windows Explorer, open in Windows Terminal
- Quick look (Space): images and text directly, otherwise the Windows preview handler (PDF, Office …);
  arrow keys move on through the list
- Properties: built-in dialog with file version, product, company, Authenticode signature (checked offline)
  and hash on click (compared with a hash in the clipboard)
- Folder sizes on demand (calculate folder sizes / calculate size)

## Context menu and menu bar

- Lean context menu (Open – Clipboard – Edit – Organize – Details); full Windows menu via "Show more options …"
  or Shift+right-click
- Menu bar (Alt, or always visible): File, Edit, View, Go, Tabs, Shell, Favorites, Tools, Help – contains every function

## Custom commands

- Settings → Custom commands: own programs and scripts for the selection or the current folder
- Placeholders `{path}`, `{paths}`, `{name}`, `{nameNoExt}`, `{ext}`, `{folder}`, `%VARIABLES%`; working folder,
  files/folders only, file type filter, run as administrator, once per item
- In Tools → Custom commands, optionally as toolbar button (with the program's icon) and in the context menu

## File hash and signature

- Copy hash of one or more files (context menu, Edit menu); algorithm SHA-256, SHA-1, MD5, SHA-384 or SHA-512 (setting)
- Authenticode signature of EXE/DLL/MSI/scripts in Properties

## Embedded shells

- PowerShell 7, PowerShell 5, Command Prompt – as a separate tab or split beside/below the file list (resizable)
- Multiple shells per tab, detach to a separate tab / merge, restart, close; restored together with the tabs
- Ctrl+\` shows/hides the default shell, Ctrl+Shift+\` opens it as a tab; shell follows folder changes (setting)
- Restart FileMan as administrator (tabs are kept) for elevated shells; "As different user" opens a separate console

## Settings

- Firefox-style settings: General, Tab groups, Custom commands, Shell, Windows and tray, Updates, System,
  Keyboard shortcuts, About FileMan; search box across all pages
- Replace Explorer: open folders, drives and This PC with FileMan by default
- Export / import settings (JSON)
- Settings file: `%APPDATA%\FileMan\settings.json`

## Updates

- Auto-update: checks on startup (after 20 s) and every 4 hours; notification and status bar entry
- "Update now" downloads the ZIP, verifies SHA-256 of ZIP and EXE, replaces the EXE and restarts with tabs restored
- Several update sources (network paths or https), the newest version wins; manual check in Help or About

## Diagnostics

- Benchmark and self-test mode (`FILEMAN_BENCH=<log>`, `FILEMAN_BENCH_ONLY=…`): render, exit, shell, show, settings,
  windows, fileops, commands, groups, sessions, zoom, rename, zip, search, typeahead, network
- Startup/exit timestamps (`FILEMAN_TRACE=<log>`), slow exits logged to `%LOCALAPPDATA%\FileMan\exit.log`
- Theme screenshots (`FILEMAN_THEME_SHOTS=<folder>`)
