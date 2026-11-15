<div align="center">

<img src="assets/linux/filemar.png" width="96" alt="">

# filemar

**A fast, lightweight file manager for Windows and Linux.**

Browser-style tabs, dual pane, embedded terminals – and 100,000 files on screen in milliseconds.

[Download](https://codeberg.org/dahead/FileMar/releases) · [Features](#features) · [Build](#build-from-source)

![filemar](docs/images/screenshot.png)

</div>

> filemar is in development and has not reached 1.0. Linux is the best-tested platform.

## Install

Get the package for your system from the [releases page](https://codeberg.org/dahead/FileMar/releases).

**Windows** – unpack the ZIP and run in PowerShell:

```powershell
.\install.ps1
```

**Linux** – unpack the tarball and run:

```sh
./install.sh
```

An AppImage and a `.deb` package are available as well. filemar keeps itself up to date.

filemar's own plugins (Git, file tags, duplicate finder, Markdown and code preview, …) come along, turned off: turn
them on in Settings → Plugins, or all at once with `.\install.ps1 -EnablePlugins` / `./install.sh --enable-plugins`.

## Build from source

You need [Rust](https://rustup.rs/). On Windows also the Visual Studio C++ build tools, on Linux a C toolchain and
the X11/Wayland development headers.

```sh
git clone https://codeberg.org/dahead/FileMar.git
cd FileMar
cargo build --release
```

On Linux `make` covers the usual steps: `make build`, `make install` (build and install for the current user),
`make test`, `make plugins`, `make deploy`; `make` alone lists all targets.

The first build takes several minutes. More in [docs/development.md](docs/development.md).

## Features

| | |
|---|---|
| **Tabs** | Like in a browser: reorder, duplicate, reopen, move between windows |
| **Tab groups** | Colored, named and collapsible |
| **Tab sessions** | Save a set of tabs under a name and load it later |
| **Session restore** | All windows, tabs and terminals come back on start |
| **Five views** | Details, List, Tiles, medium and large icons |
| **Columns** | Sort, group, reorder and hide them |
| **Dual pane** | A second file list; F5 copies, F6 moves to the other side |
| **Command palette** | Jump to any folder, tab or command with Ctrl+P |
| **Navigation pane** | Folder tree, favorites, drives, network, trash |
| **Address bar** | Breadcrumbs with subfolder picker and completion |
| **Background operations** | Copy and move with progress, pause and cancel |
| **Undo** | Ctrl+Z takes back rename, move, copy and delete |
| **Batch rename** | Search and replace, patterns, regex, live preview |
| **Search** | Filter as you type, search subfolders, search file contents |
| **Quick filters** | By size, date and type |
| **Archives** | Open ZIP and tar archives like folders, extract 7z |
| **Quick look** | Space previews images, text and folders (Markdown, code, JSON, tables and ZIP contents with plugins) |
| **Preview pane** | The selected file beside the list |
| **Embedded terminals** | Your shell as a tab or split beside the files |
| **Properties** | Sizes, dates, permissions and file hashes |
| **Trash** | Browse, restore and empty it |
| **Drives** | Mount, eject, network drives with live state |
| **Folder colors** | Mark folders; the color shows in list, tab and address bar |
| **Themes** | Light, dark and eight color schemes |
| **Custom commands** | Your own programs and scripts in menus and the toolbar |
| **Keyboard shortcuts** | Every command, freely assignable |
| **Plugins** | Git status, file tags, duplicate finder, disk usage treemap, Blu-ray playback, Markdown preview, code and data preview, media columns, folder and file compare |
| **Languages** | English and German |

## Why filemar

**Fast.** A folder with 100,000 files shows its first rows in under 10 ms. Visited folders open instantly.

**Small.** About 12 MB of memory after start. One program file, nothing else to install.

**The same everywhere.** One app with the same features and shortcuts on Windows and Linux.

**Never blocks.** Slow disks and unreachable network drives do not freeze the window.

**Safe plugins.** Plugins run in their own process. A crashing plugin never takes filemar down.

## Comparison

| | filemar | Explorer | Files | Directory Opus | Total Commander | Double Commander | Dolphin | Nautilus |
|---|:-:|:-:|:-:|:-:|:-:|:-:|:-:|:-:|
| Windows | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | | |
| Linux | ✓ | | | | | ✓ | ✓ | ✓ |
| Tabs | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| Tab groups | ✓ | | | | | | | |
| Dual pane | ✓ | | ✓ | ✓ | ✓ | ✓ | ✓ | |
| Embedded terminal | ✓ | | | | | | ✓ | |
| Batch rename | ✓ | | | ✓ | ✓ | ✓ | | ✓ |
| Undo | ✓ | ✓ | ✓ | ✓ | | | ✓ | ✓ |
| Archives as folders | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ | |
| Command palette | ✓ | | ✓ | | | | | |
| Plugins | ✓ | | | ✓ | ✓ | ✓ | ✓ | ✓ |
| Free | ✓ | ✓ | ✓ | | | ✓ | ✓ | ✓ |

## Roadmap

| | |
|---|---|
| Plugin API | finish |
| Windows | test on real hardware |
| Network | list the shares of a server |
| Stability | review for bugs and memory leaks |
| License | choose one |

## License

To be decided.
