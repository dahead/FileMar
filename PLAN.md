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
| 0–22 | **done**, checked on Linux (headless sway); on Windows built, self-test passed on the VM (incl. the group `plugins`), many parts never tried by hand (list below) |
| 23 – Lean core: features into plugins | **in progress**: Markdown, code and data preview, media columns, compare, the Makefile and shipping the plugins with filemar done; left: "Connect to server" (own phase and session) |
| 24 – Text viewer, tab placement, soak test, release key, open ends | **planned** |
| 25 – File operations as calm cards | **done**, checked on Linux (headless sway) incl. Pause, Paused, Resume and Cancel |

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
| A group is made with a tab of the current folder and ends with its last tab | A new group has no tabs; a group outlives its tabs (it stays in the settings, the session and "Add tab to group", but the tab bar shows no chip for a group without tabs) and ends only by "Delete group" / "Ungroup" or "Close group" | user's decision (2026-11-13) |
| Sidebar: Pinned, Favorites, Quick access, OneDrive, This PC | the same, plus Bookmarks (GTK, Linux) and Network | Linux has both kinds of locations |
| Embedded conhost windows | a terminal emulator in the app (ConPTY / PTY) | works on Linux too |
| Windows-only features (system menu, preview handlers, OneDrive, run as administrator) | Windows only, behind the `Platform` trait; Linux gets XDG folders, GTK bookmarks, mounts | |

## Phase 23 – Lean core: built-in features become plugins

Decided by the user (2026-11-13): filemar keeps only the essential features; the rest moves into filemar's own
plugins (`plugins/`) and its code leaves the app. Stay in filemar: Copy hash (the updater needs `hash.rs`), the
search (names and contents), opening and extracting ZIP files, the Authenticode signature in Properties (Windows
only; user, 2026-11-13).

- [ ] Last, in a phase and session of its own: "Connect to server" (Linux, `gio mount`) as a plugin; needs API 0.9
  with a masked text field in plugin dialogs (approved by the user).

## Phase 24 – Text viewer, tab placement, soak test, release key, open ends

Planned (user, 2026-11-13); starts when the user starts it.

- [ ] **Soak test:** the self-test in a loop for hours; own memory must stay flat.
- [ ] **Release key:** the key in `assets/update-key.pub` is a test key without a passphrase. Before the first public
  signed release: make the real key with a passphrase, replace the line (a build only takes updates signed with the
  key it was built with) and run a signed update end to end (`publish.py --share`, then an older build updates).
- [ ] Drag out of filemar on X11 (GPUI's X11 backend has no drag source).
- [ ] Search results do not follow changes made by other programs in searched subfolders (only filemar's own
  operations).

## Decided, not done yet (user, 2026-11-13)

- [ ] **Memory on Windows:** the self-test measures mimalloc's committed memory there (108.4 MB at the end of the
  release self-test on the VM, about 57 MB of it free blocks still committed), the resident pages on Linux. Measure
  Windows like Linux (working set of mimalloc's regions), try `mi_collect(true)` before the measurement to see how
  much is reclaimable, then measure again.

## Todo (no phase yet)

- [ ] **Translations the way it is done in Rust today** (user, 2026-11-13): every user-facing text (labels,
  tooltips, messages …) is translated, but no language's text sits in the code as string pairs (today:
  `crates/filemar-core/src/i18n/de/*.rs`). Translations live in external files, one per language with a language
  id (e.g. Fluent `.ftl` or gettext `.po`), so more languages (French, Simplified Chinese …) can be added without
  code changes.
- [ ] Memory peak of the plugin message pump and of decoding plugin messages in the 100k virtual folder (about
  61 MiB of the 110 MiB peak on Windows; user's own topic): e.g. folder data in pieces.
- [ ] **Mouse-down lost while filemar is starved of CPU** (headless sway, 2026-11-13): with filemar stopped 90 % of
  the time (SIGSTOP / SIGCONT) the mouse-down of a click never reaches the window's elements, the mouse-up does;
  this hits cards and list rows alike. At normal speed every click arrives. GPUI's dispatch code shows no reason, so
  the loss is in its Wayland input path or in the test setup; check whether the VM (WARP, slow frames) loses clicks.
- [ ] **Old plugins keep working after an API bump** (user, 2026-11-13): a plugin built for an older minor of the
  same major runs unchanged on a newer filemar and uses only the calls it knows; a new API version no longer means
  raising `api` in every plugin and rebuilding / redistributing it. Checked: the ABI is laid out for this (every
  struct and array element starts with `size`, fields only appended, `FmHostApi` only grows, the SDK's `init`
  accepts a newer host), but the host does not use it yet:
  1. The version checks demand exactly the host's minor while the major is 0 (`Manifest::check_compatible`,
     `loader::Module::check_version`): accept every minor from a lowest supported one (`API_MINOR_MIN`, proposed:
     0.8, what every plugin is built for today) up to the host's.
  2. The host refuses structs smaller than its own (`host_api::args::read`, `abi::elements`, the `FmTheme` out
     buffer of `get_theme`, the plugin's `FmPluginApi` in `worker.rs`): copy only the `size` bytes the plugin wrote
     and zero the rest, write out buffers only up to their `size`. Example today: a preview answer `FmProvided`
     from before 0.7 (no `text` / `flags`) is a "malformed answer".
  3. Nothing a plugin cannot know reaches it: events newer than its minor are masked out of its subscription (also
     `EVENT_ALL`), no new `PROVIDE_*` reasons or flags; zero in a new field always means the old behavior, a
     changed meaning of an existing call needs a major bump.
  Plus a test with a plugin of an older minor (truncated structs) that keeps running, and the rule "raise `api`
  only when the plugin uses the new calls" in the plugin skill, `docs/plugins.md` and the version text in
  `abi/mod.rs`.
- Later option: run a single plugin in a process of its own.

## Not verified yet

Windows (built and clippy clean; the self-test passes on the VM with WARP; everything below never tried by hand):

- Memory and performance numbers on real hardware (testers; the VM's numbers do not count).
- Moving to another drive, USB stick plugged in and ejected, pasting from the RDP host, Outlook attachments, IME,
  AltGr, run as administrator, `\\server` share lists, network change, Snap layouts on hover.
- Explorer drops with Shift / Ctrl, onto a folder or a tab; Pause / Resume / Cancel on a running operation card;
  cmd and Git Bash shells.
- Git plugin (git), Blu-ray plugin (VLC / mpv), installing plugin packages.
- Windows packaging (`deploy.ps1`), WinHTTP update download, named pipes without time limits (a silent client keeps
  one of 8 places).

Linux:

- Clipboard with GNOME / KDE, the tray; drag and drop with Nautilus / Dolphin on Hyprland.
- Eject / mount with a real removable drive; "Connect to server" with a successful login; tags on FAT / exFAT.
- AppImage, `.deb` and the Codeberg upload.
