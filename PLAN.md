# filemar – Plan

filemar is a fast, lightweight file manager written in Rust for **Windows and Linux**, with a GPUI interface. Its
feature set is modeled on FileMan (`../fileman`, C#/WPF), used as a functional reference only: no compatibility with
FileMan (settings, update channel, command line, names) is required.

**Scope:** every feature in `docs/fileman-features.md` (FileMan's feature list, copied into this repo) is available
in filemar on Windows and Linux – in filemar itself or, since phase 23, in one of filemar's own plugins.

This file holds only what is open. What is done lives in the code and in the git history.

## Status

| Phase | State |
|---|---|
| 0–21 | **done**, checked on Linux (headless sway); on Windows built, self-test passed on the VM, many parts never tried by hand (list below) |
| 22 – Plugin API | **in progress**: API 0.6, host with crash / hang recovery, Settings → Plugins, plugins Git, Blu-ray, File tags, Duplicate finder; Linux checked headless, the self-test group `plugins` passes on the Windows VM |
| 23 – Lean core: features into plugins | **in progress**: Markdown, code and data preview, media columns and the Makefile done; next is the `compare` plugin |

## Rules for all work

### Performance targets

Requirements, not wishes; a regression > 10 % on the user's hardware must be fixed. 100,000 files in one folder,
local SSD, warm OS cache, release build:

| Operation | Target |
|---|---|
| First rows visible after opening the folder | **< 10 ms** |
| Complete listing (all 100k entries with size, dates, attributes) | **< 60 ms** Windows, **< 50 ms** Linux |
| Reopening a cached folder / switching tabs | **< 1 ms** |
| Sorting by any column | **< 15 ms** (names: < 10 ms) |
| Filter per keystroke | **< 5 ms** |
| Frame time while scrolling / selecting | **< 4 ms** |
| Applying watcher changes (e.g. 1,000 new files) | **< 5 ms**, selection and scroll position kept |
| Memory for the 100k listing | **< 20 MB** |
| App start to first usable window | **< 150 ms** |
| filemar's own memory (self-test, incl. the 100k virtual folder) | **≤ 100 MB** |

The listing streams (first batch after a few milliseconds, cached folders without touching the disk); cold caches and
network shares are measured separately and never block the UI. Measured with criterion (`scripts/bench.sh` /
`bench.ps1` against `benchmarks/baseline-<host>.json`) and the self-test (`FILEMAR_BENCH`).

### Defaults

- Features that cost performance are **off by default** (user, 2026-11-13): "Show thumbnails", "Shell follows
  folder", Windows previews in the preview pane. Check texts and tests turn them on first.

### Deliberate differences from FileMan

| FileMan | filemar | Why |
|---|---|---|
| Zoom (Ctrl+wheel, Ctrl+Plus/Minus) cycles the views | Zoom changes the icon size of the current view; the view is chosen in View | user's decision (2026-11-07) |
| Settings page "System" | its contents are on the other pages | fewer pages, each setting where it is looked for |
| Sidebar: Pinned, Favorites, Quick access, OneDrive, This PC | the same, plus Bookmarks (GTK, Linux) and Network | Linux has both kinds of locations |
| Embedded conhost windows | a terminal emulator in the app (ConPTY / PTY) | works on Linux too |
| Windows-only features (system menu, preview handlers, OneDrive, run as administrator) | Windows only, behind the `Platform` trait; Linux gets XDG folders, GTK bookmarks, mounts | |

## Phase 22 – Plugin API (open part)

- [ ] Memory peak of the plugin message pump and of decoding plugin messages in the 100k virtual folder (about
  61 MiB of the 110 MiB peak on Windows; user's own topic): e.g. folder data in pieces.
- [ ] Not run with real programs on Windows: Git plugin (git), Blu-ray plugin (VLC / mpv), installing plugin packages.
- Later option: run a single plugin in a process of its own.

## Phase 23 – Lean core: built-in features become plugins

Decided by the user (2026-11-13): filemar keeps only the essential features; the rest moves into filemar's own
plugins (`plugins/`) and its code leaves the app. Stay in filemar: Copy hash (the updater needs `hash.rs`), the
search (names and contents), opening and extracting ZIP files.

- [ ] `compare`: folder compare (View → Compare the two lists) moves into a plugin, together with comparing two
  files (user, 2026-11-13). With exactly two files selected (in one list, or one in each of the two lists), the
  command "Compare files" (palette, context menu) compares them by checksum (both hashes side by side) or byte by
  byte (stops at the first difference and reports its offset), on the plugin's thread with progress and Cancel;
  different sizes are reported at once without reading. A plugin setting decides whether a dialog comes first
  (checksum and algorithm, or byte by byte) or the files are compared byte by byte right away and only the result
  is shown.
- [ ] Authenticode signature in Properties (Windows) as a plugin (Properties provider).
- [ ] Shipping: every plugin filemar develops is part of filemar's packages – installed and set up, but turned off;
  a setup flag can turn them on.
- [ ] Last, in a phase and session of its own: "Connect to server" (Linux, `gio mount`) as a plugin; needs API 0.7
  with a masked text field in plugin dialogs (approved by the user).

## Decided, not done yet (user, 2026-11-13)

- [ ] **Memory on Windows:** the self-test measures mimalloc's committed memory there (108.4 MB at the end of the
  release self-test on the VM, about 57 MB of it free blocks still committed), the resident pages on Linux. Measure
  Windows like Linux (working set of mimalloc's regions), try `mi_collect(true)` before the measurement to see how
  much is reclaimable, then measure again.
- [ ] **Windows previews in the preview pane:** a setting "Use Windows previews in the preview pane", off by
  default; quick look always uses them. Manual check 27 follows the setting.
- [ ] **Esc in the menu bar** (File · Edit · View …, opened by keyboard): like Explorer – the first Esc closes the
  open menu and keeps its title highlighted in the bar (arrows move to the next menu), the second Esc leaves the
  bar. The self-test's expectation changes with it.

## Todo (no phase yet)

- [ ] **Text viewer plugin** (user, 2026-11-12): when the path of a text file is pasted into the address bar, a new
  tab opens with the file in a read-only text editor; the same for Markdown files.
- [ ] **Active tab marked on the left edge** (user, 2026-11-13): the active tab shows its bright bar along its left
  edge instead of along the top (`tabs/paint.rs`; same color as today: the group color, else the accent).
- [ ] **Where new tabs open** (user, 2026-11-13): a setting with three choices – next to the current tab (today,
  `TabSet::open` inserts after the active tab), always at the left end, always at the right end. Pinned tabs stay in
  front; a reopened closed tab keeps returning to where it was.
- [ ] **Soak test:** the self-test in a loop for hours; own memory must stay flat.
- [ ] **Release key:** the key in `assets/update-key.pub` is a test key without a passphrase. Before the first public
  signed release: make the real key with a passphrase, replace the line (a build only takes updates signed with the
  key it was built with) and run a signed update end to end (`publish.py --share`, then an older build updates).
- [ ] Drag out of filemar on X11 (GPUI's X11 backend has no drag source).
- [ ] Search results do not follow changes made by other programs in searched subfolders (only filemar's own
  operations).

## Not verified yet

Windows (built and clippy clean; the self-test passes on the VM with WARP; everything below never tried by hand):

- Memory and performance numbers on real hardware (testers; the VM's numbers do not count).
- Moving to another drive, USB stick plugged in and ejected, pasting from the RDP host, Outlook attachments, IME,
  AltGr, run as administrator, `\\server` share lists, network change, Snap layouts on hover.
- Explorer drops with Shift / Ctrl, onto a folder or a tab; pause in the operations panel; cmd and Git Bash shells.
- Windows packaging (`deploy.ps1`), WinHTTP update download, named pipes without time limits (a silent client keeps
  one of 8 places).

Linux:

- Clipboard with GNOME / KDE, the tray; drag and drop with Nautilus / Dolphin on Hyprland.
- Eject / mount with a real removable drive; "Connect to server" with a successful login; tags on FAT / exFAT.
- AppImage, `.deb` and the Codeberg upload.
