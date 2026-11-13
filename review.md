# Code review of filemar (2026-11-12)

State reviewed: the working tree on top of commit `5655441`. This review replaces the partial ones of 2026-11-11 and
of the morning of 2026-11-12; their findings were checked again and are included.

**Coverage is complete.** Every code file of the repository was read file by file: all crates, the four plugins, the
tools, the scripts, the tests and the self-test – 600 files, 94,700 lines (see [Coverage](#coverage)). The Windows
code was read only: it cannot be built or run on this Linux machine. Findings marked **(run)** were reproduced with a
test run on Linux; all others are derived from reading the code. Where a finding depends on GPUI, the pinned GPUI
source (`a95da07`) was read for it and the finding says so.

The last section, [Order of work](#order-of-work), proposes how to work the findings off across all crates.

## Reported by the user, cause found in the source

- **Windows: a maximized window cannot be restored** (not run; GPUI's Windows code read). The caption buttons stop the
  mouse-down event, so GPUI's own handling of the maximize button – which toggles (`SW_NORMAL` when maximized, else
  `SW_MAXIMIZE`, `gpui_windows/src/events.rs:1141`) – never starts (`events.rs:1078` returns early for a handled
  press). The click handler calls `window.zoom_window()` instead, which on Windows only ever maximizes
  (`gpui_windows/src/window.rs:929`, `ShowWindowAsync(SW_MAXIMIZE)`); it toggles on X11 and Wayland only. A double
  click on the title bar is restored by the system and maximized again by the same call; the status bar's double click
  maximizes only. The window is "always maximized" because that state is saved and restored at every start.
  Until it is fixed: Win+Down, dragging the title bar down, or right-click on the title bar → Restore.
  `crates/filemar/src/app/title_bar.rs:115`, `crates/filemar/src/app/title_bar.rs:58`,
  `crates/filemar/src/app/frame.rs:101`, saved in `crates/filemar/src/app/chrome.rs:112`, restored in
  `crates/filemar/src/windows/open.rs:56`

## Reproduced with a test run

Run on 2026-11-12 against `filemar-core` (a scratch program), in a pseudo terminal with bash, and with git:

1. **A folder name can run commands in the embedded terminal.** `cd_command` only refuses line breaks. A folder named
   `x<Ctrl+C> touch /tmp/pwned #` makes bash drop the `cd` line at the control character and run the rest – the file
   was created in the test. Needs "Terminal follows folder" (or a shell tab) and navigating into such a folder, e.g.
   from an extracted archive. PowerShell: the typographic quotes `’ ‘ ‚ ‛` end a `'…'` string, so
   `x’; calc; ‘` does the same there (not run). `crates/filemar-core/src/terminal/shell.rs:32`
2. **Copying a named pipe hangs the operation for good.** `File::open` on a FIFO blocks until a writer comes;
   cancelling does not help (the job was still running after cancel). Devices such as `/dev/zero` are copied without
   end. `crates/filemar-core/src/file_ops/copy.rs:33`, `crates/filemar-core/src/file_ops/transfer.rs:263`
3. **One unreadable file aborts a whole archive.** Compressing a folder with one file without read permission fails
   with "Permission denied" and deletes the archive; file operations elsewhere go on and report. Symbolic links and
   special files are left out without a message. `crates/filemar-core/src/archive/compress.rs:121`
4. **One unknown value resets all settings.** `theme = "Aurora"` (a newer version, a typo) makes the whole
   `settings.toml` fall back to the defaults – favorites, shortcuts, custom commands are gone after the next save
   (a copy stays as `settings.bad`). Only `columns` tolerates unknown names. `crates/filemar-core/src/settings.rs:375`,
   `crates/filemar-core/src/store.rs:41`
5. **Archive paths are matched case-insensitively.** Extracting `Readme` from a tar that also holds `README` writes
   both files; folders `a/` and `A/` merge. `crates/filemar-core/src/archive/mod.rs:67`
6. **Folder sizes count pseudo files.** `/proc` measures 140,737,480,043,491 bytes (128 TB, `kcore`). Disk usage and
   folder sizes use the apparent size, follow no file system boundary and count hard links once per name.
   `crates/filemar-core/src/folder_sizes.rs:35`, `crates/filemar-core/src/disk_usage.rs:92`
7. **Showing a folder of a repository can run a program (Git plugin).** The plugin runs `git status` in every shown
   folder below a `.git` entry. Run with the plugin's exact arguments and environment in scratch repositories
   (git 2.56.1): each of these three entries of the repository's own `.git/config` started the program it names.
   - `core.fsmonitor` – not any more with `-c core.fsmonitor=false` in front.
   - A clean filter (`filter.<name>.clean` plus `.gitattributes`), for a file whose time differs from the index, as
     every file of an unpacked archive does. `core.fsmonitor=false` does not stop it; overriding the driver on the
     command line (`-c filter.<name>.clean=`) does. The drivers a repository defines can be listed without running
     anything (`git config --get-regexp`).
   - `core.sshCommand`, when the repository names a promisor remote and an object is missing: git fetches it on
     demand. `GIT_NO_LAZY_FETCH=1` stops it.

   An extracted archive or a USB stick holding such a `.git` folder is enough – git's `safe.directory` only refuses
   repositories owned by other users. Submodules get a `git status` of their own with their own configuration (not
   run). `plugins/git/src/worker.rs:19`, `plugins/git/src/worker.rs:125`

Run on 2026-11-11, code unchanged:

8. **Replace empties the file when source and target are the same file** (hard link, symlink or junction path): empty
   file, no error. `crates/filemar-core/src/file_ops/copy.rs:45`
9. **Copying loses the permissions on Linux.** 755 becomes 644, a folder 700 becomes 755, a key 600 becomes 644.
   `crates/filemar-core/src/file_ops/copy.rs:56`, `crates/filemar-core/src/file_ops/transfer.rs:276`
10. **A replaced read-only file becomes writable for everyone** (444 becomes 666); the same happens before deleting,
    which hits the remaining name of a hard link. `crates/filemar-core/src/file_ops/copy.rs:86`
11. **Symbolic links to files are copied as regular files**; broken links cannot be copied.
    `crates/filemar-core/src/file_ops/transfer.rs:258`
12. **Cancelling or a read error while replacing deletes the target.** The old file is gone and the new one is not
    there. `crates/filemar-core/src/file_ops/copy.rs:49`

## Crashes

- **Rubber band in a folder whose items change.** `Selection::apply_band` copies the selection saved at mouse down
  with `copy_from_slice`; that panics when the lengths differ. The selection is resized while the band is active by
  streamed batches of a folder still loading, by search hits arriving, by a new file the watcher reports and by a
  finished reload. Dragging a band in a large folder that is still loading, or in Downloads while a download ends,
  ends filemar at the next mouse move. With Ctrl the band also indexes the saved selection out of range.
  `crates/filemar/src/list/selection.rs:146`, resized in `crates/filemar/src/list/receive.rs:121`,
  `crates/filemar/src/list/nav.rs:200`, `crates/filemar/src/list/search.rs:182`

## Security

- **Sockets without access control on Linux.** Single instance, peers and the plugin host use abstract sockets that
  every local user can connect to and can bind first.
  - Another user who binds `filemar-<user>.sock` first gets the victim's command lines; the victim's filemar never
    opens a window. `crates/filemar-platform/src/instance.rs:42`
  - A connection that sends nothing blocks the single-instance thread for good; every later start of filemar hangs
    waiting for its acknowledgment. The peer thread has the same loop. `crates/filemar-platform/src/instance.rs:29`,
    `crates/filemar-platform/src/peers.rs:34`
  - Peer requests are not authenticated: another user can read the window titles and open tabs in the victim's
    window; a forwarded `--open-file` opens a file with its application. `crates/filemar/src/runner/peers.rs:92`,
    `crates/filemar/src/runner/outside.rs:21`
  - The plugin host socket takes the first connection. Its name and the secret token are arguments of the host
    process, readable by every user in `/proc`. Whoever connects first with them is the plugin host and may start
    file operations and type into terminals. `crates/filemar-plugin-host/src/client/session.rs:24`
- **The Git plugin runs git in folders the user only looks at** – see item 7 above. Decided on 2026-11-12: the
  plugin keeps working in every repository, without a list of trusted ones. Package 0.7 of the plan therefore closes
  the three ways that were run, and submodules, on git's command line and in its environment. What remains: git does
  not promise to be safe in a repository of unknown origin, so a later git version can open a way this list does not
  know.
- **Updates are not signed**, of filemar and of plugins. The checksums come from the same server as the package; a
  web manifest may also name an `http://` address, a local path or a UNC path (`\\server\share`, which sends the
  user's login there). curl runs without `--proto =https`. `crates/filemar-core/src/update/mod.rs:118`,
  `crates/filemar-core/src/update/mod.rs:206`, `crates/filemar/src/plugins/package.rs:186`,
  `crates/filemar-platform/src/linux/update.rs:26`
- **Temporary folders in the shared temp folder.** Items opened or copied from archives are extracted to
  `/tmp/filemar-zip-<id>` and `/tmp/filemar-nested/<hash>` with default permissions and are never deleted: private
  files stay readable for other users. `filemar-nested` has a fixed, predictable name another user can create first.
  Virtual files on Windows go to `%TEMP%\filemar-virtual` and stay too. `crates/filemar/src/archive.rs:41`,
  `crates/filemar/src/archive.rs:89`, `crates/filemar-platform/src/windows/dnd/virtual_files.rs:40`
- **Batch files get unquoted arguments (Windows).** A custom command whose program resolves to a `.cmd` or `.bat`
  (`code` becomes `code.cmd`) gets its arguments quoted only when they hold a space or a quote. A path with `&`,
  `^`, `%` or parentheses and no space (`C:\R&D\x.txt`) is split by cmd.exe and the rest runs as a command.
  `crates/filemar-platform/src/windows/shell.rs:59`, `crates/filemar-platform/src/windows/shell.rs:105`
- **Thumbnailers run without a sandbox (Linux).** With thumbnails on, the desktop's thumbnailers run on every file
  shown, also in Downloads; Nautilus wraps them in bwrap. `crates/filemar-platform/src/linux/thumbnailers.rs:119`

## Bugs

### File operations and archives (core)

- **A folder can be copied into itself through a link.** The check is by path text only; a target reached through
  a symlink or junction into the source copies without end until the path is too long.
  `crates/filemar-core/src/file_ops/transfer.rs:74`
- **Copies drop extended attributes (Linux) and alternate data streams (Windows).** `copy_file` is a read/write loop
  of its own that carries over the times and the read-only flag only; nothing in `crates/` touches extended
  attributes. A cross-volume move is a copy plus a delete, so it drops them too. Explorer and `cp --preserve=xattr`
  keep them. This breaks the Tags plugin's promise (below). `crates/filemar-core/src/file_ops/copy.rs:26`
- **Hidden files on Windows.** Replacing a hidden or system file opens it with `CREATE_ALWAYS`, which Windows refuses
  when the attributes differ; copies lose the hidden and system attributes and the creation time (only read-only is
  kept). `crates/filemar-core/src/file_ops/copy.rs:38`
- **Extracting is incomplete on Linux.** Executable bits are lost, symbolic and hard links in tar archives are left
  out silently, names with `:` or `\` are skipped. `crates/filemar-core/src/archive/tar.rs:22`,
  `crates/filemar-core/src/archive/extract.rs:162`
- **"Extract here" leaves an empty folder** when the archive cannot be read (no undo entry for it).
  `crates/filemar-core/src/archive/extract.rs:148`
- **Folders with an archive ending count as archives.** A real folder `backup.zip` and everything below it is
  read-only, takes no drops and is not watched: only the name is checked. `crates/filemar/src/archive.rs:22`
- **Case-only renames fail on case-insensitive file systems under Linux** (FAT, exFAT, NTFS mounts): "already
  exists". `crates/filemar-core/src/rename/execute.rs:53`, `crates/filemar/src/list/rename.rs:133`
- **Disk usage and folder sizes skip cloud folders (Windows).** OneDrive roots are reparse points; the search asks
  `DirReader::enter_link` for them, these two never do, so OneDrive counts as empty.
  `crates/filemar-core/src/disk_usage.rs:95`, `crates/filemar-core/src/folder_sizes.rs:38`
- **Texts without a translation** (not passed through `t`): `crates/filemar-core/src/file_ops/transfer.rs:129`,
  `crates/filemar-platform/src/trash.rs:36`, `crates/filemar-platform/src/trash.rs:44`,
  `crates/filemar-core/src/naming.rs:104`. Every text that is passed to `t` / `tf!` has a German entry (778 literals
  and the 169 labels of the command table, checked by script; all 1,037 German entries were read).

### File list and operations (app)

- **Files dragged in from other programs are moved.** Within one drive the default effect is move; GPUI does not
  pass on which effects the source allows. A source that only offers a copy (a viewer, a mail attachment's
  temporary file, an archive tool) loses its file. `crates/filemar/src/drop.rs:153`,
  `crates/filemar/src/drop.rs:233`
- **The drive list for "move or copy" is read once.** It is cached per process at the first drag; a stick mounted
  later counts as part of `/` on Linux, so dragging to it moves instead of copies. `crates/filemar/src/drop.rs:104`
- **Hidden selection.** Filtering or turning hidden items off keeps the selection of items that are no longer
  shown: the status bar says "10 selected" while commands act on the visible ones only.
  `crates/filemar/src/list/mod.rs:405`, `crates/filemar/src/list/show.rs:102`
- **Calculated folder sizes turn into "0 KB".** When the watcher reports a folder item as changed, its metadata is
  set again with size 0 while the item still counts as measured (mostly Windows, which reports a subfolder's write
  time). `crates/filemar/src/list/folder_sizes.rs:52`, `crates/filemar-core/src/listing/changes.rs:73`
- **A rename in progress is discarded** when the watcher reloads the whole folder; a rubber band or a press in
  progress is reset as well. `crates/filemar/src/list/nav.rs:246`
- **Thumbnails go stale.** The cache key is folder, name and size, without the modification time; an overwritten
  image shows the old picture until the restart, also after F5. `crates/filemar/src/icons/mod.rs:281`
- **"No thumbnail" is never tried again** and such entries are never evicted, so the table grows with every file
  shown. `crates/filemar/src/icons/mod.rs:174`
- **"Terminal follows folder" types into whatever runs.** Only full-screen programs are left alone; a Python prompt,
  an ssh session or a password prompt gets the `cd` line. `crates/filemar/src/terminal/mod.rs:183`
- **A terminal cannot be closed while its input is blocked.** Input, resize and "end" share one thread; a large
  paste into a program that does not read blocks it in `write_all`, and closing the tab leaves the shell running
  until filemar exits. `crates/filemar/src/terminal/io.rs:75`
- **The preview opens named pipes.** Selecting a FIFO with the preview pane on blocks a preview worker for good; the
  hash in Properties does the same. `crates/filemar/src/preview/load.rs:195`,
  `crates/filemar/src/dialogs/properties.rs:272`
- **A folder that cannot be watched is never watched again.** A failed `watch` (inotify limit) is recorded as
  watched and shown nowhere. `crates/filemar/src/watch.rs:135`

### Text fields and keyboard (app)

- **Text fields do not scroll sideways.** The line is always painted from the field's left edge and clipped: in the
  address bar with a deep path, when renaming a long name or in the search box, the caret and the typed text past
  the right edge are invisible, and the mouse cannot reach them. `crates/filemar/src/widgets/text_element.rs:220`
- **AltGr letters trigger select all, copy, cut and paste (Windows, not run; GPUI read).** The field handles
  `a` / `c` / `x` / `v` whenever Ctrl is down; AltGr arrives as Ctrl+Alt, and GPUI only keeps key bindings away from
  it, not key listeners (`gpui_windows/src/events.rs:1615`, `gpui/src/window.rs:5826`). On layouts that type with
  these keys – Polish AltGr+A/C/X (ą ć ź), Czech, Slovak, Hungarian, Croatian AltGr+V (@) – the character is not
  typed and the clipboard is pasted instead. The terminal already excludes Alt.
  `crates/filemar/src/widgets/text_input.rs:221`
- **Ctrl+Y in a text field redoes a file operation.** Ctrl+Z is kept for the field, Ctrl+Y and Ctrl+Shift+Z are
  not: while renaming or typing an address they redo the last undone file operation.
  `crates/filemar/src/app/keyboard.rs:84`
- **F5 and F6 change their meaning with the second list.** With the second list shown, F5 copies and F6 **moves**
  the selection to the other list at once (undoable, no question). Both are fixed in the key handler: they bypass the
  keymap and user shortcuts, and the menus keep showing "Refresh F5" and "Next pane F6". The settings page lists them
  under "Other keys", so they are meant – but they are not commands. `crates/filemar/src/app/keyboard.rs:66`,
  `crates/filemar/src/app/ops_commands.rs:47`, `crates/filemar/src/prefs/shortcuts.rs:323`
- **Keys taken by fixed handlers can be assigned and then never fire** (Tab, F10, Ctrl+=, with the second list F5
  and F6); the shortcut editor does not warn. `crates/filemar/src/prefs/shortcuts.rs:82`
- **The menu bar cannot be used with the keyboard.** Alt and F10 only show it; menus open from mouse handlers only,
  there is no Left/Right between menus. Alt+Tab away, or Alt+click, toggles the bar because "Alt alone" is not reset
  when the window loses focus or the mouse is used. `crates/filemar/src/app/menu_bar.rs:83`,
  `crates/filemar/src/app/menu_bar.rs:34`, `crates/filemar/src/app/keyboard.rs:28`
- **The tab bar's overlays are not modal for keys** ("Close 5 tabs?", the group name): Tab moves the focus behind
  the backdrop, F10 toggles the menu bar, plugin shortcuts run. `crates/filemar/src/app/keyboard.rs:13`
- **Alt+Left / Alt+Right are swallowed by text fields** as word moves (Explorer: Back / Forward also from the
  address bar); text fields have no undo. `crates/filemar/src/widgets/text_input.rs:195`
- **The caret is misplaced while composing with an IME (Windows, not run).** The caret range GPUI passes is relative
  to the composition; it is converted over the whole content. Until the composition is committed the selection can
  sit inside a multi-byte character; a read of the selection in that state would panic (latent – GPUI reads it only
  when a composition starts). `crates/filemar/src/widgets/text_element.rs:63`,
  `crates/filemar/src/widgets/text_input.rs:307`

### Dialogs, menus and settings (app)

- **The Cancel button of a plugin's dialog is not a cancel** (derived from the app and the plugins; not run). Every
  button answers with its index, and a choice dialog always sends the highlighted entry along; only Esc and the close
  button answer "cancelled". The comment in the code and the API text ("the last the cancel button") say otherwise.
  Plugins that look at the choice act on Cancel – see [filemar's own plugins](#filemars-own-plugins).
  `crates/filemar/src/dialogs/plugin_dialog.rs:79`, `crates/filemar/src/dialogs/plugin_dialog.rs:113`,
  `crates/filemar/src/plugins/act_general.rs:44`, `crates/filemar-plugin-api/src/abi/ui.rs:137`
- **Only text fields can be reached with Tab.** In dialogs and in the settings, check boxes, radio buttons, chips and
  buttons are plain click targets: no focus, no focus ring, no key. A confirmation with three buttons has no key for
  the middle one. Lists moved with Up/Down do not scroll to the selection; a plugin's choice list does not scroll at
  all, so a long one leaves the window. `crates/filemar/src/dialogs/mod.rs:52`,
  `crates/filemar/src/dialogs/confirm.rs:103`, `crates/filemar/src/dialogs/open_with.rs:97`,
  `crates/filemar/src/dialogs/plugin_dialog.rs:130`
- **Menus.** Left or Esc in a submenu closes the whole menu; the keyboard highlight is not scrolled into view in
  scrolling menus; submenus open and close on hover without a delay (a diagonal move to an entry closes them); a menu
  taller than the window is cut off. `crates/filemar/src/widgets/menu.rs:240`,
  `crates/filemar/src/widgets/menu.rs:297`, `crates/filemar/src/widgets/menu.rs:344`
- **A new dialog replaces an open one without answering it.** Reachable through the exit question (Alt+F4, tray,
  second instance while operations run): an open plugin dialog or batch rename is dropped unanswered.
  `crates/filemar/src/app/dialog.rs:68`, `crates/filemar/src/runner/exit.rs:42`
- **Importing settings replaces everything at once** – no question, no copy of the current settings, no undo; the
  export overwrites an existing file silently. `crates/filemar/src/prefs/backup.rs:76`,
  `crates/filemar/src/prefs/backup.rs:128`
- **A failed "Start with the system" / "Open folders with filemar" shows no reason.** The error is stored and the
  state read again; the second answer clears the error a moment later, so the check box only snaps back.
  `crates/filemar/src/prefs/autostart.rs:64`
- **"Extract to" takes the typed text as it is.** A relative path lands in the process' working folder, `~` is not
  expanded (the address bar does both). `crates/filemar/src/app/ops_view.rs:222`
- **A file path in the address bar is opened as a folder** (an error) instead of showing the file's folder with the
  file selected. `crates/filemar/src/nav/mod.rs:56`, `crates/filemar/src/list/nav.rs:45`
- **Errors that only go to the console.** About 25 failures are reported with `eprintln!` only, which a release
  build never shows (it has no console): e.g. a recent file that cannot be opened, a terminal action, "Open with", a
  plugin's clipboard files. `crates/filemar/src/app/palette.rs:363`,
  `crates/filemar/src/app/terminal_actions.rs:377`, `crates/filemar/src/dialogs/open_with.rs:62`,
  `crates/filemar/src/plugins/act_general.rs:22`
- **Shortcuts written into texts and tooltips** instead of read from the keymap; they are wrong once the user changes
  a shortcut: "Close  Alt+F4", Quick Look's "Enter" / "Space", "… paste with Ctrl+V", "View (Ctrl+mouse wheel)",
  "Opened by Ctrl+\`". `crates/filemar/src/app/title_bar.rs:94`, `crates/filemar/src/preview/quick_look.rs:125`,
  `crates/filemar-core/src/i18n/de/dialogs.rs`

### Sidebar, tabs and panes (app)

- **The folder tree of the navigation pane is never refreshed.** An expanded folder is read when it is expanded (and
  when hidden items are toggled); nothing reads it again after a file operation or a watcher event. A created,
  renamed or deleted subfolder leaves old rows; a renamed folder's row leads nowhere.
  `crates/filemar/src/sidebar/tree.rs:43`
- **The subfolder picker keeps its last result** for a folder and never reads it again.
  `crates/filemar/src/nav/picker.rs:26`
- **Opening a tab session with "Add" or "Replace" does not bring its shells back**; the next save of the session
  then stores none. "Replace" closes pinned tabs and running shells without the close question.
  `crates/filemar/src/app/tab_sessions.rs:51`, `crates/filemar/src/app/chrome.rs:150`
- **After ejecting a volume only the active tab leaves it**; other tabs, the second list and other windows keep the
  dead path. `crates/filemar/src/app/volumes.rs:70`
- **A zoomed preview image keeps panning** after the button is released outside the preview, until the next click.
  `crates/filemar/src/preview/image_view.rs:141`
- **Menus and the palette address tabs by index** taken when they opened; a tab that closes meanwhile (a shell that
  exits) shifts them. A tab drag assumes the dragged tabs still exist (subtraction underflow otherwise).
  `crates/filemar/src/tabs/menu.rs:204`, `crates/filemar/src/tabs/list_menu.rs:16`,
  `crates/filemar/src/tabs/drag.rs:123`
- **A snapshot's address is used as its version** in two places: two updates without a render in between can leave
  stale drive rows or a stale "unreachable" state. `crates/filemar/src/sidebar/mod.rs:151`,
  `crates/filemar/src/list/unreachable.rs:27`

### Linux platform

- **Thumbnails of replaced files.** A cached thumbnail counts as valid when its file is not older than the image;
  the standard wants `Thumb::MTime` to be equal. A file replaced by an older one (`cp -p`, restore, extract) keeps
  the old thumbnail. `crates/filemar-platform/src/linux/thumbnails.rs:34`
- **"Open with" misses applications.** Entries with `NoDisplay=true` are dropped although that only hides them from
  menus; `Terminal=true` is ignored (vim starts invisibly); field codes inside an argument (`--file=%f`) are not
  filled in. `crates/filemar-platform/src/linux/desktop_entry.rs:39`,
  `crates/filemar-platform/src/linux/desktop_entry.rs:163`
- **Files without an extension have no type.** Only `*.ext` patterns are used, no literal names (`Makefile`) and no
  look at the content: a shell script without ending is `application/octet-stream`, with no "Open with" entries.
  `crates/filemar-platform/src/linux/mime.rs:60`
- **Opening fails silently.** The exit code of `xdg-open` is not read; "no application for this type" shows
  nothing. `crates/filemar-platform/src/linux/shell.rs:21`
- **`mimeapps.list` is written in place**, not through a temporary file; turning "Open folders with filemar" off
  deletes the whole `inode/directory` line with the other entries on it.
  `crates/filemar-platform/src/linux/default_fm.rs:35`
- **Permissions of a symbolic link.** The dialog shows the link's own mode, changing it changes the target.
  `crates/filemar-platform/src/linux/details.rs:10`
- **"Connect to server" leaves zombie processes.** `gio` is killed without `wait` in three places.
  `crates/filemar-platform/src/linux/connect.rs:78`
- **Local mounts outside `/media`, `/run/media` and `/mnt/…` are not listed as drives** (a separate `/home`,
  `/data`). `crates/filemar-platform/src/linux/locations.rs:108`

### Windows platform (read only, not built or run)

- **The system menu and dragging out act on the wrong files when the selection spans folders.** `FolderItems` binds
  to the parent of the first path and addresses every item by its last ID relative to it. In search results or a
  plugin's virtual folder, "Show more options" and a drag to another program reach the first folder's items of the
  same name, or nothing. `crates/filemar-platform/src/windows/pidl.rs:44`, called from
  `crates/filemar/src/app/external.rs:205`, `crates/filemar/src/app/dnd.rs:42`
- **Dropped virtual files may get extra bytes.** Contents handed over as a memory block are written with
  `GlobalSize`, which may be rounded up, not with the size the descriptor names. One invalid name aborts the whole
  drop. `crates/filemar-platform/src/windows/dnd/virtual_files.rs:128`
- **A large virtual-file drop freezes the window.** The files are written inside `IDropTarget::Drop` on the UI
  thread. `crates/filemar-platform/src/windows/dnd/wrap.rs:114`
- **The preview host ties the UI thread to the preview thread.** Its child window belongs to another thread, which
  attaches both input queues: while a preview handler loads, closing the window or a focus change waits. A handler
  that cannot run out of process is loaded into filemar. `crates/filemar-platform/src/windows/preview_host.rs:193`,
  `crates/filemar-platform/src/windows/preview_host.rs:285`
- **The system menu's thread ends right after the command.** Verbs that finish on that thread later may be cut off
  by `OleUninitialize`. `crates/filemar-platform/src/windows/context_menu.rs:151`
- **Paths over 260 characters fail.** No `\\?\` prefix is used anywhere, GPUI's manifest does not declare
  `longPathAware` and filemar adds no manifest of its own, so the system setting does not help either.
  `crates/filemar-platform/src/windows/util.rs:16`, `crates/filemar/build.rs`
- **User folders on a server delay the sidebar.** `is_dir` and `SHGetFileInfo` on redirected Documents / Desktop
  wait for an unreachable server; the first read of the locations hangs with them (background thread, the sidebar
  stays empty). `crates/filemar-platform/src/windows/locations.rs:49`
- `Key::string` says it reads `REG_EXPAND_SZ`; `RRF_RT_REG_SZ` refuses it.
  `crates/filemar-platform/src/windows/registry.rs:91`
- The drop target wrapper relies on OLE's undocumented window property `OleDropTargetInterface`.
  `crates/filemar-platform/src/windows/dnd/wrap.rs:33`

### Plugin host and plugin API

- **The largest image the API allows cannot be sent.** 4096 × 4096 pixels are 67 MB; the IPC frame limit is 64 MB.
  A virtual folder of a million long paths exceeds it too. `crates/filemar-plugin-api/src/abi/provide.rs:51`,
  `crates/filemar-plugin-host/src/protocol/mod.rs:26`
- **One message that is too large silences the host.** The writer thread ends at the first write error; every
  plugin's answers are lost from then on, the host counts as hung and is killed.
  `crates/filemar-plugin-host/src/runtime/mod.rs:52`
- **`Host` stays usable after `shutdown`.** It is `Copy` and `Send`; a plugin thread that still holds it calls into
  the freed context and into an unmapped library. Only the documentation forbids it – safe Rust code can cause it.
  The fault plugin, the only complete example of the API, starts such a thread without joining it.
  `crates/filemar-plugin-api/src/host/mod.rs:42`, `crates/filemar-plugin-host/src/runtime/worker.rs:81`,
  `crates/filemar-plugin-host/tests/fault-plugin/src/work.rs:78`
- **`translate` keeps every string until the plugin is unloaded.** A plugin that translates changing texts grows
  the host without bound. `crates/filemar-plugin-host/src/runtime/host_api/strings.rs:60`
- **A manifest with an unknown field is refused** (`deny_unknown_fields`), so a later, larger manifest cannot be
  read by this version. `crates/filemar-plugin-host/src/manifest.rs:13`
- **Plugin ids may be `.`, `..` or start with a dot.** The id becomes a folder name: `..` makes the install fail
  with a rename error; `.x` installs into a folder the scan skips, so the plugin is installed but never listed,
  loaded or removable. Names Windows reserves (`con`, `nul`) pass too. `crates/filemar-plugin-host/src/lib.rs:18`,
  `crates/filemar-plugin-host/src/manifest.rs:140`
- **The SDK drops the dark color of a navigation pane entry.** `SidebarEntry::color` is a light / dark pair, the ABI
  entry has one color; only the light one is sent. `crates/filemar-plugin-api/src/host/places.rs:44`
- **Design, before API 1.0:** the element structs of lists (`FmItem`, `FmTabInfo`, `FmWindowInfo`,
  `FmSelectionInfo`, `FmTrashItem`, `FmCommandInfo`, `FmSidebarEntry`, document lines and rows) carry no size.
  `FmItem` already grew in the middle in 0.5 – harmless only because a 0.x host requires the plugin's exact minor
  version. Once older minors are accepted these structs can never grow.
  `crates/filemar-plugin-api/src/abi/info.rs:20`, `crates/filemar-plugin-host/src/runtime/loader.rs:26`

### filemar's own plugins

Tags (`plugins/tags`):

- **Cancel in "Tags …" changes the files.** The dialog's answer is taken by the chosen entry alone: clicking the
  Cancel button adds (or removes) the highlighted tag – the first one – on every selected item. The same in the
  color lists: Cancel creates the new tag, or recolors. Esc works. `plugins/tags/src/dialogs.rs:145`,
  `plugins/tags/src/dialogs.rs:162`, `plugins/tags/src/dialogs.rs:189`
- **Tags do not travel with copies made by filemar**, nor with moves to another volume, although the plugin says
  they do: see "Copies drop extended attributes" above. `plugins/tags/src/lib.rs:1`, `plugins/tags/plugin.toml:5`
- **Listing a tag forgets the items of a volume that is not mounted.** A path that does not exist counts as "has no
  tags" and is removed from the index, which is saved. Opening "All tagged items" while a USB disk or a share is
  away drops everything on it; the items come back only when their folders are shown again.
  `plugins/tags/src/views.rs:23`, `plugins/tags/src/store.rs:150`
- **Any read error of `tags.tsv` counts as the first start** (not only "not found": invalid UTF-8, a file locked for
  a moment); the default tags are then written over it and the user's tags lose their colors.
  `plugins/tags/src/store.rs:72`, `plugins/tags/src/lib.rs:102`
- **File access on the plugin's own thread.** "Tags …" reads up to 500 attributes inside the command; a virtual
  folder checks every indexed item inside `provide`. A share that does not answer exceeds the call's time limit: the
  host is killed and the plugin turned off as "stopped responding". `plugins/tags/src/dialogs.rs:52`,
  `plugins/tags/src/views.rs:20`
- **Renaming or deleting a tag changes the index even where the file was not changed** (cancelled, failed): the
  index and the files disagree until the folder is shown again, and the old tag comes back gray.
  `plugins/tags/src/jobs.rs:100`, `plugins/tags/src/jobs.rs:128`

Duplicate finder (`plugins/dupes`):

- **A changed file stays a duplicate.** Before the result is listed only existence and size are checked; the stored
  modification time is replaced by the current one. A copy edited in place (same size) stays in its group – and the
  result is kept across restarts. "Select duplicates" followed by Delete then removes a file that is no duplicate
  any more (to the trash by default). `plugins/dupes/src/saved.rs:36`
- **One file reached by two paths counts as two duplicates.** The file's identity is recorded only when it has more
  than one hard link. A bind mount, a share mounted twice or a `subst` drive shows the same file under two paths with
  one link: deleting "the copy" deletes the file. `plugins/dupes/src/scan/os.rs:13`,
  `plugins/dupes/src/scan/os.rs:33`
- **Cancel in "Select duplicates …" selects the copies** (the Cancel button, as above; a selection only).
  `plugins/dupes/src/lib.rs:185`
- **Listing the result checks every file on the plugin's thread**, holding the result's lock: a large result or a
  volume that does not answer exceeds the call's time limit (plugin turned off); files on a volume that is away are
  dropped from the saved result. `plugins/dupes/src/view.rs:8`, `plugins/dupes/src/saved.rs:39`
- Design: files over 32 KiB are compared at 8 places of 4 KiB; the rest rests on XXH3-128, which is not made to
  resist crafted files. A full comparison before a permanent delete would be the strict variant. Searching `/` reads
  pseudo file systems. `plugins/dupes/src/scan/verify.rs:9`, `plugins/dupes/src/scan/walk.rs:94`

Git (`plugins/git`) and Blu-ray (`plugins/bluray`):

- **Items inside an untracked or ignored folder show no state**: git reports only the collapsed parent, which is not
  below the shown folder. On Windows the folder prefix is compared with case, so an address typed in another case
  loses all marks. `plugins/git/src/status.rs:115`
- **The disc check and the player start run inside the command.** A disc that has to spin up takes longer than the
  call's time limit: the host is killed and the plugin turned off. The VLC address is not percent-encoded (mount
  points with spaces or `#`; not checked with VLC). `plugins/bluray/src/lib.rs:46`,
  `plugins/bluray/src/player.rs:91`

### Scripts, self-test and tests

- **The Linux self-test runs with the developer's own settings.** `headless.sh` copies `~/.config/filemar` once
  into `/tmp/filemar-headless/config` and reuses it (only the session is removed), so `test.sh` runs with the
  developer's shortcuts, language and installed plugins as they were at the first run; Windows uses a fresh, empty
  configuration per run. The results are neither comparable nor reproducible on another machine.
  `scripts/headless.sh:57`, `scripts/test.sh:134`, `scripts/test.ps1:169`
- **The Linux self-test ignores filemar's exit status**; Windows fails on a non-zero one. A crash after the last
  group's summary passes on Linux. `scripts/test.sh:142`, `scripts/test.ps1:200`
- **The self-test has no case for the copy bugs** (items 8–12), for a plugin dialog's Cancel button or for
  maximize / restore. It empties the user's real trash through a plugin call and relies on cancelling the question
  with Esc; its test folders have fixed names in the shared temp folder.
  `crates/filemar/src/bench/checks/plugins_ops.rs:248`, `crates/filemar/src/bench/checks/fs_util.rs:10`
- **Unit test gaps**: file operations have no case for a cancel in the middle of a copy, for case-insensitive paths
  or for links to files; the path traversal guard is tested for ZIP only, not for tar; the media header readers,
  which run on every listed file, have positive cases only. `crates/filemar-core/src/file_ops/tests.rs`,
  `crates/filemar-core/src/archive/tar_tests.rs`, `crates/filemar-core/src/media_tests.rs`
- **`--add-new` of the benchmark comparison does nothing.** It is documented and passed on by both wrappers, but
  `main` never looks at it. `scripts/bench_compare.py:63`
- **The headless state lives in a fixed, world-readable `/tmp/filemar-headless`**: a copy of the user's filemar
  configuration, and pid files that are later used for `kill -- -PID`. `scripts/headless.sh:19`
- **The `.deb` is packed from `target/release`, the other packages from `publish/`.** After another build in between
  (`test.sh --heap-profile` builds with dhat) the `.deb` ships a different program than the manifest's packages.
  `scripts/deploy.sh:100`, `crates/filemar/Cargo.toml:51`
- **Publishing creates the release tag at the server's `main`** when it does not exist, which need not be the commit
  the packages were built from. Replacing an asset is "delete, then upload": a failed upload leaves the release
  without its manifest. `scripts/publish.py:184`, `scripts/publish.py:192`, `scripts/plugins.py:178`
- **Old plugin packages are found by id prefix**: a plugin whose id starts with another id plus `-` (`git`,
  `git-lfs`) loses its packages when the shorter one is published. `scripts/plugins.py:138`
- **`install.sh` writes `Exec=` without quotes** – a prefix or home folder with a space gives a broken menu entry.
  Neither uninstaller undoes "Open folders with filemar" or the autostart entry. `install.ps1` rewrites `PATH`
  through the environment API, which stores `%VAR%` entries expanded, and its uninstall entry of a system install
  runs without elevation (both not checked on Windows). `scripts/install.sh:159`, `scripts/install.ps1:69`,
  `scripts/install.ps1:193`

## Performance and memory

- **Undo after moving to the trash and "Restore" are quadratic.** The whole trash is listed again for every item.
  `crates/filemar-platform/src/trash.rs:38`, `crates/filemar/src/ops/trash_jobs.rs:39`
- **Deleting makes three stat calls per file**; copying walks the tree twice (totals, then the copy).
  `crates/filemar-core/src/file_ops/remove.rs:65`, `crates/filemar-core/src/file_ops/scan.rs:14`
- **Copying only reads and writes 1 MB chunks.** No `copy_file_range`, no reflink, no `CopyFileEx`.
  `crates/filemar-core/src/file_ops/copy.rs:72`
- **Search results are sorted again with every batch** (256 hits or 60 ms) on the UI thread; the folder loader
  avoids that above 4,096 items, the search does not. Removing deleted hits is quadratic (`gone.contains` per hit),
  and every finished file operation copies all hit paths on the UI thread. `crates/filemar/src/list/search.rs:194`,
  `crates/filemar/src/list/search_live.rs:73`, `crates/filemar/src/list/search_live.rs:50`
- **The search allocates per hit** (`dir.join`, a `PathBuf` for the folder lookup); a non-ASCII search text lowers
  every line with two allocations. `crates/filemar/src/list/search.rs:274`,
  `crates/filemar-core/src/search/content.rs:189`
- **Archive folders allocate per entry** on every folder change (`to_lowercase`, `format!`); extracting flat
  archives is quadratic in `created.contains`. `crates/filemar-core/src/archive/mod.rs:101`,
  `crates/filemar-core/src/archive/extract.rs:87`
- **A compressed tar cannot be left while it is listed.** Opening a `.tar.gz` of several GB reads the whole stream
  without a cancel point. `crates/filemar-core/src/archive/cache.rs:20`
- **A cancelled load keeps running** to the end of the folder, `statx` included; quick navigation through slow
  network folders stacks such threads. `crates/filemar/src/list/loader.rs:88`
- **`statx` runs on the shared rayon pool.** A hanging network mount blocks the threads that also sort and filter
  large folders. A 1 MB buffer is allocated per folder read (per folder in recursive walks).
  `crates/filemar-platform/src/linux/dir_reader.rs:115`, `crates/filemar-platform/src/linux/dir_reader.rs:56`
- **Memory peaks above the 100 MB budget.**
  - The own image decoder allows 80 megapixels (320 MB per worker, three workers).
    `crates/filemar-platform/src/thumbnail.rs:11`
  - The thumbnail cache holds up to about 105 MB at 256 px. `crates/filemar/src/icons/mod.rs:30`
  - The content search reads lines of up to 50 MB with up to 8 workers.
    `crates/filemar-core/src/search/content.rs:180`
  - A terminal's scrollback keeps full-width rows: 10,000 lines × 120 columns × 16 bytes are 19 MB per terminal.
    `crates/filemar-core/src/terminal/grid.rs:126`
- **The whole window renders for every change of the list.** The window observes its list (and the second list) and
  notifies itself, so a new hovered row runs `Root::render`. `crates/filemar/src/app/mod.rs:188`,
  `crates/filemar/src/app/second.rs:101`. What each such render does:
  - the window title is formatted and the list subscriptions filtered (`crates/filemar/src/app/chrome.rs:161`);
  - the navigation bar clones four paths and two strings per crumb plus five tooltips
    (`crates/filemar/src/app/nav_bar.rs:100`, `crates/filemar/src/app/nav_bar.rs:207`);
  - the command bar builds about 15 tooltips with a linear command lookup each and updates the icon global per
    custom button (`crates/filemar/src/app/toolbar.rs:95`, `crates/filemar/src/app/toolbar.rs:271`);
  - the sidebar clones every row twice with about six strings or paths (`crates/filemar/src/app/sidebar.rs:65`,
    `crates/filemar/src/app/sidebar.rs:171`);
  - every tab's hover card is built in full – eight preview strings, title, path, group – although it is almost
    never shown: about 12 allocations per tab per render (`crates/filemar/src/tabs/hover.rs:36`, called from
    `crates/filemar/src/app/tab_bar.rs:246`);
  - plugin buttons, toolbars and status items are cloned and their ids formatted
    (`crates/filemar/src/app/plugin_ui.rs:34`).
- **The shortcut lookup is quadratic.** `keymap::command_for` asks every one of about 230 commands for its shortcut,
  and each answer takes the lock and scans the table for its index: about 26,000 comparisons and 230 lock operations
  per call. It runs per key press, but also per plugin toolbar button on every window render, per plugin menu entry
  and per palette entry. `crates/filemar/src/commands/keymap.rs:17`, `crates/filemar/src/commands/keymap.rs:41`,
  `crates/filemar/src/plugins/registry.rs:140`
- **Command states walk the selection per render.** A custom command on the command bar builds a path and a string
  for every selected item each time the window renders; other states count selected folders, archives and files by
  walking the view. `crates/filemar/src/app/toolbar.rs:106`, `crates/filemar/src/app/external.rs:226`,
  `crates/filemar/src/app/list_glue.rs:143`
- **The status bar walks the whole view per frame** to sum the selection (select all in 100,000 items); with
  "Compare lists" on it also counts the marks of the whole view. `crates/filemar/src/list/show.rs:107`,
  `crates/filemar/src/list/compare.rs:51`
- **Names that do not fit are shortened again on every frame**: a string allocation and two passes of per-character
  width lookups for each such visible name – against "no per-item allocation in hot paths".
  `crates/filemar/src/list/text.rs:165`, `crates/filemar/src/list/format.rs:110`, `crates/filemar/src/list/grid.rs:98`
- **Comparing the two lists runs inside `render`**, again for every streamed batch while a large folder loads.
  `crates/filemar/src/app/compare.rs:52`
- **The terminal shapes every character outside Latin separately** (Cyrillic, Greek, CJK, emoji): one shaping call
  and one string per character for every changed row. `crates/filemar/src/terminal/view.rs:309`
- **Every plugin message redraws everything.** Progress updates, status items and folder data each change the
  shared state (which wakes every list and window) and refresh all windows; the host does not limit how often a
  plugin may call `progress_update`. `crates/filemar/src/plugins/actions.rs:82`,
  `crates/filemar/src/plugins/pump.rs:99`,
  `crates/filemar-plugin-host/src/runtime/host_api/actions.rs:88`
- **Folder events reach plugins unthrottled.** The watcher reports a changing folder at least every 500 ms (30 ms
  after it gets quiet), and every report goes to the plugins: the Git plugin starts `git status --ignored` each
  time, the Tags plugin reads the attribute of **every** item again (one system call per item on Linux, one failed
  open per item on Windows) – for as long as a download or a build writes into the folder. The Tags plugin also
  reads the folder again after every tag change, and once more for the watcher's echo of its own write.
  `crates/filemar/src/watch.rs:17`, `crates/filemar/src/list/receive.rs:100`, `plugins/git/src/worker.rs:58`,
  `plugins/tags/src/worker.rs:103`, `plugins/tags/src/jobs.rs:153`
- **Plugin queries copy the whole list on the UI thread.** `get_list` builds name, path and group strings for every
  shown item (100,000 items: about 300,000 allocations and 20 MB over IPC, without a limit – it can exceed the frame
  limit); every selection change sends all selected paths to subscribed plugins.
  `crates/filemar/src/list/plugin_info.rs:17`, `crates/filemar/src/app/plugin_selection.rs:88`
- **The operations panel copies all error texts per render** into its "Copy" buttons while it is open.
  `crates/filemar/src/ops/card.rs:297`, `crates/filemar/src/ops/panel.rs:257`
- **Animations outside the frame limiter.** The search spinner, the busy indicator, the preview spinner, the tab
  drag and Quick Look use GPUI's repeating animation: full-rate frames (each a whole window render), ignoring
  "Reduce motion" and the 20 frames per second path for software rendering.
  `crates/filemar/src/app/find_box.rs:199`, `crates/filemar/src/widgets/controls.rs:201`,
  `crates/filemar/src/preview/render.rs:148`, `crates/filemar/src/app/tab_bar.rs:65`,
  `crates/filemar/src/preview/quick_look.rs:160`
- **Shared state is changed per mouse move or per keystroke.** Resizing a column updates the shared global on every
  move; text fields of the settings save and refresh all windows per keystroke; the settings window clones the whole
  settings per page per render. `crates/filemar/src/list/columns.rs:316`, `crates/filemar/src/prefs/custom.rs:76`,
  `crates/filemar/src/prefs/view.rs:136`
- **The subfolder picker and the address completion read a full listing** (metadata of every entry) to get the
  folder names, on GPUI's shared background pool, where an unreachable server blocks threads.
  `crates/filemar/src/nav/picker.rs:36`, `crates/filemar/src/app/address.rs:101`
- **Finished operations stay** with their outcome (one pair of paths per moved file) until the user clears the
  panel. `crates/filemar/src/ops/mod.rs:355`
- **Finished jobs are noticed by a 200 ms poll**, not by a wake-up: a new folder or a rename job reports up to
  200 ms late. `crates/filemar/src/ops/mod.rs:101`
- **Thumbnailers are polled every 15 ms**, which adds that delay to every thumbnail.
  `crates/filemar-platform/src/linux/thumbnailers.rs:126`
- **Background polling.** Windows compares the drive letters every 2 s for the process' lifetime; the network
  monitor reads all locations (user folders, registry, UDisks) every 90 s and throws most away.
  `crates/filemar-platform/src/windows/drives.rs:143`, `crates/filemar/src/network.rs:150`
- **Settings are written without fsync and with a fixed `.tmp` name**; two filemar processes can disturb each other,
  and a settings file that is a symbolic link (dotfile managers) is replaced by a regular file.
  `crates/filemar-core/src/store.rs:63`
- **The Tags index is walked in full per folder** and matched quadratically against the folder's tagged items; the
  navigation pane's counts scan it once per tag. `plugins/tags/src/store.rs:163`, `plugins/tags/src/shared.rs:121`

## Smaller points

- Zero-width characters are dropped in the terminal: names in decomposed form (macOS) lose their accents.
  `crates/filemar-core/src/terminal/perform.rs:120`
- `columns.dedup()` removes only neighboring duplicates; `folder_views` grows with every folder a view was chosen in.
  `crates/filemar-core/src/settings.rs:399`
- `FolderSizeCache` is not used by the app any more. `crates/filemar-core/src/folder_sizes.rs:55`
- The watcher's limit of 20,000 entries counts repeats: a file written continuously forces full reloads.
  `crates/filemar/src/watch.rs:157`
- Evicted images are dropped only from the atlas of the window that paints next.
  `crates/filemar/src/icons/mod.rs:259`
- Downloads have no size limit; a stalled download cannot be cancelled for up to 60 s on Linux.
  `crates/filemar-platform/src/linux/update.rs:66`
- The overlay scroll bar of dialogs and settings cannot be dragged or clicked; a slider follows the pointer only
  while it is over the slider. `crates/filemar/src/widgets/scroll.rs:34`, `crates/filemar/src/widgets/slider.rs:186`
- A window at exactly (0, 0) counts as "position unknown" and is not restored there.
  `crates/filemar/src/app/chrome.rs:108`
- `Command::get` and the keymap index panic for a command that is not in the table; no test walks the parametrized
  variants. `crates/filemar/src/commands/mod.rs:273`
- "Copy hash" cannot be cancelled and one unreadable file discards all hashes. `crates/filemar/src/list/custom.rs:27`
- If the worker for a plugin change cannot be started, the page stays at "Applying the change …" for good.
  `crates/filemar/src/plugins/manage.rs:95`
- The navigation pane's menu offers Cut and Delete for the user folders (Home, Documents, Desktop); keyboard focus in
  the pane is not scrolled into view. `crates/filemar/src/app/side_row_menu.rs:161`,
  `crates/filemar/src/app/sidebar.rs:63`
- German texts: "Extract" is "Entpacken" in the commands and "Extrahieren" in its dialog; "file operations" is
  "Dateivorgänge" and twice "Dateioperationen"; the search box's "Clear" is "Löschen". About ten entries are no
  longer used (the processor / graphics card choice, ZIP-only messages). Several texts are joined from fragments
  (`" of "`, `" items"`, `" selected"`), which fixes the word order for every language.
  `crates/filemar-core/src/i18n/de/dialogs.rs`, `crates/filemar-core/src/i18n/de/dialogs2.rs`
- Tags plugin: "1 items" in a tooltip and in the delete question (a singular text exists in its German file but is
  not used). `plugins/tags/src/shared.rs:124`, `plugins/tags/src/dialogs.rs:110`
- `deploy.ps1` finds the version only when it is the first key of `[workspace.package]`; `dhat_top.py` and two
  plugin manifests name files that do not exist (`heap_profile.rs`, `scripts/plugins.sh`); `headless.sh` defines a
  function nobody calls. `scripts/deploy.ps1:24`, `scripts/dhat_top.py:2`, `scripts/headless.sh:28`

## Without findings

- Clippy over the whole workspace (2026-11-11): no warning.
- Terminal emulator: 40,000 rounds of random escape sequences and resizes without a crash (2026-11-11); read again.
- Sorting, filtering, grouping, applying watcher changes (the name index is reset wherever the listing is
  replaced), navigation history, launch arguments, media headers, dates, hashes, the update's tar reader.
- Plugin host: loading, the per-plugin threads, struct size checks, limits of provider answers and of registered
  contributions, the supervisor's deadlines and restart budget, IPC framing and the message types; a progress
  fraction that is not a number is mapped to "unknown" on every path.
- Plugin API: the SDK wrappers hand over what the ABI documents (checked field by field against the host side); the
  0.x version rule is enforced in the loader, the manifest check and the plugin's `init`.
- Windows: the folder reader's struct offsets, clipboard, tray, GDI conversion, registry, attributes, pins.
- App: theme and palettes, glyph drawing, the command table (every label has a German text), the tab bar's layout
  and its animation rules, the terminal's input encoding and paste guard, undo / redo wiring, the plugin dialog being
  refused while another dialog is open.
- Translations: all multi-placeholder texts keep their argument order in German.
- Plugins: the duplicate search itself (size, checksum, byte comparison, hard links, cancel), the Git status parser,
  the tag attribute reader and writer.

## Coverage

Everything below was read completely, file by file. Lines are all lines of the code files (`.rs`, `.py`, `.sh`,
`.ps1`), counted with `wc`.

| Area | Files | Lines | Notes |
|---|---|---|---|
| `crates/filemar-core` | 108 | 15,272 | with all test files, the bench and the German tables |
| `crates/filemar-platform` | 77 | 10,002 | shared 14, Linux 29, Windows 34 files; Windows read only |
| `crates/filemar` | 292 | 51,663 | every module, with the self-test (`bench/`) and `build.rs` |
| `crates/filemar-plugin-host` | 45 | 7,008 | with its tests and `tests/fault-plugin` |
| `crates/filemar-plugin-api` | 32 | 4,683 | ABI and SDK |
| `plugins/` (git, bluray, tags, dupes) | 28 | 3,869 | with `plugin.toml` and `i18n/de.toml` of each |
| `scripts/` | 16 | 2,060 | Python, bash and PowerShell |
| `tools/vpointer`, `tests/loc_limit.rs` | 2 | 172 | |
| **Total** | **600** | **94,729** | 512 test functions |

Also read: every `Cargo.toml`, `rust-toolchain.toml`, `rustfmt.toml`, `.gitattributes`, the `.desktop` file.

Limits of this review:

- **Windows code was not built or run** (Linux machine). Its findings, and the Windows parts of app findings
  (maximize, AltGr, IME), are derived from the code and from GPUI's Windows source.
- **Run on Linux:** items 1–12 only. Everything else is derived from reading; the self-test and the test suite were
  not run for this review.
- **Not reviewed:** the documentation (`docs/*.md`, `README.md`, `PLAN.md` – consulted, not checked line by line),
  GPUI and the other dependencies (read only where a finding needed it), the wording quality of the German texts
  beyond consistency.

## Order of work

The findings fall into a few root causes; the order below works them off by cause, not by file. Rules behind it:
what blocks testing comes first, then what loses or changes the user's data, then crashes, security, performance,
keyboard and platform fidelity. Every package ends with a test that failed before (unit test in the crate, or a
self-test case), so the same defect cannot come back unnoticed. Sizes are rough: S = a few lines in one file,
M = one module with its tests, L = a change across crates or of a design.

Decisions of 2026-11-12:

- F6 with the second list keeps moving the selection at once, without a question (package 0.5).
- The Git plugin works in every repository; there is no list of trusted repositories (package 0.7).
- Updates of filemar and of plugins are signed (package 3.3).

### Stage 0 – unblock testing, stop data loss (small and isolated)

| # | Package | Crates | Size |
|---|---|---|---|
| 0.1 | Windows maximize / restore: leave the caption button and the title bar's double click to GPUI and the system; a real toggle for the status bar through `Platform` | app, platform | S |
| 0.2 | Plugin dialog Cancel: the app reports the Cancel button as cancelled; Tags, Dupes and the fault plugin check the button; the rule goes into the ABI text | app, plugin-api, plugins | S |
| 0.3 | Rubber band crash: the saved selection follows every resize of the selection | app | S |
| 0.4 | Text fields: AltGr (`&& !alt`), Ctrl+Y stays in the field, horizontal scrolling | app | M |
| 0.5 | F5 / F6 with the second list become commands in the keymap: the menus show the key that applies, the user can change it. F6 keeps moving at once (decided; it can be undone) | app | S |
| 0.6 | Terminal `cd`: refuse all control characters, double the typographic quotes for PowerShell; no `cd` into a running program | core, app | S |
| 0.7 | Git plugin, in every repository (decided): `-c core.fsmonitor=false`; the filter drivers the repository defines are overridden (with the user's own definition, else switched off); `GIT_NO_LAZY_FETCH=1`; `--ignore-submodules=all`; no prompts. A test with the three scratch repositories of item 7 | plugins | M |
| 0.8 | Duplicates: drop files whose time or size changed, record the file identity always | plugins | S |

Status: done on 2026-11-12, one commit per package ("… (review 0.x)"); tests and the self-test pass on Linux. Still
to be tried on Windows, where the code was only compiled for the platform crate, not run: 0.1 (maximize / restore;
the self-test `windows` checks it there), the AltGr part of 0.4, and 0.6's check for a running program
(`windows/pty_tree.rs`).

### Stage 1 – the copy engine (one package, the largest single risk)

Items 2 and 8–12, "into itself through a link", extended attributes / streams, hidden files on Windows: all are the
same two functions (`copy_file`, `transfer`). Rework them once: detect "same file" by identity before opening the
target; write a replacement to a temporary name and rename it; keep mode bits, never widen permissions; copy links
as links; skip special files with a message; carry extended attributes and named streams through a platform hook
(core stays free of `cfg`); on Windows use `CopyFileEx`. This also gives the fast paths (`copy_file_range`,
reflink) for the performance list. Tests: one unit test per item, the same cases in the self-test's `fileops`
group. Crates: core, platform, app (self-test). Size: L.

Status: done on 2026-11-12 in one commit ("… (review 1)"); tests and the self-test pass on Linux (tmpfs and ext4).
The platform hook is `file_ops::Files` (`Platform::files`): identity, `copy_file`, `copy_link`, folders, `unlock`.
Linux: reflink, then `copy_file_range`, then the read / write loop; mode bits (without set-id), times and extended
attributes for files and folders. Still to be tried on Windows, where `windows/files.rs` was only compiled, not
run: `CopyFileEx` with progress, pause and cancel; named streams, hidden / system files and their replacement;
the read-only attribute before delete and replace; the creation time after a move to another volume; paths longer
than 248 characters; links (a junction is copied as a folder symlink, which needs Developer Mode or elevation).
Left as it was: the tree is still walked twice (totals, then the copy – stage 4), set-id bits and the owner are
not copied, and a replacement needs room for a new file in the target folder (it is no longer written in place).

### Stage 2 – state that goes stale, settings, archives

| # | Package | Crates | Size |
|---|---|---|---|
| 2.1 | Settings: unknown values fall back per field, not per file; import asks and keeps a copy; atomic save (unique temporary name, fsync, keep a symbolic link) | core, app | M |
| 2.2 | One "folder changed" path for everything that caches folder contents: sidebar tree, subfolder picker, drive list of drag & drop, thumbnail key with the modification time, selection after a filter, all tabs after an eject | app | M |
| 2.3 | Archives: an unreadable file is reported, not fatal; case-sensitive index; links and executable bits in tar; cancel while listing; no leftover folder | core | M |
| 2.4 | Errors reach the user: the `eprintln!`-only failures become status messages; `xdg-open`'s exit code; the autostart error | app, platform | S |
| 2.5 | Sizes: pseudo file systems, mount boundaries, cloud folders | core | S |
| 2.6 | Tags and Dupes: nothing is forgotten while a volume is away; file access leaves the plugin's thread; `tags.tsv` read errors | plugins | M |

Status: done on 2026-11-12, one commit per package ("… (review 2.x)"); tests and the self-test pass on Linux.

- 2.1: `store::load_reporting` reads value by value (`store/lenient.rs`); what was left out is named in the status
  bar at the start and the file kept as `settings.bad`. `store::write_atomic`: own temporary name, fsync, through a
  symbolic link. Import and export ask in the settings page; the replaced settings are kept as
  `settings.before-import.toml`. The session and `machine.toml` use the same reader and writer.
- 2.2: the watcher (`watch.rs`) is the one path: it also watches the folders expanded in the navigation pane and
  tells every window (`Root::folder_contents_changed`); the tree merges the changed entries. The subfolder picker
  reads again each time it opens; a drag reads the volumes when it starts; the thumbnail key has the file's time
  and size, "no image" entries are bounded; items out of view leave the selection; an eject reaches every tab, the
  second list and every window. A folder that cannot be watched is tried again and reported once.
- 2.3: `compress` returns what it left out; tar stores and extracts symbolic and hard links and executable bits
  (`Files::make_link`, `Files::set_executable`); nothing is written through a link of the archive; the index is
  case-sensitive (a typed path in another case still resolves when it is unambiguous); `ArchiveIndex::open` takes
  a stop function; "Extract here" removes its empty folder. A ZIP still stores no links (reported), and a read
  error in the middle of a file still ends the compression.
- 2.4: `notice::post` (app) and `failure::report` (platform) put failures into the status bar of the window last
  used; `xdg-open`'s exit code is read (and an address such as the download page opens at all on Linux).
- 2.5: `DirReader::volumes`: mount points below the measured folder are not entered, a pseudo file system adds no
  bytes, cloud folders are entered. Still the apparent size, and hard links count once per name.
- 2.6: the virtual folders of Tags and Dupes list without touching a file and are checked on a thread afterwards;
  an item whose folder is not there stays in the index / result; `tags.tsv` that cannot be read fails the load
  instead of being overwritten; renaming or deleting a tag changes the index only where the file changed.

Without a test of their own (derived from the code, tried by hand in the self-test run only as far as it covers
them): the picker, the drag volumes, the thumbnail key, the eject, the import question, the plugins' worker paths.
Still to be tried on Windows, where the code was only compiled for the platform crate: `Files::make_link`
(`windows/files.rs`), the three `failure::report` calls, cloud folders in sizes (`enter_link`). The versions in
`plugin.toml` of Tags and Dupes were raised after 4.4 (1.1.1).

### Stage 3 – security

| # | Package | Crates | Size |
|---|---|---|---|
| 3.1 | Linux sockets: path sockets in a private folder below `$XDG_RUNTIME_DIR`, peer credentials checked, time limits for silent clients; the plugin host's token no longer on the command line | platform, plugin-host, app | M |
| 3.2 | Temporary files in a private folder, removed at exit (archives, virtual files, self-test, headless state) | app, platform, scripts | S |
| 3.3 | Signed updates for filemar and plugins (decided), HTTPS only, size limits | core, platform, app, scripts | L |
| 3.4 | Windows batch arguments; optional sandbox for thumbnailers | platform | S |

Proposal for 3.3, to be confirmed when the stage starts: the update manifest already names the SHA-256 of every
package and program file, so one signature over the manifest covers them all. The manifest (and each plugin's update
file) gets a detached Ed25519 signature, e.g. in the minisign format; the public key is compiled into filemar; an
update without a valid signature is refused. The private key stays with the publisher, outside the repository;
`publish.py` and `plugins.py` sign when they upload. Versions installed before can still update to the first signed
version; from there on only signed updates are taken.

**Status (2026-11-12): stage 3 is done on Linux** (commits "… (review 3.1)" to "(review 3.4)"); `scripts/test.sh
--cross` passes. The scheme of 3.3 was confirmed with one change: the signatures are made with `ssh-keygen -Y
sign` (an Ed25519 SSH key for releases only) instead of minisign, so neither machine needs another tool.

- 3.1: `filemar_platform::local_socket` (`Listener`, `Stream`) is the one socket of the single instance, the
  peers and the plugin host. Linux: Unix sockets with a path in `$XDG_RUNTIME_DIR/filemar` (else
  `/tmp/filemar-<uid>`), a folder that must belong to this user alone; the other end of every connection must be
  a process of the same user; a name left by a crashed process is taken over under a lock. Windows: named pipes
  as before. Every connection is read on its own thread with a time limit of 5 s (at most 8 at once), and a
  later instance waits at most 10 s for the first one. The plugin host gets the socket name and the token on its
  standard input, not on the command line.
- 3.2: `filemar_platform::temp`: one folder per process, `<temp>/filemar-<pid>-<random>` with mode 0700, removed
  at exit; folders of processes that are gone are removed at the first use. Archive items, nested archives,
  virtual files (Windows), the thumbnailers' output and the self-test's folders are in it. The headless state
  moved to `$XDG_RUNTIME_DIR/filemar-headless` (mode 0700; `scripts/headless.sh dir` prints it). The 100k folder
  of the benchmark stays `<temp>/filemar-bench-100k`: it holds empty files and is reused between runs.
- 3.3: core `update::signature` verifies OpenSSH signatures (`PROTOCOL.sshsig`, Ed25519, namespace
  `filemar-update`) over the manifest / the plugin's update file; the key is `assets/update-key.pub` for filemar
  and `update_key` in `plugin.toml` for a plugin (`plugins.py build` writes filemar's key into its own plugins'
  packages). The signature is read once a newer version is named; missing, foreign or not matching means no
  update. Web addresses must be https (curl `--proto =https --proto-redir =https`, wget `--https-only`, WinHTTP);
  an update file from the web cannot name a local or UNC path; downloads stop at the announced size (1 GiB
  without one). `publish.py` and `plugins.py publish` sign through `scripts/signing.py`, check the result against
  `assets/update-key.pub`, and `plugins.py` merges a published update file only when its signature is valid.
  `docs/releases.md` ("Signing") has the commands.
- 3.4: core `command_line::windows_line` quotes the arguments of a batch file the way Rust's standard library
  does (always quoted, quotes doubled, `%` made inert, line breaks refused). On Linux thumbnailers run in
  bubblewrap when it works on the system (tried once): read-only file system, empty home, `/tmp` and `/run`,
  no network; only the file to show and the output folder are there. glycin and ffmpegthumbnailer were run in it.

**Open after stage 3:**

- **The release key is a test key so far** (made 2026-11-12 without a passphrase; its public line is in
  `assets/update-key.pub`). Before the first public signed release: make the real key with a passphrase and
  replace the line – a build only takes updates signed with a key it was built with. The signed update was not
  run end to end with the real key yet (`publish.py --share`, then an older build that updates from the share).
- Not run on Windows (the platform crate was only compiled for it): the named-pipe wrapper
  `windows/local_socket.rs` with the plugin host's greeting on standard input, `windows/temp_folder.rs`
  (`process_runs`), virtual files in the new temporary folder, the https check before WinHTTP, and a custom
  command that is a `.cmd` with `&`, `%` and quotes in its arguments (`windows_line` is tested, cmd.exe's
  reading of it is not). Named pipes have no time limits, so there a silent client keeps one of the 8 places.
- A path the sandbox cannot bind (not seen, but possible with unusual mounts) gets no thumbnail and a "failed"
  mark, where it got one before; there is no fallback to an unsandboxed run on purpose.
- An older filemar refuses a `plugin.toml` with `update_key` (it rejects unknown fields): plugins are updated
  after filemar. After 4.4: filemar 0.2.0; Git 1.2.1, Dupes 1.1.1, Tags 1.1.1 (Blu-ray unchanged, 1.2.0).
- One self-test run of three failed the check "Own memory with the 100k virtual folder" (122.8 MB, budget 100):
  in that run the own memory was already 49.5 MB after the start instead of 14 MB. It was the first start after
  the headless state moved; the two runs after it passed with the usual numbers. The cause was not found.

### Stage 4 – performance, by cause (numbers from the user's hardware before and after)

| # | Package | Crates | Size |
|---|---|---|---|
| 4.1 | The window no longer renders for every list change: the list notifies only what depends on it (status bar, command states) through versions; tooltips and hover cards are built when shown; the shared global is changed only for real changes | app | L |
| 4.2 | Keymap: direct tables in both directions, rebuilt when a shortcut changes | app | S |
| 4.3 | Per-frame work in the list: cached shortened names, selection and compare sums kept up to date, search results merged instead of sorted again, sets instead of `contains` | app | M |
| 4.4 | Plugin traffic: messages applied once per frame, progress limited in the host, folder events collected per folder in one place, limits for list and selection queries | app, plugin-host, plugins | M |
| 4.5 | Animations through the frame limiter, honoring "Reduce motion" | app | S |
| 4.6 | I/O: trash listed once per undo, cancelled loads stop, `statx` off the shared pool, wake-up instead of the 200 ms poll | core, platform, app | M |
| 4.7 | Memory: decoder limit, thumbnail budget, scrollback rows, search line limit | core, platform, app | M |

Status (2026-11-12): stage 4 done (4.1–4.7), one commit each ("… (review 4.x)"). Numbers on dh-archmini
(release, headless sway on llvmpipe; `FILEMAR_BENCH_ONLY=render,…`): "Frame after a change of the list alone"
(new in the self-test) 1.6–1.8 ms before, 0.5 ms after 4.1; the whole-window frame stays at 1.6 ms. Criterion
before stage 4: no regression against `baseline-dh-archmini.json`.

- 4.1: the bars are cached GPUI views (`app/parts.rs`); `Root` follows its lists through
  `FileList::chrome_stamp` (`list/stamp.rs`); the `render` group checks that a list-only change builds no bar.
  Rules for later work in `docs/gpui-port.md` ("Cached bars").
- 4.4: the plugin pump takes what piled up since its last wake-up (at most 256 events) in one update, so the
  shared state changes – and every window and list hears of it – once per batch, and refreshes the windows once;
  log lines and running calls live in `plugins/journal.rs` (`RefCell`, the settings window follows the logs
  through the `LogsChanged` global), queries and actions no longer touch the shared state. The host's writer paces
  `progress_update` per card and `set_status_item` per item (`runtime/pace.rs`: the first at once, the newest after
  100 ms). Folder events go through one collector (`plugins/folder_events.rs`): each event once however many lists
  show the folder, `FOLDER_CHANGED` at most every 2 s per folder (the rest at the end of the interval). Lists and
  selections for plugins stop at 32 MB of text (`list/plugin_info.rs` `Budget`): the query fails with `FAILED` and
  a line in the plugin's log, `EVENT_SELECTION` is not sent. Tags plugin: the jobs of a round read their folders once
  at its end, and the watcher's echo of its own writes (within 1 s) is not read again (`plugins/tags/src/reread.rs`;
  a change by another program merged into that echo is read only with the folder's next event). Self-test
  (`plugins`): a flood of 300 log lines, progress updates and status texts changes the shared state 3 times (before:
  once per message, 900) and the newest state arrives; `get_list` of the 100k virtual folder 143–144 ms. Not changed
  here: a selection event still carries every path (an API change, 7.2).
- 4.5: looping indicators (search spinner, preview dots, busy bar) are `anim::looping` (`anim/looping.rs`): phase
  from the shared clock, frames through `anim::request_frame`, standing still with "Reduce motion: On"; Quick Look's
  fade and the rubber band's edge scrolling ask through `request_frame` too; a tab drag no longer asks for frames
  of its own (the pointer's events move it; tabs sliding aside still animate). The low frame rate's delayed frame
  now notifies the view that asked instead of refreshing the window (which built every cached bar again). Self-test
  (`search`): the spinner's frame requests during the search – "Off" 3 at once / 0 delayed, "Automatic" on llvmpipe
  0 / 1, "On" 0 / 0 (all OK); headless screenshots show the spinner turning at 20 frames per second on its own.
- Open, found while measuring 4.5 (already failing at 4.4's commit, not caused by 4.5): the `render` group's
  "A change of the list alone builds no bar" fails on dh-archmini with 5 bars built in 30 frames – one `Root`
  notify during the list-only frames (every part observes `Root`).
- 4.6: core `Job::on_end` tells the operations pump when a job ends (the result is ready by then), so a finished
  job no longer waits for the next 200 ms progress poll; the pump reads `busy()` through `read_global` (no
  observer notify). Core `Trash::restore` takes all paths of an undo step and the platform lists the trash once for
  them (before: once per item); `Platform::trash_restore_each` restores items by id with one listing (the
  "Restore" job of plugins), id sets instead of `contains`. `DirReader::read_dir_until` stops a read: the list's
  loader stops at the next chunk when the folder is left (Linux: no `statx` for the rest; Windows: between
  buffers). Linux `statx` runs on a pool of its own (as many threads as CPUs, at most 16 – 8 threads were 4.6 %
  slower on dh-archmini's 12); the getdents buffer is kept per thread and is 256 KB instead of 1 MB (the first
  call fills the whole buffer before the first entry arrives). Self-test (`fileops`): "A cancelled job is reported
  … ms after it ended" – 262 ms without the wake-up (FAILED), 30 ms with it. Criterion `enumerate` against the
  state before 4.6: first entry of 100k files 5.7 → 1.7 ms, the whole listing 43.2 → 43.1–43.7 ms (noise). Not run
  on Windows: the stop in `windows/dir_reader.rs` (cross-checked with clippy only). Still open: the `render` check
  "A change of the list alone builds no bar" (see 4.5), not caused by the operations pump.
- 4.7: the own image decoder (thumbnails, preview pane) reads the header first and takes the decoded size from a
  budget all decodes share (`thumbnail::DECODE_BUDGET`, 128 MB: 42 megapixels RGB); a decode waits in turn until it
  fits, a larger image is not decoded, and the decoders get the budget as allocation limit. The file is no longer
  copied into memory (up to 64 MB per worker before). Before: 80 megapixels per image, 320 MB per worker, three
  workers. The icon cache counts bytes: 32 MB of thumbnails (before 400 units of 256 px, about 105 MB) and 8 MB of
  item icons (before 2,000 icons of any size); a replaced image now leaves the budget. A terminal row that enters
  the scrollback keeps only its cells up to the last one that is not blank (wrapped rows stay whole), also after
  reflow and a width change. The content search reads lines in pieces of 64 KB with an overlap for matches across
  the cut, UTF-16 files as a stream; each worker keeps its buffers from file to file (before: a line of up to
  50 MB twice per worker, a UTF-16 file whole and decoded). Unit tests for each. Self-test (release, all groups):
  passed, own memory with the 100k virtual folder 89.1 MB. Not measured: the speed of the content search (no
  benchmark for it; the per-line work is unchanged). Larger photos than 42 megapixels get no own thumbnail – a
  decoder that scales JPEGs while decoding (not in the dependencies) would lift that.

### Stage 5 – keyboard and dialogs (with the `filemar-ui` rules)

| # | Package | Crates | Size |
|---|---|---|---|
| 5.1 | Focus for buttons, check boxes and radio buttons with a focus ring and Tab order, in dialogs and settings; lists scroll to the selection | app | L |
| 5.2 | Menu bar and menus by keyboard: open, Left / Right, submenu back, highlight in view, hover delay, tall menus | app | M |
| 5.3 | Shortcuts are read from the keymap everywhere (tooltips, status texts); the shortcut editor warns about fixed keys | app, core (texts) | S |
| 5.4 | Text fields: undo, Alt+Left / Right, IME caret; modal overlays; a replaced dialog is answered | app | M |

Status (2026-11-12): done, one commit per package ("… (review 5.x)").

- 5.1: buttons, check boxes, radio buttons, chips, links, swatches, the settings' page list and drop-downs are
  `widgets::focus::Control`s – Tab stops with a 2 px focus ring that shows only after keyboard input; Enter or
  Space clicks a push button, Space a check box or radio button (Enter there is the dialog's default button, as in
  Windows dialogs); text fields and sliders are Tab stops too. Every modal dialog (the hosted ones, the delete /
  extract question, the tab bar's overlays) moves through its own controls with Tab / Shift+Tab and never leaves
  them (`focus::dialog_keys`, key context `Dialog`); the dialogs' own Tab orders are gone. A dialog's Enter steps
  aside while a push button has the focus, so the middle button of a question has a key. A control reached by Tab
  in a scroll area (the settings page) scrolls into view. "Open with" and a plugin's list scroll to the selected
  entry; a plugin's list scrolls inside the dialog (10 rows) and has Page Up / Down, Home and End. Controls of the
  operations panel, its cards and conflicts are passive (a click there keeps the file list's focus). Self-test
  group `keyboard` (new): Tab, Tab, Enter answers the second button; Tab / Shift+Tab stay on a question's buttons;
  Esc cancels; in the settings Tab reaches a check box, Space toggles it, Enter does not, the page scrolls to the
  focused control; a plugin's 60-entry list scrolls with the highlight.
- 5.2: Alt alone and F10 give the menu bar the keyboard (first title highlighted; Left / Right along the titles,
  Down / Up / Enter / Space open the menu with its first entry highlighted, Esc or Alt / F10 again leave it); Left /
  Right in an open bar menu open the neighboring menu (also Right on an entry of a submenu). Left and Esc in a
  submenu close only the submenu. The highlight is scrolled into view; Home / End; every menu is at most as tall as
  the window (minus a margin) and scrolls beyond. Submenus open – and close for another entry – once the pointer
  rests 400 ms (`MENU_HOVER_DELAY`, Windows' default) and stay open while the pointer is inside them; arrow keys
  close a submenu the pointer opened. Tab stays inside a menu. "Alt alone" is reset by any click and when the window
  is activated or deactivated (Alt+Tab). `widgets/menu.rs` became `widgets/menu/` (`entry.rs`, `view.rs`). Self-test
  (`keyboard`, `keyboard_menus.rs`): F10, Right, Down, Right / Left between open menus, Right into a submenu and
  Left out of it alone, Esc, Alt with a click, a 200-entry menu fits the window and scrolls to its last entry. Not
  covered by a test: the hover delay (no pointer moves in the self-test).
- 5.3: texts read the shortcut from the keymap (`commands::with_shortcut` for tooltips, `shortcut_label` for
  sentences) and leave the key out when the command has none: the caption's Close (Close window), Quick Look's Open /
  Close (Open, Quick look), "Copied … – paste with …", "Items in an archive: copy them (…)", the shell help
  (Toggle shell). Left as they are: fixed keys that are not commands (Esc, Alt / F10, Ctrl+mouse wheel in the View
  button's tooltip, the shell's own Ctrl+Shift+C / Ctrl+V). The shortcut editor refuses keys the window handles
  before the keymap – F10, Shift+F10, Tab / Shift+Tab, Ctrl+= while Zoom in keeps its default – and says what they
  do (`app::fixed_use`, unit-tested); its key caps are Tab stops; "Other keys" lists Shift+F10 and Tab. One unused
  German entry removed. Self-test (`keyboard`, `keyboard_keys.rs`): Tab is refused for Refresh and the settings stay
  unchanged; with Paste on Ctrl+Shift+V the copy message names Ctrl+Shift+V.
- 5.4: text fields have undo / redo (`widgets/text_history.rs`: Ctrl+Z, Ctrl+Y, Ctrl+Shift+Z; typing in a row is
  one step ending before a space, deleting in a row is one, paste / cut / a replaced selection are steps of their
  own, a caret move ends a step, a text set from outside clears it; 100 steps). Alt+Left / Right leave the field
  and go Back / Forward (word moves are Ctrl+Left / Right only). The IME's caret counts in its composition
  (`utf16_range_in`), so it is no longer placed by offsets of the whole field (not run: no IME here; unit test).
  While a dialog, the tab bar's overlays or the delete / extract question are open, no shortcut runs and Alt alone
  does nothing (`Root::is_modal`); Tab stays inside them (5.1). A dialog that a new one replaces gets its cancel
  answer first (a plugin or the exit question no longer waits forever); one that cannot be cancelled now (batch
  rename while it renames) stays, and the new one gets its own cancel answer. Self-test (`keyboard`,
  `keyboard_fields.rs`): undo / redo word by word in the pattern field, Alt+Left from the address bar goes back,
  F10 and Tab with the "Close … tabs?" question, a replaced question answered with Cancel.

Stage 5 done (2026-11-12): 5.1–5.4 committed; `scripts/test.sh --cross` passed (all groups, 35 checks in
`keyboard`). Release, headless sway on dh-archmini, three runs each against the state before stage 5 (`9f25af4`):
"Frame, details view of 100k" 1.6–1.7 ms before and after; "Settings window open / close" median 2.3–2.4 → 2.4–2.7 ms
(n=4 per run, about +8 %, within the spread of the runs), maximum 11.0–11.1 → 10.8–11.5 ms (the first open, as
before). Still failing, as before stage 5: the `render` check "A change of the list alone builds no bar". Not run on
Windows: the focus ring and Tab order (GPUI code shared with Linux), the IME caret (Windows IME; unit test only).

### Stage 6 – platform fidelity

| # | Package | Crates | Size |
|---|---|---|---|
| 6.1 | Windows (on the VM, after 0.1): long paths, items from several folders, virtual-file drops, preview host, redirected folders, drive notifications | platform, app | L |
| 6.2 | Linux: file types by name and content, desktop entries, thumbnail validity, `mimeapps.list`, link permissions, `gio` processes, mounts | platform | M |

Status (2026-11-12):

- 6.1 written on Linux, not run: the Windows code was only cross-checked with clippy (the platform library; its
  Windows tests cannot be built here, `criterion` needs a Windows C compiler). The user runs
  `cargo test -p filemar-platform` and the checks below on the VM. Long paths: GPUI embeds its own manifest
  (resource 1, no `longPathAware`), a second one would be a duplicate resource, so the kernel's file functions get
  the `\\?\` / `\\?\UNC\` prefix from 248 characters on (`util::wide_path`, made absolute and normalized first;
  before only `files.rs` had it): the fast folder reader, attributes, free space, owner / ACL, version and
  signature. Shell functions keep the plain path (`util::wide_shell`). Items of several folders (search results,
  a plugin's virtual folder): the drag source is `SHCreateDataObject` over the desktop with the absolute IDs, the
  system menu `SHCreateDefaultContextMenu` over the desktop with the first item's associations; items of one folder
  go through their folder as before. Virtual-file drops: written by a worker thread (the data object as an agile
  reference) while the UI thread waits in `CoWaitForMultipleHandles` handling window messages and COM calls; a
  memory block is written with the descriptor's size (`FD_FILESIZE`), not `GlobalSize`; names are made valid
  (core `NameRules::make_valid`: `:` `?` → `_`, trailing dots, reserved names) and an item that fails does not stop
  the others (the written ones drop, the failed ones are reported); the window is checked to be alive before the
  toolkit gets the drop. Preview host: the host window is the UI thread's own child (placed and hidden there), the
  preview thread has no window and only makes COM calls, so the two threads' input is no longer attached; handlers
  run only out of process (prevhost.exe), as in Explorer; the focus is taken back on the UI thread
  (`PreviewHost::state`). Redirected user folders on a server (UNC or mapped drive) are listed without touching
  them, named from the known folder's description in the registry (`SHLoadIndirectString`). Drive letters: a
  hidden top-level window on an own thread hears `WM_DEVICECHANGE` (volumes and letter changes) instead of a 2 s
  poll for the process' lifetime; a disc inserted also counts now. Also: the system menu's thread hands out a
  thread reference (`SHCreateThreadRef` / `SHSetThreadRef`) and waits, handling messages, until verbs that finish
  later give it back (at most an hour); `Key::string` reads `REG_SZ` and `REG_EXPAND_SZ` explicitly
  (`RRF_NOEXPAND`) and expands the latter itself – the finding was doubtful (`RegGetValueW` documents expanding it
  without `RRF_NOEXPAND`), the code no longer depends on it. Left: the drop target wrapper still reads OLE's
  `OleDropTargetInterface` property (no documented way to reach a target another component registered).
  Windows tests to run: `windows::util` (prefix), `dir_reader` (a folder deeper than 300 characters),
  `dnd` (a drag of items from two folders carries each item), `registry` (expandable strings),
  `locations` (remote folders, the localized name), `drive_watch` (which events count), core `naming`.
  By hand on the VM: "Show more options" and dragging to Explorer from search results across folders; an Outlook
  attachment and a large drop from a remote desktop session (window stays responsive); a preview (PDF / Office)
  while switching files and closing the window; a stick plugged in and ejected, a disc inserted, `net use` /
  `subst`; a verb like "Send to → Compressed folder" on a large folder from the system menu.
  `scripts/test.sh --cross` passed on Linux (all self-test groups) after 6.1 and 6.2: stage 6 done on Linux.

- 6.2 done (Linux, unit tests in the platform crate). A cached thumbnail (and a failure entry) is valid only when
  its `Thumb::MTime` equals the file's time; one without the tag is not. File types by name follow the standard's
  order: whole names (`Makefile`, `meson.build`, case-sensitive `core`), the longest extension, then the other
  patterns (`*.so.[0-9]*`, `README*`, highest weight, then longest pattern). A name that tells nothing is typed by
  content for "Open with" (`linux/mime_magic.rs` reads `mime/magic`: priorities, levels, ranges, masks, word
  sizes; read on first use, at most the 19 KB the rules look at); a start that reads as text (or an empty file) is
  `text/plain`. The file list's icons and type names stay by extension (no file is read for them). "Open with"
  lists entries with `NoDisplay=true` (only `Hidden=true` counts as deleted), runs `Terminal=true` entries in the
  desktop's terminal (`terminal::run_prefix`: `$TERMINAL -e`, `xdg-terminal-exec`, then known terminals with their
  option for a command; `AppInfo::terminal`) and fills field codes inside an argument (`--file=%f`). "Open folders
  with filemar" puts filemar first and keeps the other applications of the line; turning it off removes only
  filemar; the file is written atomically (a link stays a link). The properties of a symbolic link show and change
  its target's owner and mode (a dangling link has none). "Connect to server" waits for every gio it stops (no
  zombies). Local volumes mounted outside /media, /run/media and /mnt (a partition at /home or /data) are drives,
  each device once, not bind mounts or btrfs subvolumes. Not changed: opening reports `xdg-open`'s exit code since
  stage 2.

### Stage 7 – plugin API and host (one API bump for all ABI changes)

| # | Package | Crates | Size |
|---|---|---|---|
| 7.1 | Host: frame limit against the largest image, the writer survives an oversized message, bounded `translate`, manifest fields, plugin ids, `Host` after shutdown | plugin-host, plugin-api | M |
| 7.2 | API 0.6: the dialog rule, the dark color of entries, changed names in folder events, element sizes for the list structs | plugin-api, plugin-host, app, plugins | M |
| 7.3 | Plugins: Git states inside untracked folders, Blu-ray off the plugin's thread, Tags index speed | plugins | S |

Status (2026-11-12):

- 7.1 done (host and API tests). Frames go up to 96 MB (the largest image is 64 MB); the writer replaces a message
  that does not fit – an empty provider answer, else a line in the plugin's log – and goes on, only a broken
  connection ends it; a provider answer over the limit is refused where its provider can be named. `translate`
  interns only translations; a text without one is returned as the argument itself (API 0.6, see 7.2). The host
  never frees a plugin's context or unmaps its library while it runs; after `shutdown` the context is closed, so a
  thread left running sends nothing (queries fail at once). The fault plugin joins its threads. Manifests: unknown
  fields are ignored; plugin ids start with a letter or digit, do not end with a dot, are not names Windows reserves
  and are unique regardless of case.
- 7.2 done (API 0.6, plugins on `api = "0.6"`, IPC revision 6). Every array element starts with its `size` and is
  read by it (`abi::elements`, used by the SDK's sinks and the host's readers), so elements can grow once older
  minors are accepted; `FmItem` / `FmTrashItem` call their byte size `bytes`. `FmSidebarEntry::color_dark` reaches
  the navigation pane. `FOLDER_CHANGED` names the changed items (the collector merges the names of an interval, at
  most `EVENT_PATHS_MAX` = 10,000, else none = the whole folder); the Tags plugin reads only those items and builds
  the folder's marks from its index (`Store::folder_items`, a range of the sorted index). `EVENT_SELECTION` carries
  the count in `value` and the paths only up to `EVENT_PATHS_MAX`. The dialog rule of 0.2 is part of 0.6's list.
  Self-test `plugins` 99 passed.
- 7.3 done (unit tests in each plugin). Git: an untracked or ignored folder that is (or holds) the shown folder
  gives every item its state (the innermost reported folder decides; the worker lists the folder's names), and on
  Windows the folder prefix is matched regardless of case. Blu-ray: the disc check and the player start run on the
  plugin's own thread (`starter.rs`, joined when the plugin is dropped); VLC's address is percent-encoded (not
  tried with VLC). Tags: a folder read reconciles only the folder's range of the index with sets, the navigation
  pane's counts take one pass, and the tooltip and the delete question say "1 item". Versions: filemar 0.3.0, Git
  1.3.0, Blu-ray 1.3.0, File tags 1.2.0, Duplicate finder 1.2.0 (all on API 0.6).

### Alongside every stage – tests and tools

- Self-test: a fresh configuration on Linux, the exit status checked, cases for the copy items, the Cancel button and
  maximize / restore; no use of the user's real trash.
- Unit tests: tar path traversal, hostile media headers, case-insensitive file operations.
- Scripts: `--add-new`, the `.deb` from `publish/`, the release tag's commit, `Exec=` quoting, uninstall undoing the
  folder association.
- German texts: one word per term.

Status of the Windows checks (2026-11-13): everything left to try on Windows is now a script that stays in the
repository. `scripts/windows-checks.ps1` runs the three parts in turn. The automated part is `scripts/test.ps1
-Release`, whose `cargo test` now includes the Windows-only tests of the copy engine (`windows/files_tests.rs`:
named streams, hidden / system files and their replacement, progress and cancel of `CopyFileEx`, the creation
time of a move's copy, paths beyond 300 characters, links and junctions, archive links), of the shell's view of a
terminal (`pty_tree`), of named pipes (`local_socket`) and of batch-file arguments as `cmd.exe` reads them
(`windows/shell_tests.rs`, the test binary is the program behind the batch file). `scripts/check-install.ps1`
installs, replaces a running filemar, uninstalls through the "Installed apps" command and checks that nothing is
left. `install.ps1` now undoes "Open folders with filemar" and "Start with Windows" (when they lead to its
program), keeps `%VAR%` entries of the PATH unexpanded and asks for elevation for `-System` (the scripts item and
the `install.ps1` findings under "Scripts, self-test and tests"; `install.sh` still does neither). What needs a
person is `scripts/manual-checks.ps1` with the list in `scripts/manual-checks.psd1` (46 checks in 9 topics, test
files prepared, answers recorded). None of it has run on Windows yet; the Windows tests pass clippy on Linux
(`scripts/test.sh --cross`).

### Results of the first Windows run (2026-11-13, VM, commit 558ebac)

The user ran `scripts/windows-checks.ps1` and stopped the checks by hand after check 11 of 46. The other 35
checks are too much to do by hand: they stay in the list, but do not ask for a complete run again.

Bugs the user found by hand:

- **Maximize button:** a single click does nothing. Only a double click on the button maximizes, probably
  because the title bar's double-click handling takes the first click.
- **Snap keys:** Win+Up, Win+Down, Win+Left and Win+Right do nothing. Dragging the window against a screen edge
  does not snap it either.
- **Status bar:** after the status bar is turned off and on again, its right-hand part (the text and the "snap
  edges") is drawn at the left of the status bar instead of at the right.
- **Tray:** the user found no "keep running in the tray" option in the settings. It is on the page "Windows and
  tray" (`prefs/pages.rs` `windows`) and stays greyed out until "Show an icon in the notification area" is on, so
  it is hard to find. The page name and the dependency need a look.
- **Second start (bug in the checklist):** the step text `"…\filemar.exe" C:\Windows` only echoes the string in
  PowerShell. It needs `& "…\filemar.exe" C:\Windows`. Not yet checked with the right command.

Skipped by the user: AltGr characters, undo and redo in a text field, input method. Passed: title bar
double-click, frame and theme.

Automated part (`test.ps1 -Release`):

- **`cargo test` failed in `filemar-core` on Windows.** In
  `update::plugin::tests::a_web_file_may_not_name_local_or_unencrypted_packages` and
  `update::tests::a_web_manifest_may_not_name_local_or_unencrypted_packages`, a package next to an update file on
  a share comes out as `/srv/up\f.tar.gz`, because the join uses `\` on Windows. The tests expect `/`.
- **The Windows-only tests probably did not run.** `cargo test --workspace` stops after the first failing test
  binary, so the platform crate (`windows/files_tests.rs`, `shell_tests.rs`, `pty_tree`, `local_socket`) is
  most likely still untested. `test.ps1` and `test.sh` should pass `--no-fail-fast`.
- **Self-test, group "Plugin API":** 98 passed, 1 failed. The FAILED line is only in the VM's
  `target\selftest\20261113-080844\selftest.log`.
- **Self-test, memory budget (release build, VM with WARP):**
  - own memory with the 100k virtual folder is 141.6 MB;
  - at the end it is 108.4 MB;
  - the budget is 100 MB.
  These are phase 17's open Windows memory numbers.

Install (`check-install.ps1`, 30 of 33 passed), all three failures in the check script:

- **"PATH stays an expandable string" after the first install: `String`.** The install folder was already on the
  VM's PATH, which was a `REG_SZ` (from an older install), so `install.ps1` did not write it. After the uninstall
  and the second install, the PATH is an `ExpandString`. `install.ps1` should also repair the value's kind when
  the folder is already there.
- **"folder association undone (Directory / CLSID…)": the default verb is 'FileMan', expected 'filemar'.** The VM
  already had "Open folders with filemar" on (default `filemar`, `filemarPrevious` = `FileMan`). The uninstall
  correctly brought back FileMan. The check took the default before the test (`filemar`) as the expected value;
  when that default is `filemar`, it should expect `filemarPrevious` instead.

### Work on the VM after the first run (2026-11-13, Claude, release build)

Every item of the run above, with what became of it:

- **Update tests (`/srv/up\f.tar.gz`): done.** The code was right (a package next to a manifest on a share is a
  native path, joined with the native separator); the tests compared strings. They compare paths now.
- **`--no-fail-fast`: done** in `test.ps1` and `test.sh`. The Windows-only tests then ran for the first time; 7
  failed, all fixed (each failed before and passes now):
  - a copy onto a file in the way deleted that file: `CopyFileEx`'s HRESULT came out as an `io::Error` of unknown
    kind, so "already exists" was not recognized (`windows/files.rs` `win32_error`);
  - batch file arguments: `back\"slash` reached the program as two arguments merged with the next ones; the
    backslashes before a quote are doubled now (core `command_line`);
  - a drag of items from several folders carried no file list (`SHCreateDataObject` over the desktop); built from
    a shell item array now (`windows/pidl.rs`);
  - Recycle Bin: of two items of one path deleted in the same second the older came back (the shell reports whole
    seconds); ties are broken by the `$I` file's `FILETIME` (`windows/recycle.rs`);
  - Tags: a deleted file read like an untagged one on Windows (its stream is missing either way), so listing a tag
    could not tell gone from untagged; `look` asks the file now. Its folder test used `/` paths (fixed);
  - the restore test used the 8.3 temporary path (`SCHULT~1`), the Recycle Bin the long one (test fixed).
  `pty_tree` and `local_socket` passed at once. The leftovers of the failed trash tests were removed from the
  Recycle Bin.
- **Self-test "Plugin API": not a separate bug.** The failed line is the memory check "Own memory with the 100k
  virtual folder" (below).
- **Memory: cause found, nothing trimmed** (dhat heap profile of the group `plugins` on the VM,
  `test.ps1 -HeapProfile -Groups plugins`):
  - WARP and the driver do not count: own memory is mimalloc's alone (after start own 41.6 MB, private memory with
    the driver 45.8 MB).
  - The live Rust heap peaks at 110 MiB in the 100k virtual folder check: the list loading the 100k items 25 MiB,
    the plugin message pump 32 MiB, decoding the plugin's messages (query, contributions, folder data) 29 MiB, and
    14 MiB are the self-test's own 100k path lists (`plugins_ui.rs:223`), which the check counts too. These are the
    same code paths as on Linux, where the check passed with 89 MB.
  - Windows reports mimalloc's **committed** memory, Linux the **resident** pages of its mappings. At the end the
    live heap is 50.9 MiB while 108.4 MB are committed: about 57 MB are free blocks mimalloc keeps committed (not
    decommitted after the purge delay, e.g. pages of threads that ended). The 141.6 MB at the peak are the 110 MiB
    plus that overhead.
  - To decide with the user: measure Windows like Linux (working set of mimalloc's regions instead of the commit
    charge), leave the self-test's own data out of the figure, try `mi_collect(true)` before the measurement to see
    how much is reclaimable, and lower the peak of the plugin pump / decoding (folder data in pieces).
  - Decided (user, 2026-11-13): the self-test's own data leaves the figure. Done: the fault plugin makes the 100k
    paths of "Select 100000 paths" itself (`select … numbered`), and polling for the folder data reads one row
    instead of copying all 100k. Linux, release, groups `plugins,memory`: before 95.5 / 100.9 MB (the second run
    failed the budget), after 95.2 / 95.3 / 95.9 MB. Windows (committed memory, where the self-test's freed lists
    stayed counted) not measured again yet. The plugin pump's peak is the user's separate plugin topic; measuring
    like Linux and `mi_collect` are not decided.
- **Install check: done, 33 of 33 passed.** `install.ps1` makes a `REG_SZ` PATH an expandable string also when the
  folder is already on it (`check-install.ps1` now sets up that case before the second install); the check
  expects the default from `filemarPrevious` when "Open folders with filemar" was on before. `Directory\shell` was
  exported before and is identical afterwards (FileMan stays the previous default, filemar the default).
- **Checklist "Second start": done**, the step says `& "{filemar}" C:\Windows`.
- **Maximize button: done.** GPUI on Windows consumes the release of an element with a click handler, so the
  system never toggled; filemar toggles itself now, the hit test area stays `Max`. Checked by screenshot and in the
  self-test (`windows`: a press on the button arms no window move, one click maximizes, a second restores – real
  clicks through `SendInput`).
- **Snap keys: no filemar bug.** "Snap windows" is off on the VM (`WindowArrangementActive = 0`); with it off
  Win+Left / Win+Right and edge dragging do nothing for any app. Win+Up / Win+Down worked already with the old
  build; on the user's side the RDP client most likely kept the Windows key (it must be set to "on the remote
  computer"). With Snap turned on for the test, the old and the new build snap left / right and back; the self-test
  checks all four keys (Left / Right only when Snap is on) and Snap was switched off again. Snap layouts on hover
  need Snap on as well: not seen on the VM.
- **Status bar: done.** It took only its content's width (no `w_full`), so the right-hand items and the resize
  grip followed the text – already after the start, not only after off / on. Self-test check of its width.
- **Tray option: done** (decided with the user after comparing Teams, Slack, Spotify, Discord, Telegram): Settings →
  General → "Startup and background" holds "Start minimized" (greyed while the autostart is off), "When the last
  window is closed, keep filemar running in the background" and "Minimize to the notification area instead of the
  taskbar". The switch "Show an icon in the notification area" is gone: the icon is there while one of the last two
  is on (`Settings::tray_icon`, unit test), and for a start minimized at sign-in. The search also finds them by
  "tray", "background", "close" (German: "Hintergrund", "Infobereich" …). The page "Windows and tray" is now
  "Windows and tabs". Checked on the VM: closing the last window keeps filemar running, a second start brings a
  window back (check 7 passed with the right command), turning the option off lets Alt+F4 end filemar. Windows 11
  puts a new tray icon into the overflow (^) at first.
- **`scripts\ui.ps1`** (new): window screenshots, click / double click / drag, keys through `SendInput` with the
  Windows key, window positions, `-Id` for one process.

Checks 11–46 of `manual-checks.psd1`:

- 11 Focus in dialogs: passed (Settings: a focus ring after the first Tab, Tab cycles inside the dialog,
  Shift+Tab goes back). Space was not pressed: the checkboxes on that page change the real autostart and folder
  association. Note: Tab walks the page list item by item before it reaches the page's controls.
- 24 Clipboard: passed, checked through the formats Explorer uses (an Explorer window opens in filemar while "Open
  folders with filemar" is on): Ctrl+C in filemar puts the file list with "Preferred DropEffect" 5 (copy) on the
  clipboard; a file list with effect 2 (cut, as Explorer's Ctrl+X) pasted with Ctrl+V in filemar moves the file.
- 20 Recycle Bin: passed (Del, the Recycle Bin folder in filemar lists it with its original place, Restore puts it
  back with its date).
- 22 Show more options: the Windows menu opens for one item and its verbs work (Mount); not tried with two search
  results.
- 29 Quick look: text shows, arrow keys switch files, Esc closes and no `prevhost` stays behind. **New finding:**
  the PDF goes to Edge's preview handler (`prevhost.exe` and WebView2 start), but the area stays empty after
  12 s on the VM (WARP); not investigated.
- 27 Preview pane: shows the PDF as text. By design: the pane passes `native = false`, Windows preview handlers are
  used in quick look only (`docs/fileman-features.md` names them for quick look). The checklist expects handlers in
  the pane: the check text or the design needs a decision.
- 37 Disc: Mount from "Show more options" works, the drive appears in the navigation pane (as "DVD Drive (F:)",
  without the label "FILEMAR_BD" that Explorer shows). **New bug:** Eject in filemar fails with "Cannot remove F:\:
  Access is denied. (os error -2147024891)" – the KB165721 lock / dismount of the volume needs more rights than
  a user has for a mounted image; Explorer ejects it (the image was dismounted by hand afterwards).
- 41 Shells: PowerShell 7 starts in the folder, input, colors and line wrapping are right (cmd / Git Bash not tried).
- 42 Terminal follows the list: passed once "Shell follows folder" is on (off by default, the check should say
  so); `R&D 50%` arrives quoted with `Set-Location -LiteralPath`.
- 43 No cd into a running program: passed (nothing typed into `ping -t`, after Ctrl+C the terminal follows again).
- 13 Copy progress in the UI: the 2 GB `big.bin` (sparse) copies in under a second on the VM, so pause and cancel
  cannot be caught by hand; the panel lists the operation as done. The engine's progress and cancel are covered by
  the unit tests.
- 21 Search results to Explorer: passed. Both results (`search\a\report.txt`, `search\b\report.txt`) dragged into a
  real Explorer window arrive as two items from their own folders ("Moving 2 items"; same drive, so Explorer moves),
  the first with content A; the second stops at Explorer's "Replace or Skip" because both have the same name – the
  fixture cannot show "A and B side by side" in one folder (the check text needs other names or two targets).
  The files were put back afterwards.
- 23 Explorer to filemar: passed for a plain drag into the file list (moved, same drive). Not tried: Shift / Ctrl,
  dropping onto a folder or a tab (`ui.ps1` cannot hold modifiers during a drag).
- 28 Thumbnails: passed for PNG and JPEG in the large icon view. Note: "Show thumbnails" is off in a new
  configuration, so a new user sees type icons first. No videos on the VM.
- 30 Send to → Compressed folder: passed (`long.zip` appears, filemar stays responsive; the zip was deleted again).
- 31 Open with: passed (the Windows dialog "Select an app", Notepad "Just once" opens `sample.pdf`; the PDF
  default stays SumatraPDF).
- 33 Open folders with filemar: passed in the settings: off brings back FileMan as the default verb, on sets
  filemar again, the three class keys are byte for byte as before (`reg export` compared). That folders really
  open in filemar was seen today: the user's filemar was started from Firefox with Downloads. Note: on the VM the
  association and the autostart entry point at `target\release\filemar.exe` (a development build).
- 34 Start with Windows: passed (off removes the Run entry and it leaves the startup list, on writes it back
  unchanged).
- 12 Menus by keyboard: passed (F10 shows the bar and opens menus, arrows move, Right on a plain item goes to the
  next menu, Alt alone highlights "File" like Explorer). Deviation: one Esc closes the menu **and** leaves the
  bar's keyboard mode (Explorer goes back to the bar first); the self-test expects that on purpose.
- 13–18 copy engine (progress / cancel, named streams, hidden and system, read-only, long paths, links and
  junctions): covered by the Windows unit tests of `WindowsFiles` (`windows/files_tests.rs`), passed after the
  fixes above; pause in the UI not tried.
- 35 Drive letters (`subst`): **new bug, fixed** – the navigation pane noticed the letter, an open "This PC" did
  not (only after F5). It reads the drives again now; the self-test group `network` checks it with `subst`.
- 38 This PC: drives with labels listed (C:, D:, E:, S: share, Z:).
- Not checkable here: 19 move to another drive, 36 USB stick (no second drive / stick), 25 paste from the RDP host
  (needs the client side), 26 Outlook (only with the user's mailbox), 10 IME, 8 AltGr (US layout), 32 run as
  administrator (UAC on the secure desktop: needs the user), 39 share list and 40 network change (the VM is on the
  company network over RDP; unplugging would end the session), 44–46 plugins (Git / VLC / plugin packages not
  installed on the VM).
- All checks 11–46 are done or listed as not checkable above.
- The address bar takes "This PC" as a relative path (`C:\Windows\This PC`) instead of the virtual folder.
- A folder that cannot be read shows the HRESULT as the OS code ("os error -2147024894"); the same conversion as
  the copy bug above, elsewhere (folder reading, eject: "os error -2147024891"). `windows/files.rs`
  `win32_error` could serve every place that turns a `windows::core::Error` into an `io::Error`.
- Eject of a mounted disc image fails (see 37).
- A drive's label is missing in the navigation pane for a mounted image (see 37).
### Decisions after the first Windows run (user, 2026-11-13)

- **Memory on Windows:** measure like Linux – the working set of mimalloc's regions instead of the commit charge –
  and try `mi_collect(true)` before the measurement to see how much is reclaimable. Then measure Windows again.
- **Windows preview handlers in the preview pane:** a setting "Use Windows previews in the preview pane", off by
  default; quick look keeps using them always. The checklist's check 27 follows the setting.
- **Esc in the menu bar:** like Explorer – the first Esc closes the open menu and keeps its title highlighted in
  the bar (arrows move to the next menu), the second Esc leaves the bar. The self-test expectation changes.
- **Defaults stay off:** "Show thumbnails" and "Shell follows folder" stay off in a new configuration; features
  that cost performance are off by default. The check texts (28, 42) say to turn them on first.
