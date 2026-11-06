# Self-test and benchmark mode

`FILEMAR_BENCH=<log file>` starts filemar as usual, measures in the first window and appends the results to the
log, then quits **without saving** settings or session (the user's files stay as they were). Single instance and
update checks are off in this mode.

| Variable | Meaning |
|---|---|
| `FILEMAR_BENCH=<log>` | run the self-test, append the results to `<log>` (also printed to stderr) |
| `FILEMAR_BENCH_ONLY=<groups>` | run only these groups (comma separated): `load`, `sort`, `filter`, `render`, `zoom`, `commands`, `tabs`, `palette`, `settings`, `search`; start and the first load always run |
| `FILEMAR_BENCH_DIR=<folder>` | folder with 100,000 files; created when missing (not timed), default `<temp>/filemar-bench-100k` |
| `FILEMAR_RENDERER=cpu\|gpu` | renderer to measure (default: the setting) |
| `FILEMAR_CONFIG_DIR=<folder>` | measure with another configuration |

What is measured (code: `crates/filemar/src/bench/`):

- Start until the first frame and until the active tab is loaded (from the start of `main`), memory after start.
- The 100k folder: first ever load, then 5× in a new tab (first rows, complete) and 5× parent folder and back
  (first rows from the tab's folder cache, complete including the refresh in the background).
- Sorting by size, date, type and name (frame that applies it), filtering as you type, frame time of the details
  view, memory at the end (working set / RSS, and the peak).
- Command scenarios on the 100k folder (`bench/scenarios.rs`), each action measured by the frame showing it:
  zoom through the views, toggling panes and view options, duplicating / switching / closing tabs, the command
  palette and quick jump, the settings window; and a subfolder search for "4242" until it is done.

## Other diagnostics

| Variable / file | Meaning |
|---|---|
| `FILEMAR_TRACE=<log>` | time stamps (ms since the process started) of start (settings, session, first frame) and exit steps |
| `FILEMAR_THEME_SHOTS=<folder>` | paints the first window in every theme, saves `<folder>/<theme>.png` and quits (CPU renderer, nothing saved) |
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
| Memory after start / with 7 tabs of 100k | 219 MB / 566 MB (phase 13: 213–219 MB / 560–594 MB; most of the start is the GPU driver, see `PLAN.md` phase 13) | not measured yet |
