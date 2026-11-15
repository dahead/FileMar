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

**Windows** – unpack the ZIP into a folder of your choice and start `filemar.exe`.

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
cargo test               # unit tests and the 600-line limit per code file
```

The first build fetches Zed's repository for GPUI, the UI framework, and takes several minutes. Release builds with
a version bump: `scripts/build.sh` (Linux) or `.\scripts\build.ps1` (Windows); packages: `scripts/deploy.sh` or
`.\scripts\deploy.ps1`.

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
| **Navigation pane** | Folder tree, pinned folders, favorites, bookmarks, drives, network, trash |
| **Address bar** | Breadcrumbs with subfolder picker and completion |
| **Background operations** | Copy and move with progress, pause and cancel |
| **Undo and redo** | Ctrl+Z takes back rename, move, copy and delete; Ctrl+Y does it again |
| **Batch rename** | Search and replace, patterns, regex, live preview |
| **Search** | Filter as you type, search subfolders, search file contents |
| **Quick filters** | By size, date and type |
| **Archives** | Open ZIP and tar archives like folders, create tar archives, extract 7z |
| **Quick look** | Space previews images, text, Markdown and code |
| **Preview pane** | The selected file beside the list |
| **Embedded terminals** | Your shell as a tab or split beside the files |
| **Properties** | Sizes, dates, permissions and file hashes |
| **Git** | The state of every file in a repository as a column |
| **Trash** | Browse, restore and empty it |
| **Drives** | Mount, eject, network drives with live state |
| **Folder colors** | Mark folders; the color shows in list, tab and address bar |
| **Themes** | Light, dark and eight color schemes |
| **Custom commands** | Your own programs and scripts in menus and the toolbar |
| **Keyboard shortcuts** | Every command, freely assignable |
| **Languages** | English and German |

## Why filemar

**Fast.** A folder with 100,000 files shows its first rows in under 10 ms. Visited folders open instantly.

**Small.** About 12 MB of memory after start. One program file, nothing else to install.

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
| Dual pane | ✓ | | ✓ | ✓ | ✓ | ✓ | ✓ | |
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
| Network | list the shares of a server |
| Compare files | by checksum and content |
| Stability | review for bugs and memory leaks |
| License | choose one |

## License

To be decided.
