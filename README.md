<h1 align="center">
  <img src="assets/readme/logo.png" width="72" align="center" alt="filemar logo: a small purple night imp peeking over a folder">
  filemar
</h1>

<p align="center">
  <b>A fast, keyboard-friendly file manager for Linux, Windows and macOS.</b><br>
  Familiar like Explorer, with split view, a built-in terminal, folder compare and new ways to look at your files.
</p>

<p align="center">
  <a href="https://github.com/dahead/FileMar/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/dahead/FileMar?label=release&color=2f6fdb"></a>
  <img alt="Platforms" src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows%20%7C%20macOS-2f6fdb">
  <img alt="Languages" src="https://img.shields.io/badge/languages-English%20%7C%20Deutsch-555">
</p>

<p align="center">
  <a href="assets/readme/main.png"><img src="assets/readme/main.png" alt="filemar showing holiday photos as large thumbnails, with the preview pane on the right"></a>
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
  Several name patterns at once (`*.jpg;*.png`), file contents that hold any of several texts (`"a";"b"`) or all of
  them (`"a" "b"`); searches run in the background with progress, pause and cancel, and Back and Forward show their results again.
- **Tags** – color tags stored in the files themselves, so they travel along when files are copied; any color you like,
  and new installations start with tags such as Important, To do, Waiting and Done.
- **Favorites and folder colors** – drop folders and files on the favorites in the sidebar; favorites carry a small star
  on their icon, and folders can get any color, picked from a palette, a color dialog or right from the screen.
- **Themes** – 36 light and dark themes, from Light, Dark and High contrast to Gotham, Phosphor, Blueprint, Amber monitor
  or Terracotta, or simply the system's setting.
- **Group by** – group a folder by type, size, a date or tag in details, list, tiles, icons, columns and the picture,
  music and video views, with group heads that collapse their group or select all of it.
- **Office** – a planner in a 3D office: projects with their files, tasks, notes and working time on a pinboard, a wall
  calendar and a desk, with a timer, reminders and suggestions for what else belongs to a project.
- **Pictures** – a picture view of large tiles: cropped to squares, whole, or in lines that keep each picture's aspect
  ratio; zooming makes the pictures larger.
- **Music and video** – a music view of cover tiles that shows the playing track's spectrum or waveform, and a video
  view that shows stills as the pointer moves over a video and plays it right in its tile.
- **Servers** – SFTP, FTP and FTPS built in on all three systems, plus SMB and WebDAV; passwords are never written to disk.
- **Archives** – open ZIP and tar archives like folders, extract them (also 7z), and compress to ZIP or tar.
- **Batch rename** – a list of find-and-replace rules with regular expressions, counters and case changes, built-in and
  own presets, and a live preview in which single items can be left out or given a name by hand.
- **Shelf** – collect files from several folders, then copy or move all of them in one go.
- **File operations** – queued per drive, reorderable, with undo and redo.
- **Thumbnails ahead** – thumbnails for a whole folder, or a folder with everything below it, made in the background, so
  scrolling through photos never waits.
- **Your command bar** – show or hide each group of buttons, or fold a group into one button with a menu; groups fold by
  themselves when the window gets narrow. The context menu comes classic or modern, with icons for the common commands.
- **Keyboard first** – command palette, quick jump to any folder or tab, custom commands and freely assignable shortcuts;
  Tab and F6 reach every part of the window, the command bar and the preview pane included.
- **Safe updates** – filemar updates itself and only installs updates signed by the publisher.

<p align="center">
  <a href="assets/readme/split-view.png"><img src="assets/readme/split-view.png" width="49%" alt="Split view with two folders and the preview pane"></a>
  <a href="assets/readme/terminal.png"><img src="assets/readme/terminal.png" width="49%" alt="Built-in terminal below the file list"></a>
</p>

## The window

<p align="center">
  <a href="assets/readme/parts.png"><img src="assets/readme/parts.png" alt="The filemar window with its parts named: title bar with the tab bar, navigation bar with address bar and search box, command bar with its groups, navigation pane, file list in the Columns view with parent, active and peek column, preview pane and status bar"></a>
</p>

## Views

The everyday views, each with the preview pane beside it and tags as colored dots:

<table>
  <tr>
    <td width="50%"><a href="assets/readme/view-details.png"><img src="assets/readme/view-details.png" alt="Details view of a documents folder with tagged files and a text preview"></a><br><b>Details</b> – sortable columns for date, type, size and more</td>
    <td width="50%"><a href="assets/readme/view-list.png"><img src="assets/readme/view-list.png" alt="List view of a recipes folder with a Markdown preview"></a><br><b>List</b> – many names at a glance, in columns</td>
  </tr>
  <tr>
    <td><a href="assets/readme/view-tiles.png"><img src="assets/readme/view-tiles.png" alt="Tiles view of a downloads folder with type and size under each name"></a><br><b>Tiles</b> – large icons with type and size</td>
    <td><a href="assets/readme/view-icons.png"><img src="assets/readme/view-icons.png" alt="Large icons view of wallpapers as thumbnails with an image preview"></a><br><b>Icons</b> – pictures as thumbnails, medium or large</td>
  </tr>
  <tr>
    <td colspan="2" align="center"><a href="assets/readme/view-columns.png"><img src="assets/readme/view-columns.png" width="50%" alt="Columns view with the folders on the way side by side and a code preview"></a><br><b>Columns</b> – the folders on the way side by side, a peek into the next one</td>
  </tr>
</table>

filemar can also show a folder in ways that make sizes, structure and age easy to see:

<table>
  <tr>
    <td width="50%"><a href="assets/readme/view-sunburst.png"><img src="assets/readme/view-sunburst.png" alt="Sunburst view"></a><br><b>Sunburst</b> – where the space goes, ring by ring</td>
    <td width="50%"><a href="assets/readme/view-treemap.png"><img src="assets/readme/view-treemap.png" alt="Treemap view"></a><br><b>Treemap</b> – each file a box as large as the file</td>
  </tr>
  <tr>
    <td><a href="assets/readme/view-metro.png"><img src="assets/readme/view-metro.png" alt="Metro map view"></a><br><b>Metro map</b> – the folder tree as metro lines</td>
    <td><a href="assets/readme/view-fsn.png"><img src="assets/readme/view-fsn.png" alt="3D file system view"></a><br><b>FSN</b> – fly through the folder tree in 3D</td>
  </tr>
  <tr>
    <td><a href="assets/readme/view-landscape.png"><img src="assets/readme/view-landscape.png" alt="3D landscape view"></a><br><b>3D landscape</b> – folders as platforms, files as blocks</td>
    <td><a href="assets/readme/view-platformer.png"><img src="assets/readme/view-platformer.png" alt="2D platformer view: files stand on platforms above the ground, folders are pipes in a tunnel below it, a lift leads to every storey"></a><br><b>Platformer</b> – files on platforms, folders in tunnels: run, jump, take the lift</td>
  </tr>
  <tr>
    <td colspan="2" align="center"><a href="assets/readme/view-office.png"><img src="assets/readme/view-office.png" width="50%" alt="3D office with a wall calendar, a pinboard with a project's tasks and notes, and the project's papers on the desk"></a><br><b>Office</b> – projects, tasks and their files on a pinboard and a desk</td>
  </tr>
</table>

Also included: picture, music and video views, icicle, timeline, calendar heatmap, library and a first-person view.

## Comparison

| | filemar | Explorer | Files (Nautilus) | Dolphin | Thunar | PCManFM |
|---|:---:|:---:|:---:|:---:|:---:|:---:|
| Linux, Windows and macOS | ✓ | – | – | (✓) | – | – |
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

Every release has one archive per system; GitHub shows the SHA-256 checksum next to each file.

| System | File |
|---|---|
| Linux (x86-64) | `filemar-<version>-linux-x86_64.tar.gz` |
| Windows 10 / 11 (x64) | `filemar-<version>-windows-x86_64.zip` |
| macOS 12 or later (Apple Silicon) | `filemar-<version>-macos-aarch64.zip` |

**[Download the latest release](https://github.com/dahead/FileMar/releases/latest)**

## Install

filemar is a single program file (on macOS an app): no installer and no administrator rights needed.

### Linux

```sh
# check the download: compare with the checksum on the release page
sha256sum filemar-<version>-linux-x86_64.tar.gz

# unpack and start
tar xf filemar-<version>-linux-x86_64.tar.gz
./filemar-<version>/filemar
```

To get filemar into the application menu, install it for your user:

```sh
cd filemar-<version>
install -Dm755 filemar         ~/.local/bin/filemar
install -Dm644 filemar.desktop ~/.local/share/applications/filemar.desktop
install -Dm644 filemar.png     ~/.local/share/icons/hicolor/256x256/apps/filemar.png
```

filemar needs Wayland or X11, `libxkbcommon`, `fontconfig`, ALSA (`libasound`) and `curl` or `wget`. Vulkan is optional:
without it filemar draws on the CPU. `ffmpeg` is optional too: it gives the video view its stills and playback.

### Windows

1. Check the download in PowerShell; the result must match the checksum on the release page:
   ```powershell
   (Get-FileHash filemar-<version>-windows-x86_64.zip).Hash
   ```
2. Unpack the ZIP into a folder of your own, for example `%LOCALAPPDATA%\Programs\filemar`, so filemar can update
   itself there.
3. Start `filemar.exe`. If SmartScreen warns about an unknown app, choose **More info → Run anyway**.

### macOS

filemar is not signed by Apple, so macOS blocks its first start.

1. Unpack the ZIP and move `filemar.app` to the **Applications** folder; only from there can it update itself.
2. Start it once; macOS refuses. Then choose **System Settings → Privacy & Security → Open Anyway**.
3. To see protected folders and the trash, allow filemar under **Privacy & Security → Full Disk Access**. macOS may ask
   again after an update.

`ffmpeg` is optional (`brew install ffmpeg`): it gives the video view its stills and playback. Shortcuts use `Cmd` where
Linux and Windows use `Ctrl`.

### After installing

- **Default file manager:** Settings → General → *Use filemar as default file manager (OS-wide)*. Folders and drives
  then open in filemar; this can be undone at any time. On macOS, drives and what other programs show in the Finder go
  to filemar. A folder double-clicked in the Finder stays there, macOS allows nothing else; dropped on filemar's Dock
  icon it opens in filemar.
- **Updates:** filemar checks for new versions by itself; *Help → Check for updates* does it right away.
- **Getting around:** `Ctrl+Shift+P` opens the command palette, `Ctrl+P` jumps to a folder or tab, `Ctrl+Shift+D`
  splits the view, ``Ctrl+` `` opens a terminal and `Space` shows a quick look of the selected file.
