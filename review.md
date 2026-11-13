# Open findings

Open findings of the code review of 2026-11-12 and of the first Windows run (2026-11-13, VM). Only what is still
open is listed; each point was checked against the code on 2026-11-13. What is fixed is in the git history.

## Windows run (2026-11-13)

- **Eject of a mounted disc image fails:** "Cannot remove F:\: Access is denied. (os error -2147024891)". The lock /
  dismount of the volume needs more rights than a user has for a mounted image; Explorer ejects it.
- **The label of a mounted image is missing** in the navigation pane ("DVD Drive (F:)" instead of "FILEMAR_BD").
- **The address bar takes "This PC" as a relative path** (`C:\Windows\This PC`) instead of the virtual folder.
- **HRESULTs shown as OS codes** ("os error -2147024894" for a folder that cannot be read, eject): turn every
  `windows::core::Error` into an `io::Error` through `windows/files.rs` `win32_error`.
- **PDF in quick look stays empty** on the VM (Edge's preview handler, `prevhost.exe` and WebView2 start; WARP); not
  investigated.
- Manual checklist texts (`scripts/manual-checks.psd1`): 21 needs other names (two results of the same name stop at
  Explorer's "Replace or Skip"); 28 and 42 say to turn on "Show thumbnails" / "Shell follows folder" first (off by
  default).
- In the settings, Tab walks the page list item by item before it reaches the page's controls.

## Self-test

- The `render` check "A change of the list alone builds no bar" fails on Linux: 5 bars built in 30 frames, one
  `Root` notify during the list-only frames (every bar observes `Root`).
- One release run of three failed the memory budget (own memory 49.5 MB right after the start instead of 14 MB,
  122.8 MB with the 100k virtual folder); the cause was not found.

## File operations and archives

- **Drops from other programs move within one drive.** GPUI does not pass on which effects the source allows, so a
  source that only offers a copy (a viewer, a mail attachment's temporary file) loses its file.
  `crates/filemar/src/drop.rs:154`
- **Real folders with an archive ending count as archives** (`backup.zip/`): only the name is checked, so the folder
  and everything below it is read-only, takes no drops and is not watched. `crates/filemar/src/archive.rs:22`
- **Case-only renames fail on case-insensitive file systems under Linux** (FAT, exFAT, NTFS mounts): "already
  exists". `crates/filemar/src/list/rename.rs:130`, `crates/filemar-core/src/rename/execute.rs:51`
- Copy engine: the tree is walked twice (totals, then the copy); set-id bits and the owner are not copied; a
  replacement needs room for a new file in the target folder.
- Archives: a ZIP stores no links (reported); a read error in the middle of a file ends the compression.
- Sizes are the apparent size; hard links count once per name.
- "Extract to" takes the typed text as it is: a relative path lands in the process' working folder, `~` is not
  expanded. `crates/filemar/src/app/ops_view.rs:225`

## File list, panes and tabs

- **A calculated folder size turns into 0** when the watcher reports the folder item as changed: its metadata is set
  again with size 0 while it still counts as measured (mostly Windows). `crates/filemar-core/src/listing/changes.rs:72`,
  `crates/filemar/src/list/folder_sizes.rs:72`
- **A rename in progress is discarded** when the watcher reloads the whole folder; a rubber band or a press in
  progress is reset as well. `crates/filemar/src/list/nav.rs:246`
- **The preview and the hash in Properties open named pipes**: selecting a FIFO blocks a worker for good.
  `crates/filemar/src/preview/load.rs:153`, `crates/filemar-core/src/hash.rs:115`
- **A file path in the address bar is opened as a folder** (an error) instead of showing its folder with the file
  selected. `crates/filemar/src/app/address.rs:74`, `crates/filemar/src/list/nav.rs:45`
- **Tab sessions:** "Add" and "Replace" do not bring back the session's shells; "Replace" closes pinned tabs and
  running shells without the close question. `crates/filemar/src/app/tab_sessions.rs:51`
- **Tab menus and the palette address tabs by index** taken when they opened; a tab that closes meanwhile shifts
  them. A tab drag subtracts without a check. `crates/filemar/src/tabs/menu.rs:15`, `crates/filemar/src/tabs/drag.rs:123`
- **A snapshot's address is used as its version**: two updates without a render in between can leave stale drive
  rows or a stale "unreachable" state. `crates/filemar/src/sidebar/mod.rs:161`, `crates/filemar/src/list/unreachable.rs:27`
- A zoomed preview image keeps panning after the button is released outside the preview.
  `crates/filemar/src/preview/image_view.rs:159`
- The navigation pane's menu offers Cut and Delete for the user folders (Home, Documents, Desktop); keyboard focus in
  the pane is not scrolled into view. `crates/filemar/src/app/side_row_menu.rs:161`
- "Copy hash" cannot be cancelled and one unreadable file discards all hashes. `crates/filemar/src/list/custom.rs:27`

## Terminal

- **A terminal cannot be closed while its input is blocked:** input, resize and "end" share one thread; a large
  paste into a program that does not read blocks it in `write_all`. `crates/filemar/src/terminal/io.rs:81`
- Characters outside Latin (Cyrillic, Greek, CJK, emoji) are shaped one by one: one shaping call and one string per
  character for every changed row. `crates/filemar/src/terminal/view.rs:310`
- Zero-width characters are dropped: names in decomposed form lose their accents.
  `crates/filemar-core/src/terminal/perform.rs:120`

## Performance

- The subfolder picker and the address completion read a full listing (metadata of every entry) on GPUI's shared
  background pool, where an unreachable server blocks threads. `crates/filemar/src/nav/picker.rs:38`,
  `crates/filemar/src/app/address.rs:101`
- The search builds a path per hit (`folder.join`). `crates/filemar/src/list/search.rs:225`
- Thumbnailers are polled every 15 ms, which adds that delay to every thumbnail.
  `crates/filemar-platform/src/linux/thumbnailers.rs:17`
- The network monitor reads all locations every 90 s and throws most away. `crates/filemar/src/network.rs:16`
- The watcher's limit of 20,000 entries counts repeats: a file written continuously forces full reloads.
  `crates/filemar/src/watch.rs:212`
- Photos larger than 42 megapixels get no own thumbnail (decode budget); a decoder that scales JPEGs while decoding
  would lift that.

## Smaller points

- Untranslated texts: "The original location is taken", "Not found in the trash", "… already exists".
  `crates/filemar-platform/src/trash.rs:80`, `crates/filemar-platform/src/trash.rs:132`
- German texts: "Extract" is "Entpacken" in the commands and "Extrahieren" in its dialog; "file operations" is
  "Dateivorgänge" and twice "Dateioperationen"; several texts are joined from fragments, which fixes the word order.
- `columns.dedup()` removes only neighboring duplicates; `folder_views` grows with every folder a view was chosen in.
  `crates/filemar-core/src/settings.rs:407`
- `FolderSizeCache` is used by its test only. `crates/filemar-core/src/folder_sizes.rs:62`
- The overlay scroll bar of dialogs and settings cannot be dragged or clicked; a slider follows the pointer only while
  it is over the slider. `crates/filemar/src/widgets/scroll.rs`, `crates/filemar/src/widgets/slider.rs`
- A window at exactly (0, 0) counts as "position unknown" and is not restored there (not checked again).
- `Command::get` and the keymap index panic for a command that is not in the table; no test walks the parametrized
  variants. `crates/filemar/src/commands/mod.rs:273`
- If the worker for a plugin change cannot be started, the page stays at "Applying the change …" for good.
  `crates/filemar/src/plugins/manage.rs:95`
- The drop target wrapper (Windows) relies on OLE's undocumented window property `OleDropTargetInterface`.
- `install.sh`'s uninstall does not undo "Open folders with filemar" or the autostart entry (`install.ps1` does).
- `deploy.ps1` finds the version only when it is the first key of `[workspace.package]`; `dhat_top.py` names
  `heap_profile.rs`, which does not exist.
- Duplicate finder: files over 32 KiB are compared at 8 places of 4 KiB, the rest rests on XXH3-128 (not made to
  resist crafted files); a full comparison before a permanent delete would be the strict variant. Searching `/`
  reads pseudo file systems.
