<p align="center">
  <img src="assets/readme/logo.png" width="112" alt="filemar logo">
</p>

<h1 align="center">filemar</h1>

<p align="center">
  <b>A fast, keyboard-friendly file manager for Linux and Windows.</b><br>
  Familiar like Explorer, with split view, a built-in terminal, folder compare and new ways to look at your files.
</p>

<p align="center">
  <a href="https://github.com/dahead/FileMar/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/dahead/FileMar?label=release&color=2f6fdb"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows-2f6fdb">
  <img alt="Languages" src="https://img.shields.io/badge/languages-English%20%7C%20Deutsch-555">
</p>

<p align="center">
  <img src="assets/readme/main.png" alt="filemar showing holiday photos as large thumbnails, with the preview pane on the right">
</p>

<p align="center">
  <a href="#features">Features</a> ·
  <a href="#the-window">The window</a> ·
  <a href="#views">Views</a> ·
  <a href="#comparison">Comparison</a> ·
  <a href="#download">Download</a> ·
  <a href="#install">Install</a>
</p>

## Features

- **Fast** – a GPU-drawn interface that stays smooth in big folders; icons, thumbnails and other slow work run in the background.
- **Tabs and split view** – tabs, tab groups and saved tab sessions; two folders side by side, with copy or move to the other half in one key.
- **Built-in terminal** – shells in tabs below or beside the file list, opened right in the current folder.
- **Compare and sync** – compare two folders by time, size or content, copy the differences across, and keep folders in sync with rsync after a preview.
- **Duplicate finder** – finds identical files by checksum, selects all but one per group, and can replace the copies with hard links.
- **Search** – filter as you type, search subfolders and file contents, narrow by kind, size, date or tag, and keep searches in the sidebar.
- **Tags** – color tags stored in the files themselves, so they travel along when files are copied.
- **Servers** – SFTP, FTP and FTPS built in on both systems, plus SMB and WebDAV; passwords are never written to disk.
- **Archives** – open ZIP and tar archives like folders, extract them (also 7z), and compress to ZIP or tar.
- **Batch rename** – find and replace with regular expressions, counters and case changes, with a live preview.
- **Shelf** – collect files from several folders, then copy or move all of them in one go.
- **File operations** – queued per drive, reorderable, with undo and redo.
- **Keyboard first** – command palette, quick jump to any folder or tab, custom commands and freely assignable shortcuts.
- **Safe updates** – filemar updates itself and only installs updates signed by the publisher.

<p align="center">
  <img src="assets/readme/split-view.png" width="49%" alt="Split view with two folders and the preview pane">
  <img src="assets/readme/terminal.png" width="49%" alt="Built-in terminal below the file list">
</p>

## The window

<p align="center">
  <img src="assets/readme/parts.png" alt="The filemar window with its parts named: title bar with the tab bar, navigation bar with address bar and search box, command bar with its groups, navigation pane, file list in the Columns view with parent, active and peek column, preview pane and status bar">
</p>

## Views

Besides details, list, tiles and icons, filemar can show a folder in ways that make sizes, structure and age easy to see.

<table>
  <tr>
    <td width="50%"><img src="assets/readme/view-sunburst.png" alt="Sunburst view"><br><b>Sunburst</b> – where the space goes, ring by ring</td>
    <td width="50%"><img src="assets/readme/view-treemap.png" alt="Treemap view"><br><b>Treemap</b> – each file a box as large as the file</td>
  </tr>
  <tr>
    <td><img src="assets/readme/view-metro.png" alt="Metro map view"><br><b>Metro map</b> – the folder tree as metro lines</td>
    <td><img src="assets/readme/view-fsn.png" alt="3D file system view"><br><b>FSN</b> – fly through the folder tree in 3D</td>
  </tr>
  <tr>
    <td><img src="assets/readme/view-landscape.png" alt="3D landscape view"><br><b>3D landscape</b> – folders as platforms, files as blocks</td>
    <td><img src="assets/readme/view-platformer.png" alt="2D platformer view"><br><b>Platformer</b> – run, jump and tidy up</td>
  </tr>
</table>

Also included: icicle, timeline, calendar heatmap, library and a first-person view.

## Comparison

| | filemar | Explorer | Files (Nautilus) | Dolphin | Thunar | PCManFM |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| Linux and Windows | ✓ | – | – | (✓) | – | – |
| Tabs | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| Split view | ✓ | – | – | ✓ | ✓ | ✓ |
| Preview pane | ✓ | ✓ | (✓) | ✓ | (✓) | – |
| Built-in terminal | ✓ | – | (✓) | ✓ | – | – |
| Command palette | ✓ | – | – | ✓ | – | – |
| Compare folders | ✓ | – | – | – | – | – |
| Duplicate finder | ✓ | – | – | – | – | – |
| Folder sync | ✓ | – | – | – | – | – |
| Size charts (sunburst, treemap) | ✓ | – | – | (✓) | – | – |
| Batch rename with regular expressions | ✓ | – | (✓) | (✓) | ✓ | – |
| Search in file contents | ✓ | ✓ | ✓ | ✓ | – | ✓ |
| Saved searches | ✓ | ✓ | – | ✓ | – | – |
| Tags | ✓ | (✓) | (✓) | ✓ | – | – |
| SFTP / FTP | ✓ | (✓) | ✓ | ✓ | ✓ | ✓ |
| Open archives like folders | ✓ | ✓ | (✓) | ✓ | (✓) | (✓) |
| Queued file operations | ✓ | – | – | – | (✓) | – |

✓ built in · (✓) partly, experimental, or with an add-on or separate app · – not available

## Download

Every release has one ZIP per system, each with its SHA-256 checksum.

| System | File |
|---|---|
| Linux (x86-64) | `filemar-<version>-linux-x86_64.zip` and `.sha256` |
| Windows 10 / 11 (x64) | `filemar-<version>-windows-x86_64.zip` and `.sha256` |

**[Download the latest release](https://github.com/dahead/FileMar/releases/latest)**

## Install

filemar is a single program file: no installer and no administrator rights needed.

### Linux

```sh
# check the download
sha256sum -c filemar-<version>-linux-x86_64.zip.sha256

# unpack and start
unzip filemar-<version>-linux-x86_64.zip
./filemar-<version>/filemar
```

To get filemar into the application menu, install it for your user:

```sh
cd filemar-<version>
install -Dm755 filemar         ~/.local/bin/filemar
install -Dm644 filemar.desktop ~/.local/share/applications/filemar.desktop
install -Dm644 filemar.png     ~/.local/share/icons/hicolor/256x256/apps/filemar.png
```

filemar needs Wayland or X11, `libxkbcommon`, `fontconfig` and `curl` or `wget`. Vulkan is optional: without it filemar
draws on the CPU.

### Windows

1. Check the download in PowerShell; it prints `True` when the file is intact:
   ```powershell
   (Get-FileHash filemar-<version>-windows-x86_64.zip).Hash -eq (Get-Content filemar-<version>-windows-x86_64.zip.sha256).Split()[0]
   ```
2. Unpack the ZIP into a folder of your own, for example `%LOCALAPPDATA%\Programs\filemar`, so filemar can update
   itself there.
3. Start `filemar.exe`. If SmartScreen warns about an unknown app, choose **More info → Run anyway**.

### After installing

- **Default file manager:** Settings → General → *Open folders with filemar*. Folders and drives then open in filemar;
  this can be undone at any time.
- **Updates:** filemar checks for new versions by itself; *Help → Check for updates* does it right away.
- **Getting around:** `Ctrl+Shift+P` opens the command palette, `Ctrl+P` jumps to a folder or tab, `Ctrl+Shift+D`
  splits the view, ``Ctrl+` `` opens a terminal and `Space` shows a quick look of the selected file.
