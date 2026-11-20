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
| `FILEMAR_BENCH_ONLY=<groups>` | run only these groups (comma separated): `load`, `sort`, `filter`, `render`, `zoom`, `commands`, `tabs`, `palette`, `settings`, `landscape`, `compare`, `search`, and the functional self-tests below (only when named); start and the first load always run |
| `FILEMAR_BENCH_ROUNDS=<n>` | run the selected groups `n` times in one process (after each round the tabs but the first are closed, then memory and the number of file lists alive are logged; `windows` and `exit` do not end the process then); from three rounds a line `OK` / `FAILED Own memory flat over n rounds` checks that own memory grows at most 1 MB per round after the first (the first fills the caches) |
| `MIMALLOC_*` | mimalloc's own options (e.g. `MIMALLOC_SHOW_STATS=1` prints its statistics at the end) |
| `FILEMAR_BENCH_SHELLS=1` | the `exit` self-test opens shells as well |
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
  palette and quick jump, the settings window, the 3D landscape (switching to it and moving its camera), comparing the two lists (on, select differences,
  off: the comparison runs on a worker); and a
  subfolder search for "4242" until it is done.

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
| `network` | network monitor in time, "This PC" fast and complete, an unreadable folder fails at once; a network location reported offline (simulated) is marked, opening it shows a message, it comes back |
| `shell` | every detected shell below the list and as a tab: time on the UI thread, prompt, a command's output, longest frame, closing |
| `memory` | the memory budget for listings not on screen (`list/budget.rs`): the 100k folder in six new tabs – the oldest drops its listing in the background, the most recent keeps it; shown again, it is read again with its selection |
| `show` | screenshots: item and background context menu (Shift+F10), menu bar, command palette, every settings page |
| `keyboard` | dialogs by keyboard: Tab reaches every button of a question and stays in the dialog, Enter clicks the focused button, Esc cancels; in the settings Tab reaches a check box, Space toggles it and Enter does not, the page scrolls to the focused control; the menu bar by keyboard (F10, Left / Right, Down), Right into a submenu and Left out of it alone, Esc closes a menu and keeps its title highlighted and a second Esc leaves the bar, Alt with a click does not toggle the bar, a menu taller than the window fits and scrolls to its highlight; the shortcut editor refuses Tab, the copy message names the user's Paste shortcut; undo / redo in a text field, Alt+Left from the address bar, a file's path typed there (its folder, the file selected), F10 and Tab with the tab bar's question, a replaced dialog answered with Cancel |
| `reload` | what the list keeps while its folder changes: calculated folder sizes after a watcher change of the folder's entry and after a reload, an inline rename during a reload |
| `tags` | file tags: Ctrl+Alt+1 stores the first tag in the selected file and the list shows it, Undo takes it off, Redo puts it back, the tag's view lists the file from the tag index, Back from the second tag's view to the cached first one gives its item its own path (skipped where the temporary folder holds no user attributes) |
| `queue` | the automatic job queue: a copy asking about a conflict keeps its drive busy, a large copy on the same drive waits behind it, a small one starts at once, a waiting one can be held, "Start now" runs it, a cancelled waiting one copies nothing, the next waiting one starts when the drive is free; the jobs view: Ctrl+J shows it with the keyboard, Space holds the selected job, Enter starts it now, a folder opened from it replaces it and Back returns to it |
| `comparefiles` | "Compare files" on three files (two equal) finds one duplicate group of two; the result tab lists them; of two checksum computations started one after the other only the second one's values arrive; a folder opened in that tab shows no result, Back brings the result and its checksums back; without a selection the shown folder is searched with its subfolders, only the duplicates are listed, "Select duplicates" keeps the oldest or the newest twin, "Replace with hard links" makes the twins one file and undo separates them again, and after Delete of one twin its group leaves the result |
| `windows` | maximize and restore (twice, back to the state before); the status bar spans the window after off and on; a press on the maximize button starts no window move; Windows (real input through `SendInput`, do not use the desktop meanwhile): one click on the maximize button maximizes, a second restores, Win+Up / Win+Down, and with "Snap windows" on Win+Left / Win+Right snap and come back; new window, a tab moved to a new window, a window closed and reopened, the session; as the last test: closing every window exits filemar |
| `exit` | uses filemar (large icons with thumbnails, quick look, shells with `FILEMAR_BENCH_SHELLS=1`), then quits; passes when the exit finishes within 8 s (as the last test) |

```sh
FILEMAR_BENCH=check.log FILEMAR_BENCH_ONLY=fileops,zip ./target/release/filemar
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
- **Memory budget** (own memory at most 100 MB): after "Memory after start" / "Memory at the end" (working set / RSS)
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
  the largest allocation sites (`allocator.rs`).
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

## Results so far

| Measurement | filemar (Linux, CPU renderer, headless sway, 2026-11-06) |
|---|---|
| Start until first frame | 27 ms |
| 100k folder, new tab: first rows / complete | 9.8 ms / 47 ms (median) |
| 100k folder from the tab cache: first rows | 2.9 ms |
| Sort 100k / filter 100k (frame) | 3.4 ms / 3.6 ms |
| Memory after start / with 7 tabs of 100k | 219 MB / 566 MB (phase 13: 213–219 MB / 560–594 MB; most of the start is the GPU driver) |
