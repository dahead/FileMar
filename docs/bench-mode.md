# Self-test and benchmark mode

`FILEMAR_BENCH=<log file>` starts filemar as usual, measures in the first window and appends the results to the
log, then quits **without saving** settings or session (the user's files stay as they were). Single instance and
update checks are off in this mode.

The log gets each group's results as soon as the group is done. Before the first group, the 100k test folder is
created once (not timed; with a virus scanner this can take minutes): progress lines every 10,000 files go to the
log meanwhile, while the window just shows the usual start.

| Variable | Meaning |
|---|---|
| `FILEMAR_BENCH=<log>` | run the self-test, append the results to `<log>` (also printed to stderr) |
| `FILEMAR_BENCH_ONLY=<groups>` | run only these groups (comma separated): `load`, `sort`, `filter`, `render`, `zoom`, `commands`, `tabs`, `palette`, `settings`, `search`, and the functional self-tests below (only when named); start and the first load always run |
| `MIMALLOC_*` | mimalloc's own options (e.g. `MIMALLOC_SHOW_STATS=1` prints its statistics at the end) |
| `FILEMAR_BENCH_SHELLS=1` | the `exit` self-test opens shells as well |
| `FILEMAR_BENCH_FAULT=<library>` | the fault plugin's library for the `plugins` self-test; default `target/fault-plugin/debug/` next to the running build |
| `FILEMAR_BENCH_VFS=<library>` | the library of the fixture of plugin API 0.9 for the `plugins` self-test; default `target/vfs-plugin/debug/` next to the running build |
| `FILEMAR_BENCH_DIR=<folder>` | folder with 100,000 files; created when missing (not timed), default `<temp>/filemar-bench-100k` |
| `FILEMAR_CONFIG_DIR=<folder>` | measure with another configuration |

What is measured (code: `crates/filemar/src/bench/`; frame timing and memory: see *How it works with GPUI*):

- Start until the first frame and until the active tab is loaded (from the start of `main`), memory after start.
- The 100k folder: first ever load, then 5× in a new tab (first rows, complete) and 5× parent folder and back
  (first rows from the tab's folder cache, complete including the refresh in the background).
- Sorting by size, date, type and name (frame that applies it), filtering as you type, frame time of the details
  view (the whole window drawn again) and of a change of the list alone (a hover, a thumbnail: the bars stay cached,
  and a check that it builds none of them), memory at the end (working set / RSS, and the peak).
- Command scenarios on the 100k folder (`bench/scenarios.rs`), each action measured by the frame showing it:
  zoom through the views, toggling panes and view options, duplicating / switching / closing tabs, the command
  palette and quick jump, the settings window; and a subfolder search for "4242" until it is done.

## Functional self-tests

Named in `FILEMAR_BENCH_ONLY` (not part of the default run), they drive the measured window frame by frame
(commands, typed text and keys as egui input events of this window only – no system-wide input) and log `OK` /
`FAILED` lines with what was seen, plus a summary per test; screenshots (CPU renderer) go next to the log. Test data
lives in `<temp>/filemar-<name>` and is removed afterwards. Code: `crates/filemar/src/bench/check.rs` (steps,
checks) and `bench/checks/`.

| Name | What it checks |
|---|---|
| `fileops` | copy (content identical, read-only flag, hidden file), conflicts (skip / replace for all, keep both, content comparison), copy into the same folder (" - Copy") and into itself, the copy engine's rules (a file is not replaced by itself, a cancelled replace keeps the old file, permission bits and links are copied as they are, no copy into itself through a link), pause / resume and cancel in a 200 MB file, a cancelled job reported at once (not with the next 200 ms progress poll), a write-protected target folder, move and merge, delete permanently, trash and restore |
| `groups` | tab groups: order, collapse / expand, move and reorder, ungroup and close, a group moved to a new window and back; screenshots of the window and the "Tab groups" settings page |
| `sessions` | saved tab sessions: save, add to the window (new group id, its active tab shown), replace (reopenable), open in a new window, update, delete; dialog screenshot |
| `rename` | batch rename preview (literal / regex replace, scopes, counter, case, every problem), renaming on disk and undo, swaps and case-only renames; dialog screenshot |
| `zip` | compress the selection, browse inside the ZIP (read-only, Up leaves it), a missing folder inside it, extract here twice; screenshot |
| `typeahead` | type-ahead in large icons, details and list: prefix, pause, cycling one letter, Esc |
| `network` | network monitor in time, "This PC" fast and complete, an unreadable folder fails at once; a network location reported offline (simulated) is marked, opening it shows a message, it comes back; Windows: a `subst` letter appears in an open "This PC" and goes again |
| `shell` | every detected shell below the list and as a tab: time on the UI thread, prompt, a command's output, longest frame, closing |
| `memory` | the memory budget for listings not on screen (`list/budget.rs`): the 100k folder in six new tabs – the oldest drops its listing in the background, the most recent keeps it; shown again, it is read again with its selection |
| `show` | screenshots: item and background context menu (Shift+F10), menu bar, command palette, every settings page |
| `plugins` | the plugin API with the fault plugin (below): the ways of selecting, `navigate` directly followed by `select_items`, the tab and list calls, `run_command`, every `op_*` on a temp folder (conflict policies, `OPF_SELECT`, undo / redo, every archive format, the delete questions, `job_cancel`; the trash is never emptied), status bar progress, tinted rows and values, the node "Text files" whose nodes stand for real files (preselection, default view and grouping, Delete, its refresh, Ctrl+Z / redo); benchmarks on a root of the 100k folder's nodes: listing it with a value per item, selecting every item by path and by pattern, own memory against the budget; with its fixture: a form with every kind of field, the required field and the plugin's live check keep OK off with the reason, a form kept open shows busy and the plugin's error with the input kept, Enter answers with the values, Esc as cancelled; a secret stored, read back and removed in the credential store (noted, not checked, in a session without one); the fixture's in-memory file system `memfs://`: the plugin's columns and an empty cell for a missing size, entering a folder entry, Up selecting where it came from, Back showing a kept level without asking the plugin, a level answered later in batches (the first shown at once) and its read cancelled by leaving, a message with its button, an id named twice refused, the segment `..` reaching the plugin unchanged, addresses typed with the scheme and relative, Copy path as the address and Copy off for entries, entries changed in place keeping the selection, the held levels, a released level, a level described once per visit (title, status text, a preselection by address; also later) and not on a refresh, the address text of an entry from its plugin, the plugin reading what a path names, a level with a profile of its own (columns, sort) and entries that lie deeper (the Folder column, entering one), a description and a profile changed in place, the progress of a job, 100,000 entries with the time they took; the fixture's root `memdb://`, whose nodes are no files: the fields of its profiles as columns, the Type column naming a node as its plugin does, a number, a size and a time shown by their field's kind, empty cells, a container of any node type entered, a first show sorted by a field of numbers; the contents of entries: the metadata of one entry, an entry read whole and from an offset, a level that cannot seek read in order and refused at an offset, a level without capabilities refused, an entry written in chunks and read back, a writer that gives up discarding its entry, a fetched entry kept in filemar's cache until its size changes and removed when nobody uses it, a read cancelled while its plugin works on it, a plugin reading real files and virtual entries, and the throughput of the socket with 256 MiB read and written (noted); the calls of 26.6 with the fixture: in a real folder the three parts of its data (a mark, the values of a size field shown as a column, the status text) with items named by full path, selecting by pattern, all, none, invert and by path, a list sorted and a tab grouped, renamed and pinned by calls of their own, a file operation as a job whose end comes as an event; the fixture's own work as a job with a card, ended by the plugin and cancelled by the user; a list of nodes read as nodes and refused as a list of files; a navigation pane section that shows the children of the fixture's root without its hidden node; a context menu entry for the nodes of one node type; the fixture's root `memops://`, whose nodes the user changes: commands on and off by the capabilities of the nodes' types, "New" listing the container's node types, Enter, a typed address and the plugin's `open` activating a node through its plugin, the inline rename and "New" done by the plugin (a name it refuses shows its reason), copy, cut and paste inside the root, the plugin's search of a container, a delete into the plugin's trash with a card that is paused and resumed, a final delete after the confirmation; the fixture's root `memxfer://`: files and a folder copied into a container with their times, nodes pasted into a real folder under their valid labels with their times, a node of another root pasted, a cut node moved out, Resume of a shorter node, the throughput of copies both ways (noted); its file nodes opened in a program (recorded, never started) as a local copy named and dated like the node, the same copy when opened again, a saved copy written back, a question first when the node changed meanwhile and Replace, read-only where the node cannot be written, Open with for files only, a node of the plugin's own type not opened, and nodes fetched as a file and a folder for a drag into other programs; the fixture's root `memui://`, whose profile decides filemar's UI: only its commands and the window's shown, the others' shortcuts off, New and Delete run the plugin's commands under its titles, its entries in submenus of the node and background menus and of Tools, its buttons (one with a drop-down) and status bar item in the level only and the plugin's free ones elsewhere, a node and the shown container as favorites; the fixture's surfaces with its root `memsurf://`: a level whose profile names no view of filemar's shows the plugin's view of nodes, the View menu offers the level's views only, the plugin hears where its surfaces show, a view of controls checks a typed value with the plugin and a number's range itself, a button sends every value and the plugin's answer reaches the window (results shown in the list, a control turned off), the tree in the navigation pane expands and tells its selection, a real folder keeps filemar's view with the plugin's view for folders in addition and the preview pane's page shows the value the plugin set; the fixture's canvases with its root `memcanvas://`: the level shows the plugin's canvas with the list drawn for the window's size, the plugin hears where it shows, its size and the motion setting, a real click on a block reaches the plugin with its hit id and selects the block's target (Ctrl adds), keys reach the plugin unless filemar has a shortcut, a transform moves without a new list, an animation's frames arrive, a list larger than filemar paints is cut and logged, a node's block has the node's context menu, a double click on a real folder's block opens it and the canvas hears it is hidden, a canvas page of the preview pane shows around a real folder; last, host processes of a plugin's own: the fixture runs in one (`process = "own"`), the fault plugin crashing the shared one is turned off and named while the fixture runs on without loading again and still answers |
| `keyboard` | dialogs by keyboard: Tab reaches every button of a question and stays in the dialog, Enter clicks the focused button, Esc cancels; in the settings Tab reaches a check box, Space toggles it and Enter does not, the page scrolls to the focused control; a plugin's long list scrolls with the highlighted entry; the menu bar by keyboard (F10, Left / Right, Down), Right into a submenu and Left out of it alone, Esc closes a menu and keeps its title highlighted and a second Esc leaves the bar, Alt with a click does not toggle the bar, a menu taller than the window fits and scrolls to its highlight; the shortcut editor refuses Tab, the copy message names the user's Paste shortcut; undo / redo in a text field, Alt+Left from the address bar, a file's path typed there (its folder, the file selected), F10 and Tab with the tab bar's question, a replaced dialog answered with Cancel |
| `reload` | what the list keeps while its folder changes: calculated folder sizes after a watcher change of the folder's entry and after a reload, an inline rename during a reload |
| `windows` | maximize and restore (twice, back to the state before); the status bar spans the window after off and on; a press on the maximize button starts no window move; Windows (real input through `SendInput`, do not use the desktop meanwhile): one click on the maximize button maximizes, a second restores, Win+Up / Win+Down, and with "Snap windows" on Win+Left / Win+Right snap and come back; new window, a tab moved to a new window, a window closed and reopened, the session; as the last test: closing every window exits filemar |
| `exit` | uses filemar (large icons with thumbnails, quick look, shells with `FILEMAR_BENCH_SHELLS=1`), then quits; passes when the exit finishes within 8 s (as the last test) |

```sh
FILEMAR_BENCH=check.log FILEMAR_BENCH_ONLY=fileops,zip ./target/release/filemar
```

**Plugins.** The self-test runs without plugins, except the group `plugins`: it installs only the fault plugin
(`crates/filemar-plugin-host/tests/fault-plugin`) and the fixture of plugin API 0.9 (`tests/vfs-plugin`, an in-memory
file system that grows with phase 26, in a host process of its own) into `plugintest-config` in its own temporary folder and runs the plugin host
(next to the binary, so build the workspace first); the user's plugins, their data and settings are not touched,
plugin updates are not checked. The test drives the API through the plugin: it writes one call into the plugin's
storage folder and runs its command `api`, the plugin makes the call through the real host process and writes the
answer back (`fault-plugin/src/api.rs`). Build both plugins first:

```sh
cargo build --manifest-path crates/filemar-plugin-host/tests/fault-plugin/Cargo.toml --target-dir target/fault-plugin
cargo build --manifest-path crates/filemar-plugin-host/tests/vfs-plugin/Cargo.toml --target-dir target/vfs-plugin
FILEMAR_BENCH=check.log FILEMAR_BENCH_ONLY=plugins scripts/headless.sh run
```
On Linux without touching the desktop: run it inside `scripts/headless.sh` (`run` passes the environment on).

## How it works with GPUI

Since phase 17 the app is GPUI; the mode keeps the egui version's variables, groups, functional self-tests and log
format, so older logs compare line by line. What differs from the egui version:

- **Driver:** a foreground task awaits each painted frame of the first window, runs the next step with the window's
  `Root` and the globals, and asks for the next frame (`Window::refresh`); keys go to that window through
  `Window::dispatch_keystroke`. The process quits with `exit(0)` at the end, without saving.
- **Frame time** is GPUI's work on the UI thread for one frame of the window: building the elements
  (`Root::render`), layout, prepaint and paint, measured by a wrapper element around the window's root
  (`bench/frame.rs`). The GPU's own work and the wait for the display are not part of it.
- **Actions** (sort, filter, scenarios) are timed as the command's own run time plus the work of the frame that shows
  its result – no wait for the next display frame. Loading times (first rows, complete) are wall clock from opening
  the tab to the end of the paint of the frame that shows them.
- **Renderer:** GPUI always renders on the GPU (Vulkan / DirectX 11; software drivers where there is none). The start
  line names the GPU and driver.
- **Memory budget**: after "Memory after start" / "Memory at the end" (working set / RSS)
  come "Private memory …" (Linux `RssAnon`, Windows the private working set: the GPU driver's allocations
  included) and "Own memory …", checked against 100 MB (`OK` / `FAILED`, with whether thumbnails and reduce motion
  are on), and a summary line `OK` / `FAILED Memory budget: own memory at most … MB` at the end. Own memory is
  what filemar's allocator holds (`allocator::own_memory`): on Linux the resident pages of the mappings mimalloc
  names `mimalloc` (`Platform::named_memory`), on Windows mimalloc's committed memory. The GPU driver and the C
  libraries allocate through the system allocator and are not part of it (with llvmpipe they are ~65 MB of the
  private memory). Without mimalloc the private memory is checked. A failed budget does not stop the other
  measurements. Before each figure the memory freed so far goes back to the OS, as it does 300 ms after the last
  frame in normal use (`allocator::activity`): mimalloc purges only on later allocator activity, so a figure taken
  right after the work held freed memory by chance (up to ~20 MB). "Freed memory given back …" is the time this
  release takes on the UI thread.
- **Heap profile:** a build with `--no-default-features --features dhat-heap` (and symbols:
  `CARGO_PROFILE_RELEASE_STRIP=false CARGO_PROFILE_RELEASE_DEBUG=line-tables-only`) writes `dhat-heap.json` into
  the current folder when the self-test ends; `python3 scripts/dhat_top.py dhat-heap.json [end|gmax|total]` lists
  the largest allocation sites (`allocator.rs`). `scripts/test.sh --heap-profile` / `scripts\test.ps1 -HeapProfile`
  do all of it and put the profile and the top sites into the result folder.
- **No screenshots:** GPUI cannot copy its frame, so no PNGs are written; `show` checks that each menu, the menu bar,
  the palette and every settings page opened instead, and the other tests note it. On Linux,
  `scripts/headless.sh shot` photographs the headless window from outside.
- **Exit checks** (`windows`, `exit`) pass when GPUI's run loop has ended within 8 s.

```sh
FILEMAR_BENCH=/tmp/fm-bench.log FILEMAR_BENCH_DIR=/tmp/filemar-bench-100k ./target/release/filemar
# Linux, without touching the desktop:
export FILEMAR_HEADLESS_BIN=$PWD/target/release/filemar FILEMAR_HEADLESS_DIR=/tmp/fm-headless-bench
scripts/headless.sh start; FILEMAR_BENCH=/tmp/fm-bench.log scripts/headless.sh run
```

## Other diagnostics

| Variable / file | Meaning |
|---|---|
| `FILEMAR_TRACE=<log>` | time stamps (ms since the process started) of start (settings, session, first frame) and exit steps |
| `exit.log` | in `%LOCALAPPDATA%\filemar` / `~/.local/share/filemar`: exits slower than 1 s with their steps; after 4 s a watchdog ends the process and logs it |

Times are wall clock between issuing an action and the end of the frame showing the result, so they include the
wait for the next frame; median and maximum are logged. Run release builds only, on real hardware – not on the
development VM (`CLAUDE.md`).

```sh
FILEMAR_BENCH=bench.log ./target/release/filemar           # Linux
```
```powershell
$env:FILEMAR_BENCH="bench.log"; .\target\release\filemar.exe   # Windows
```

## Comparison with FileMan 0.17

FileMan has the same kind of mode (`FILEMAN_BENCH=<log>`, `FileMan/MainWindow.Bench.cs`): start until the window
is drawn, new tabs with large folders, navigation, sort and filter. To compare on the same Windows machine:

1. Copy the 100k folder that filemar created (`%TEMP%\filemar-bench-100k`) and let FileMan open it as one of its
   bench folders, or point both at the same large folder.
2. Run each program 3×, release builds, same renderer conditions (FileMan: WPF hardware rendering).
3. Compare: start until first frame, 100k folder first rows / complete, sort, filter, memory (Task Manager
   "Memory (private working set)" for FileMan if its log has no memory line).

Results so far (filemar only; the FileMan comparison has to be measured on Windows hardware):

| Measurement | filemar (Linux, CPU renderer, headless sway, 2026-11-06) | FileMan 0.17 |
|---|---|---|
| Start until first frame | 27 ms | not measured yet |
| 100k folder, new tab: first rows / complete | 9.8 ms / 47 ms (median) | not measured yet |
| 100k folder from the tab cache: first rows | 2.9 ms | not measured yet |
| Sort 100k / filter 100k (frame) | 3.4 ms / 3.6 ms | not measured yet |
| Memory after start / with 7 tabs of 100k | 219 MB / 566 MB (phase 13: 213–219 MB / 560–594 MB; most of the start is the GPU driver) | not measured yet |
