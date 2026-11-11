# filemar

A fast, lightweight file manager for **Windows and Linux**. filemar combines an Explorer-like look with browser-style
tabs and tab groups, a second file list, embedded terminals, quick look and background file operations with undo – and
opens a folder with 100,000 files in a few milliseconds. It is written in Rust and draws its UI on the GPU with
[GPUI](https://www.gpui.rs/), the UI framework of the Zed editor.

> **Status:** in development, not released as 1.0 yet. Linux is the best-tested platform; Windows builds and passes
> the functional self-tests, testing on real hardware is in progress.

![filemar](docs/images/screenshot.png)

## Installation

Download the package for your system from the [releases page](https://codeberg.org/dahead/FileMar/releases).

### Windows

1. Unpack `filemar-<version>-windows-x86_64.zip`.
2. In PowerShell, in the unpacked folder:
   - `.\install.ps1` – for the current user (`%LOCALAPPDATA%\Programs\filemar`): Start menu entry, PATH, entry in
     "Installed apps"; filemar updates itself. `-Desktop` adds a desktop shortcut.
   - `.\install.ps1 -System` – for all users (`%ProgramFiles%\filemar`), from an administrator PowerShell.
3. `.\install.ps1 -Uninstall` (or "Installed apps") removes it again; your settings stay.

If PowerShell blocks the script: `powershell -ExecutionPolicy Bypass -File .\install.ps1`.

### Linux

- **Tarball / ZIP** (`filemar-<version>-linux-x86_64.tar.gz`): unpack and run `./install.sh` (for the current user,
  `~/.local`, filemar updates itself) or `sudo ./install.sh --system` (all users, `/usr/local`).
  `./install.sh --uninstall` removes it. The script names missing system libraries together with the install command
  of your distribution.
- **AppImage** (`filemar-<version>-x86_64.AppImage`): make it executable and start it; it updates itself.
- **Debian / Ubuntu** (`filemar_<version>-1_amd64.deb`): `sudo apt install ./filemar_<version>-1_amd64.deb`;
  updates come with the package manager.

filemar needs Wayland or X11; a GPU is not required (see [Graphics](#graphics)).

### Building from source

Requirements: [Rust](https://rustup.rs/) (rustup installs the right version by itself) and

- **Windows:** Visual Studio or the Build Tools with "Desktop development with C++". Build from PowerShell, not Git
  Bash (its `link` hides the MSVC linker).
- **Linux:** a C toolchain and the X11/Wayland development headers, e.g. on Debian/Ubuntu:
  `sudo apt install build-essential pkg-config libx11-dev libxkbcommon-dev libwayland-dev`.

```sh
git clone https://codeberg.org/dahead/FileMar.git
cd FileMar
cargo build --release      # target/release/filemar and filemar-plugin-host
```

The first build downloads and compiles GPUI and takes several minutes. Then install the build with
`.\scripts\install.ps1` (Windows) or `./scripts/install.sh` (Linux), or start `target/release/filemar` directly.

## Features

**Windows, tabs and sessions**
- Several windows in one process, each with its own tabs; the whole session (windows, tabs, groups, shells) is
  restored on start – on Windows also after a system restart
- Chrome/Firefox-style tabs in the title bar: reopen closed tabs and windows, duplicate, move to another window,
  drag & drop between windows, tabs tinted with the folder color, optional full path as the title
- **Tab groups**: colored, named, collapsible (the tabs slide into the group's chip), movable as a whole
- **Tab sessions**: save a window's tabs under a name and load them later
- Full screen (F11, Shift+F11 also hides everything but the tab bar or the current tab), tray icon, minimize to tray,
  start with the system, single or multiple instances

**Views**
- Details, List, Tiles, medium and large icons – all smooth with 100,000 files
- Sortable, movable, hideable columns, incl. dates accessed/changed, image dimensions and media duration
- Group by type, date or size; zoom the icon size with Ctrl+wheel; thumbnails
- Folder colors, shown in the list, address bar, navigation pane and tab
- Light, dark or system theme plus eight color schemes; English and German; date format of your choice

**Navigation**
- Breadcrumb address bar with subfolder picker and completion, history, recent folders
- Command palette (Ctrl+P / Ctrl+K: folders, tabs, commands; Ctrl+Shift+P: commands only)
- Type-ahead in every view, mouse back/forward buttons, keyboard focus cycle (Tab / F6)
- Navigation pane with folder tree, Pinned, Favorites (folders and files), Quick access, This PC, drives, network,
  Recycle Bin / Trash; GTK bookmarks on Linux, Explorer's pins and OneDrive / SharePoint on Windows
- Network drives with live state (unreachable ones grayed out, never blocking), reconnect / disconnect;
  removable drives: mount, unmount, eject; connect to SMB / SFTP / FTP / WebDAV servers (Linux)

**Second file list (dual pane)**
- A second list beside the first (Ctrl+Shift+D) with its own folder and history; F5 copies, F6 moves to it

**File operations**
- Copy, cut, paste (Explorer- and desktop-compatible clipboard), drag & drop in, out and between windows
- All operations run in the background with progress, pause and cancel; conflicts are resolved inline
- **Undo** (Ctrl+Z) for rename, move, copy, new folder and delete to the Recycle Bin / Trash
- **Batch rename** with search/replace (also regex), patterns (`{name}`, `{n}`, `{date}`, …), case conversion and
  live preview
- Recycle Bin / Trash as a folder: restore, delete permanently, empty
- Symbolic and hard links (paste as link), select by pattern, paste an image or text from the clipboard as a file

**Search and filter**
- Filter the current folder as you type (wildcards `*` and `?`), search in subfolders, full-text search
- Quick filters for size, date, files/folders and type, shown as removable chips

**Archives**
- Open ZIP, `.tar`, `.tar.gz`, `.tar.xz` and `.tar.zst` like folders; extract these and `.7z`; compress to ZIP;
  protected against "zip slip", never overwrites existing files

**Preview and details**
- Preview pane and quick look (Space; arrow keys move on): images, text, Markdown, JSON; on Windows also the
  system's preview handlers (PDF, Office, …); syntax highlighting for source code
- Properties: all times, sizes, owner and permissions, link target, file version and signature (Windows), hashes
  (SHA-256, SHA-1, MD5, SHA-384, SHA-512, compared with a hash in the clipboard); folder sizes on demand

**Embedded terminals**
- Real terminals inside filemar: as a tab or split beside/below the file list, several per tab, following the
  folder (PowerShell, cmd on Windows; your shell – bash, zsh, fish, … – on Linux); Ctrl+\` shows/hides them

**Customizing**
- Settings with search across all pages, your own keyboard shortcuts, export / import of the settings
- Custom commands: your own programs and scripts for the selection or folder, with placeholders, as menu entry or
  command bar button
- Replace Explorer as the default for folders (Windows)
- Self-update from the release page (or your own update sources)

**Plugins** (installed under Settings → Plugins, available separately)
- **Git**: Git column, colored names and the branch in the status bar
- **File tags**: colored tags stored in the files themselves, filter, sort and group by tag
- **Duplicate finder**: finds files with the same content and lets you pick which copies to delete
- **Blu-ray**: plays Blu-ray discs and DVDs with mpv or VLC from the drive's context menu

## Highlights

- **Fast by design.** Folders are read in large batches and shown while the details arrive, names live in compact
  arenas, sorting and filtering work on index vectors, visited folders are cached and kept current. Targets: first
  rows of a 100,000-file folder in under 10 ms, cached folders and tab switches in under 1 ms, frames under 4 ms. The
  UI thread never touches the disk.
- **Small.** About 12 MB of own memory after start on Linux; one program file plus the plugin host, no runtime to
  install.
- **One app for Windows and Linux** with the same features, shortcuts and look on both.
- **Built for the keyboard.** Every function is a command: in the menus, the command palette and freely
  assignable shortcuts.
- **Safe plugins.** Plugins run in a separate process; a crashing or hanging plugin is restarted or turned off, never
  takes filemar down.
- **Never blocks.** Unreachable network drives, slow disks and large searches run on workers with a time limit and can
  be canceled at any time.

## Comparison

| | filemar | Windows Explorer | Files | Directory Opus | Total Commander | Double Commander | Dolphin | Nautilus |
|---|---|---|---|---|---|---|---|---|
| Windows | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ◐ | – |
| Linux | ✓ | – | – | – | – | ✓ | ✓ | ✓ |
| Tabs | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| Tab groups (colored, collapsible) | ✓ | – | – | – | – | – | – | – |
| Dual pane | ✓ | – | ✓ | ✓ | ✓ | ✓ | ✓ | – |
| Embedded terminal | ✓ | – | – | – | – | – | ✓ | – |
| Built-in batch rename | ✓ | – | – | ✓ | ✓ | ✓ | ◐ | ✓ |
| Undo for file operations | ✓ | ✓ | ✓ | ✓ | – | – | ✓ | ✓ |
| Archives browsable like folders | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | – |
| Command palette | ✓ | – | ✓ | – | – | – | – | – |
| Plugins | ✓ | ◐ | – | ✓ | ✓ | ✓ | ✓ | ✓ |
| Open source | ✓ | – | ✓ | – | – | ✓ | ✓ | ✓ |
| Price | free | built in | free | paid | shareware | free | free | free |

✓ yes · ◐ partly (Explorer: shell extensions; Dolphin: experimental Windows builds, simple numbering only for
renaming several files) · – no. As far as we know (November 2026) – corrections are welcome.

## Graphics

GPUI draws on the GPU: Vulkan on Linux, DirectX 11 on Windows. Machines without a GPU (virtual machines, remote
desktop) use the system's software renderer (WARP on Windows, llvmpipe on Linux); filemar notices it and reduces
animations.

## To do

- Finish the plugin API
- Test Windows on real hardware: memory, performance, the Windows-only features
- "This PC" and `\\server` share lists in the network view
- Compare two files (checksum, byte by byte)
- Review all crates for bugs and leaks; long-running memory check
- Check with real hardware: network and removable drives, tray icon on GNOME / KDE
- Decide on and add a license

## License

To do – not decided yet. Until a license is added, all rights are reserved.

---

Developers: building, tests and releases are described in [`docs/development.md`](docs/development.md).
