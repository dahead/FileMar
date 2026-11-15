# TODO

Open work only. When something is done, delete its line (git keeps the history).

## Plugins

- [ ] **Server plugin (Windows and Linux):** "Connect to server" as a plugin with a root of files (API 0.9): an
  address (`smb://`, `sftp://`, `ftp://`, `dav://`), user name and password (empty: anonymous) in a plugin form
  that shows "Connecting …" and keeps the input with the reason when it fails; the share opens as the plugin's
  root. Removed from filemar; the old Linux code mounted through `gio mount` (answering its user / domain /
  password questions on stdin, `LC_ALL=C`, 60 s timeout, a second password question = wrong login, an unknown
  host key reported, "already mounted" counts as success) and found the folder with `gio info` ("local path").
  Windows needs its own way (e.g. `WNetAddConnection2` for SMB, own clients for SFTP / FTP / WebDAV).
- [ ] **Disk usage plugin (Windows and Linux):** "Disk usage …" in the Tools menu and the list's context menu as
  a plugin with a canvas (API 0.9), for the single selected folder, else the shown one. Removed from filemar; the
  old version scanned on a worker (cancelable, progress every 200 ms) into a size tree that keeps every
  subfolder but only the 24 largest files per folder (the rest summed in one "smaller files" node), skipped mount
  points and reparse points, drew a squarified treemap (Bruls, Huizing, van Wijk) three levels deep; a click on
  a folder zooms in, the path above goes back up, "Show in list" opens the zoomed folder, Esc closes.
- [ ] **Language plugin:** adds UI languages from external gettext files (`<code>.po`) next to the built-in ones.
  The core knows only its built-in catalogs (`i18n::Language` indexes them); needs an API change – propose first.
- [ ] Shared memory under streams, large images and canvas frames between filemar and a host; keep it only where it
  beats the socket on real hardware.
- [ ] Windows virtual files (FileDescriptor / FileContents) for dragging nodes out without fetching them first.
- [ ] Values of a field for the items of a real folder (`set_item_values`): group headings and filter chips show
  them in digits – format their labels by the field's kind (number, size, time) like the cells.
- [ ] Memory peak of the plugin message pump and of decoding plugin messages in the 100k root (about 61 MiB of the
  110 MiB peak on Windows): e.g. folder data in pieces.

## Bugs

- [ ] Windows: ejecting a mounted disc image fails ("Cannot remove F:\: Access is denied"); locking / dismounting
  the volume needs more rights than a user has. Explorer can eject it.
- [ ] Windows: the label of a mounted image is missing in the navigation pane ("DVD Drive (F:)" instead of its
  volume label).
- [ ] Windows: PDF in quick look stays empty on the VM (Edge's preview handler, `prevhost.exe` and WebView2 start;
  WARP).
- [ ] Drag out of filemar on X11 (GPUI's X11 backend has no drag source).
- [ ] Search results do not follow changes made by other programs in searched subfolders (only filemar's own
  operations).
- [ ] Photos larger than 42 megapixels get no thumbnail (decode budget); a JPEG decoder that scales while decoding
  would lift that.
- [ ] Windows drop target: the wrapper relies on OLE's undocumented window property `OleDropTargetInterface`
  (`crates/filemar-platform/src/windows/dnd/wrap.rs`). Without it filemar keeps GPUI's target (no virtual files).
  A complete drop target of filemar's own is only worth it if the property goes.
- [ ] **Release key:** `assets/update-key.pub` is a test key without a passphrase. Before the first public signed
  release: make the real key with a passphrase, replace the line (a build only takes updates signed with its own
  key) and run a signed update end to end (`publish.py --share`, then an older build updates).

## Tests

The next phase: every check below, batched.

### Failing or unexplained

- [ ] Self-test `fileops` "Copy a folder into itself: an error instead of an endless loop" fails on Linux (headless
  sway): the job does not end with exactly one error.
- [ ] Self-test `render` "A change of the list alone builds no bar" fails on Linux: 5 bars built in 30 frames, one
  `Root` notify during the list-only frames.
- [ ] Own memory with the 100k root stays within 100 MB when the group `plugins` runs alone (91.8 MB), not after
  `reload`, `show` and `rename` (106.2 MB): what those groups leave behind counts.
- [ ] One release run had 49.5 MB own memory right after the start instead of 14 MB (not reproduced in seven runs).
  Every figure gives freed memory back first, so a jump again means memory still in use.
- [ ] Mouse-down lost while filemar is starved of CPU (headless sway, filemar stopped 90 % of the time): the
  mouse-down of a click never arrives, the mouse-up does. Check whether the VM (WARP, slow frames) loses clicks.

### Windows (VM)

- [ ] Self-test group `plugins` (the whole of API 0.9, own host processes, surfaces, canvases).
- [ ] filemar's plugins: Git marks, Blu-ray (VLC / mpv), Tags (column, dots, the root and its navigation pane
  section, tag lists of real files), Dupes (search, the result root, Select, Delete); installing plugin packages.
- [ ] File nodes: Enter and Open with (the system's dialog), the write-back after a save in Notepad, a drag of nodes
  into Explorer, the read-only copy removed with the temporary folder at exit.
- [ ] Moving to another drive, USB stick plugged in and ejected, pasting from the RDP host, Outlook attachments, IME,
  AltGr, run as administrator, `\\server` share lists, network change, Snap layouts on hover.
- [ ] Explorer drops with Shift / Ctrl, onto a folder or a tab; Pause / Resume / Cancel on an operation card; cmd and
  Git Bash shells.
- [ ] Packaging (`deploy.ps1`), WinHTTP update download, named pipes without time limits (a silent client keeps one
  of 8 places).
- [ ] Memory: the self-test measures mimalloc's committed memory on Windows (108.4 MB at the end of the release
  self-test, about 57 MB of it free blocks), resident pages on Linux. Measure Windows like Linux (working set of
  mimalloc's regions), try `mi_collect(true)` first, then measure again.

### Linux

- [ ] Clipboard with GNOME / KDE, the tray; drag and drop with Nautilus / Dolphin on Hyprland.
- [ ] Eject / mount with a real removable drive; tags on FAT / exFAT.
- [ ] AppImage, `.deb` and the Codeberg upload.

### Real hardware

- [ ] The performance targets (`scripts/bench.sh` / `bench.ps1`, self-test), Windows and Linux.
- [ ] The 100k level of a plugin root (debug build in the headless sway: 372 ms, own memory 93.8 MB).
- [ ] Throughput of the plugin socket (self-test "stream over the socket, 256 MiB" with chunks of 256 KiB, 1 MiB,
  4 MiB); set `stream::CHUNK` by it.
- [ ] Copy through the file operations into and out of a node (self-test "copy through the file operations,
  256 MiB"; debug build in the headless sway: 632 and 867 MiB/s).
- [ ] A canvas frame with 20,000 elements (< 4 ms); move the conversion of large images (`canvas_image`, RGBA to the
  GPU's order on the UI thread) to a worker if it shows.
- [ ] **Soak test:** the self-test in a loop for hours; own memory must stay flat.

### Real display

- [ ] A look at what the self-test checks only as state: node icons with link arrow and overlays in every view, node
  trees in the navigation pane, pictures in documents, Properties of a node, "Waiting for <plugin> …", operation
  cards with Pause and Resume, the conflict card, inline "New", drag badges, the plugin's buttons, drop-downs and
  submenus, favorite nodes, surfaces (node view with columns, editor, preview pane pages) and canvases (blocks,
  selection frame, tooltips, faded icon and image).
