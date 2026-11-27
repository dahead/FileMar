<div align="center">

<img src="assets/linux/filemar.png" width="96" alt="">

# filemar

**A fast, lightweight file manager for Windows and Linux.**

Browser-style tabs, split view, folder comparison, SFTP, embedded terminals, sixteen views – and 100,000 files on
screen in milliseconds.

[Download](https://codeberg.org/dahead/FileMar/releases) · [Features](#features) · [Build](#build-from-source)

![filemar](docs/images/screenshot.png)

</div>

> filemar is in development and has not reached 1.0. Linux is the best-tested platform.

## Install

Get the package for your system from the [releases page](https://codeberg.org/dahead/FileMar/releases).

**Windows** – unpack the ZIP and run in PowerShell:

```powershell
.\install.ps1             # for the current user; -System (administrator) for all users
.\install.ps1 -Uninstall  # removes it again (also under Settings > Apps > Installed apps)
```

If scripts are blocked: `powershell -ExecutionPolicy Bypass -File .\install.ps1`. Without installing, `filemar.exe`
also runs from any folder.

**Linux** – unpack the archive and run:

```sh
./install.sh             # for the current user; sudo ./install.sh --system for all users
./install.sh --uninstall # removes it again
```

An AppImage and a `.deb` package are available as well. filemar keeps itself up to date (the `.deb` through the
package manager).

## Build from source

You need [Rust](https://rustup.rs/) (the version in `rust-toolchain.toml` is installed automatically). On Windows
also the Visual Studio C++ build tools ("Desktop development with C++"; build from PowerShell, not Git Bash), on
Linux a C toolchain and the X11/Wayland development headers (Debian/Ubuntu:
`build-essential pkg-config libx11-dev libxkbcommon-dev libwayland-dev`).

```sh
git clone https://codeberg.org/dahead/FileMar.git
cd FileMar
cargo build --release    # target/release/filemar(.exe)
```

The UI framework is GPUI from Zed, as filemar's fork maynard, included in `3rdparty/GPUI/maynard/`; the first build
compiles it and takes several minutes and several GB in `target/`. Release builds: `scripts/build.sh` (Linux) or
`.\scripts\build.ps1` (Windows), a public build with a version bump with `--dist`/`-Dist`; packages:
`scripts/deploy.sh` or `.\scripts\deploy.ps1`.

## Features

| | |
|---|---|
| **Tabs** | Like in a browser: reorder, duplicate, reopen, move between windows |
| **Tab groups** | Colored, named and collapsible |
| **Tab sessions** | Save a set of tabs under a name and load it later |
| **Session restore** | All windows, tabs and terminals come back on start |
| **Classic views** | Details, List, Tiles, medium and large icons |
| **Explore views** | A 3D landscape of the folder and its subfolders; a timeline as a skyline with one tower per date, lit windows for recent files and a night-to-dawn sky; a 3D view after SGI's File System Navigator; the folder tree as a metro map; a first-person walk through the folder; a 2D platformer level per folder – all with selection, opening, drag and drop |
| **Data views** | The sizes below a folder as icicle, treemap or sunburst; a calendar heatmap with one square per day of changed files and the chosen days' files beside it; a library with the files as books and a shelf per subfolder – they follow changes on disk and also show search results |
| **Folder views** | A tab keeps its view, zoom, sort and columns while it browses; a folder whose look you save opens with its own |
| **Columns** | Sort, group, reorder, resize and hide them; folders before or after the files; shaded rows; the name column fills the view |
| **Split view** | Two tabs side by side, each with its own list and shells; Ctrl+Shift+D splits, F7 copies and F8 moves to the other half |
| **Compare** | Compare the two halves by date and size, by size or by content, also with their subfolders; F9 jumps to the next difference, what differs is copied with one click |
| **Duplicates** | Find duplicate files in folders, select all but one per group (keep the oldest, newest, shortest path …), delete, move or replace them with hard links |
| **Disk usage** | What takes the space below a folder, scanned in the background: icicle, treemap or sunburst, zoom into folders |
| **Command palette** | Ctrl+P jumps to any folder or tab, Ctrl+Shift+P runs any command |
| **Navigation pane** | Folder tree, favorites (folders and files), drives, network, trash; F2 renames and Del deletes in place, drag to reorder favorites, tags, saved searches and sections; favorites and tabs follow renamed folders |
| **Address bar** | Breadcrumbs with folder menus and completion, or a classic path; pasted addresses are cleaned up, Paste and go opens the clipboard's address; hold Back or Forward for the history |
| **Background operations** | Copy and move with progress, pause and cancel; a queue per drive runs long jobs one after another, reorder and start them in the jobs tab (Ctrl+J) |
| **Shelf** | Collect files from several folders, then copy or move them in one go; a flyout or pinned below the preview |
| **Undo and redo** | Ctrl+Z takes back rename, move, copy and delete; Ctrl+Y does it again |
| **Batch rename** | Search and replace, patterns, regex, live preview; F2 again while renaming selects the next part of the name |
| **Search** | Filter as you type, search subfolders and file contents, open the results in a new tab |
| **Saved searches** | A folder with its criteria, opened as a live tab from the navigation pane, Go menu or palette; edit, rename and undo, manage them in the settings |
| **Quick filters** | By size, date and type |
| **Archives** | Open ZIP and tar archives (also .gz, .xz, .zst) like folders, create ZIP and tar archives, extract 7z |
| **Quick look** | Space previews images, text, Markdown and code; on Windows also PDF, Office documents and mail |
| **Preview pane** | The selected file beside the list |
| **Embedded terminals** | Your shell as a tab, below or beside the files; add your own shells |
| **Properties** | Sizes, dates, permissions and file hashes |
| **Trash** | Browse, restore and empty it |
| **Drives** | Mount, eject, network drives with live state |
| **Cloud** | The folders of OneDrive, Google Drive, Nextcloud, ownCloud, Dropbox, iCloud Drive and Box in the navigation pane, grouped by account, each one can be hidden; the sync state of Windows' cloud files |
| **Connect to server** | SFTP, FTP and FTPS built in, SMB and WebDAV shares, on both systems (on Windows with an optional drive letter), remembered servers; passwords are never stored |
| **rsync sync pairs** | A local folder synced to a server or another folder with rsync over ssh: preview, progress, cancel, last run in the navigation pane |
| **File tags** | Colored tags like Finder's, stored in the files themselves (`user.xdg.tags`, shared with other tools); dots in every view, a Tags column, Ctrl+Alt+1…9, a filter chip, and the tags in the navigation pane show all their items |
| **Folder colors** | Mark folders; the color shows in list, tab and address bar |
| **Themes** | Light, dark and eight color schemes; Ctrl+mouse wheel zooms the navigation pane and the preview text |
| **Custom commands** | Your own programs and scripts in menus and the toolbar |
| **Keyboard shortcuts** | Every command, freely assignable |
| **Languages** | English and German |

## Why filemar

**Fast.** A folder with 100,000 files shows its first rows in under 10 ms. Visited folders open instantly.

**Small.** About 14 MB of own memory after start (without the graphics driver). One program file, nothing else to install.

**The same everywhere.** One app with the same features and shortcuts on Windows and Linux.

**Never blocks.** Slow disks and unreachable network drives do not freeze the window.

**No GPU needed.** filemar draws with the GPU (Vulkan on Linux, DirectX 11 on Windows) and falls back to the
system's software renderer in virtual machines and remote sessions.

## Comparison

| | filemar | Explorer | Files | Directory Opus | Total Commander | Double Commander | Dolphin | Nautilus |
|---|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| Windows | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | | |
| Linux | ✓ | | | | | ✓ | ✓ | ✓ |
| Tabs | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| Tab groups | ✓ | | | | | | | |
| Dual pane / split view | ✓ | | ✓ | ✓ | ✓ | ✓ | ✓ | |
| Compare folders | ✓ | | | ✓ | ✓ | ✓ | | |
| Find duplicates | ✓ | | | ✓ | ✓ | ✓ | | |
| File tags | ✓ | | ✓ | ✓ | | | ✓ | |
| Embedded terminal | ✓ | | | | | | ✓ | |
| Batch rename | ✓ | | | ✓ | ✓ | ✓ | | ✓ |
| Undo | ✓ | ✓ | ✓ | ✓ | | | ✓ | ✓ |
| Archives as folders | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | |
| Command palette | ✓ | | ✓ | | | | | |
| Free | ✓ | ✓ | ✓ | | | ✓ | ✓ | ✓ |

## Roadmap

| | |
|---|---|
| Windows | test on real hardware |
| Network | list the shares of a server on Linux |
| Checksums | verify a file against a `.sha256` or `.md5` file next to it |
| Git | show modified, new and ignored files and the branch |
| File stacks | files that belong together (`photo.raw` + `photo.jpg`, versions of a report) as one entry |
| Permissions | for several items at once and whole folders, owner and group |
| License | choose one |

## License

To be decided.
