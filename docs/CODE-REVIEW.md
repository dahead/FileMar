# Code review

## Review 2026-11-19 (base `898654e`, backlog item "errors, bugs and memory leaks")

Nine read-only reviews by area (core ×2, platform, remote/network, app window, file list, operations/preview/terminal,
tabs/windows/runner/update, settings/dialogs/widgets), each finding traced through its callers and checked again
before fixing. Plus the self-test in rounds (`FILEMAR_BENCH_ROUNDS`, new): own memory must stay flat.

Fixed: marked with the commit (every high and medium item). Open: the low items without a commit. Windows code
was checked on the Windows VM (clippy, all tests, a test for M14); the FTP changes (M18) were not run against an FTP
server (none available here).

Line numbers refer to `898654e` and may have moved by a few lines in the files fixed since then. Each open item
names the failure and the suggested fix as the reviews traced them; check it against the code before fixing.

High:
- H1 (`e6fc8fa`) SFTP `stat` followed a link: deleting or moving a link to a folder on a server emptied its target.
- H2 (`e6fc8fa`) server names with `/`, `\` or `..` became path parts: a hostile server could make a download
  write outside its target.
- H3 (`90431d6`) a successful unmount or eject updated its own window a second time (GPUI double lease panic).
- H4 (`90431d6`) the landscape view used a pressed row after the view changed (panic, or the wrong item selected and
  its context menu opened).
- H5 (`6fa2b9a`) Linux `item_icon` reads any `*.desktop` item whole without a regular-file check (a link to `/dev/zero` eats
  all memory, a FIFO blocks the icon workers), and an absolute `Icon=` path is decoded without the decode budget
  (`filemar-platform/src/linux/icons.rs:148`, `desktop_entry.rs:22`).
- H6 (no leak; `f34b054`) own memory grew ~4 MB per round of the `load` group: the self-test's round end did not
  close its tabs ("Close other tabs" asked first). Closing them without asking, closed tabs free their lists
  (`File lists 1 lists alive`) and own memory stays flat.

Medium:
- M1 copy/move Replace on a server: when the old file was removed but the rename failed, the new copy was removed
  too (`e6fc8fa`).
- M2 (`e0b940f`) a cross-volume folder move deletes the source with `remove_tree`, including items created during the copy
  that were never copied (`file_ops/transfer_copy.rs:131`).
- M3 (`e0b940f`) `same_content` opens FIFOs and devices: a content compare of two folders with a same-named FIFO hangs its
  worker for good (`file_ops/conflict.rs:90`).
- M4 (`6092f23`) menu entries hold a strong `Entity<Root>` while the menu lives in `Root.menu`: a window closed with a menu
  open is never freed, with its shells (`app/context_menu.rs:133`, `menu_bar.rs:262`, `menu_extras.rs`,
  `folder_open_with.rs`, `external.rs`, `tagging.rs`).
- M5 (`6092f23`) restored shells are paired with tabs by position, but `tabs_from_states` drops compare tabs and empty paths:
  shells land in the wrong tab or are lost, parked shells leak (`app/terminal.rs:80`, `app/outside.rs:97`).
- M6 (`6092f23`) a shell parked for a tab handed to another process is never unparked (`terminal/mod.rs:258`).
- M7 (`a5e3d80`) conflict buttons answer whatever conflict is pending at the click: a double click replaces the next file
  unseen (`ops/conflict.rs:38`).
- M8 (`a5e3d80`) a drag out of an archive extracts the whole selection to temp on every drag start, uncancellable, kept until
  exit (`drop.rs:57`, `archive.rs:104`).
- M9 (`6092f23`) `FolderWatch::sync` calls `watcher.watch()` on the UI thread: an unreachable share freezes the UI
  (`watch.rs:179`).
- M10 (`a5e3d80`) a search keeps the folder colors and place icons keyed by the old indices (`list/search.rs:126`).
- M11 (`a5e3d80`) drops in the landscape view hit the fake 1×1 grid instead of the scene (`list/drag.rs:90`).
- M12 (`6fa2b9a`) Linux "Open folders with filemar" replaces `mimeapps.list` with one line when it cannot be read
  (`linux/default_fm.rs:25`).
- M13 (`6fa2b9a`) Windows `google_drive()` asks every drive letter for its volume label, network drives included (SMB
  timeouts on the monitor thread; `windows/sync_roots.rs:150`).
- M14 (`d7e8170`) Windows: a case-only rename leaves a ghost duplicate row (`listing/changes.rs:80`).
- M15 (`a7026a7`) rsync cancel waits on the stderr pipe ssh still holds; the dry run cannot be cancelled (`sync/job.rs:152`).
- M16 (`a7026a7`) the sync pair preview applies a stale run's result (`dialogs/sync_pair.rs:141`).
- M17 (`a7026a7`) the "server file saved" notice goes through the list it was opened from; with that tab closed the edit is
  never uploaded (`list/receive.rs:52`, `remote_files.rs:131`).
- M18 (`a7026a7`) FTP data connections: PASV address trusted, no connect or read timeout, only the first resolved address
  (`filemar-remote/src/ftp.rs:94`).
- M19 (`a7026a7`) restarting the session owner while another process runs gives a process without the session (one home
  window, nothing saved; `main.rs:88`, `launch.rs:128`).
- M20 (`d7e8170`) Properties of a server folder shows "counting …" forever (`dialogs/props_view.rs:144`, `properties.rs:373`).

Low:
- L1 a case-only rename on a case-insensitive server always fails (`remote/items.rs:396`).
  Fix: when `to` equals `from` ignoring case, rename directly or through a temporary name.
- L2 Windows maps every `\` of a server path to `/` (`remote/url.rs:115`).
  A Unix server's file `a\b` next to a folder `a` with `b`: deleting `a\b` deletes `a/b`. Since H2 such names are
  not listed any more; left: paths typed by the user. Fix: convert `\` only in typed text, never in paths filemar
  built.
- L3 a 7z extract keeps decoding blocks after cancel (`archive/tar.rs:84`).
  sevenz-rust2 0.25 turns `Ok(false)` from `for_each_entries` into `SkipBlock`, not Stop: every remaining block is set
  up (LZMA dictionary) after a cancel. Fix: `for_each_entries_with_decision`, return `EntryDecision::Stop` when
  cancelled (also `:110`, `extract_7z`).
- L4 Windows update: the new program's cleanup can delete `.started` before the old process sees it
  (`update/install.rs:147`).
  The new program creates `<exe>.started` first in `main`; its `Updater::start` cleanup deletes it again. On Windows
  `.old` stays locked, so the old process (`runner/exit.rs`, polls every 50 ms) has only the marker: missed, it kills
  the new version after 15 s and rolls back. Fix: the old process deletes the marker after seeing it; drop `.started`
  from `cleanup`.
- L5 extracting below a link already on disk writes through it (`archive/extract.rs:196`).
  Archive 1 holds `out -> ~/.config`, archive 2 `out/autostart/x.desktop`, both extracted into one folder: the second
  writes outside it. Fix: run `below_link(&root, &dest)` for file and hard-link jobs too, skip with a report like
  links.
- L6 (`a5e3d80`) drags from tag and compare views count as "inside an archive" (`list/ops_api.rs:83`).
- L7 Windows quick look of a server file passes the `sftp://` path to the preview host (`preview/native.rs:48`).
  `load` recurses on the local copy and may return `Loaded::Native`; `NativeSlot::place` then hands `preview.target()`
  (the `sftp://` path) to the preview host (`preview/load.rs:127`). Fix: never `Native` for remote paths, or carry the
  local path in `Loaded::Native(path)`.
- L8 the job history keeps up to 200 full compare results (`ops/history.rs:15`).
  Up to 200 records each keep a full `CompareResult` (every path and hash); comparing a 100k-file tree a few times
  keeps hundreds of MB until "Remove finished". Fix: keep results only in the newest few records (or cap by size),
  older ones keep the summary text.
- L9 a closed window leaves its tasks' cards and undo entries behind (`ops/visible.rs:112`).
  With "auto close" off a closed window's task keeps `card = Some(closed window)`: its finished operation never
  expires or reaches the history, its undo entries stay in `Operations::undo` (`ops/mod.rs:64,268`). Fix: on window
  close set `card = None` for its tasks, drop its undo and refused entries.
- L10 `exit_when_done` waits forever for held, paused or conflict-waiting jobs without a window (`runner/exit.rs:79`).
  The last window merged into another process while a job is held, paused or waiting for a conflict decision: the
  process lives on without window or tray, the job never ends. Fix: in the no-window path treat those as blocking and
  hand them to a window, or cancel / ask.
- L11 the jobs view copies the error text of every record on every render (`jobs/row.rs:184`).
  About 5 renders a second while jobs run, each copies `title + errors_text` (can be megabytes) per record with
  errors. Fix: store the copy text once as a `SharedString` in `JobRecord`.
- L12 (`06f279f`) the Sort button's wheel cycle sticks at the disabled "Compare" (`app/tool_cycle.rs:34`).
- L13 (`06f279f`) Quick Jump to a folder does nothing in a shell or jobs tab (`app/palette.rs:374`).
- L14 the compare content cache stays after comparing is off (`app/compare.rs:34`).
  `ContentCache` holds an entry per equal-size file pair (with "Compare subfolders" every pair below), kept for the
  window's life after comparing is off (`app/compare_work.rs:39`). Fix: reset `compare.contents` when `sync_compare`
  clears the pair.
- L15 compare view checksums: no run id, not cancelled on leaving, O(n²) completeness check
  (`list/compare_view.rs:240`).
  `Async::Checksum` has no run id (SHA-256 values shown as MD5 after switching mid-run); the thread is cancelled only
  by `stop_checksums`, never on leaving the view or closing the tab; `checksums.iter().all(Option::is_some)` per
  arriving checksum is O(n²) on the UI thread (`:247`, `:254`). Fix: run counter in the message, cancel in
  `show_folder` and on release, count the remaining ones.
- L16 a list unloaded for the memory budget is stashed with an empty listing (`list/nav.rs:60`).
  `forget_unloaded()` runs before `stash()`, so a list unloaded for the budget (`list/budget.rs:372`) is stashed
  empty: Back shows a blank list read without streaming, selection and scroll lost. Fix: skip `stash` when the list
  was unloaded.
- L17 a cached tag or compare view comes back with the other view's `tagged` / `compared` (`list/nav.rs:73`).
  Tag view A, tag view B, Back: until A is read again its items open, copy and show the Folder column of B's paths at
  the same indices; a compare view groups by the other result. Fix: keep `tagged` and `compared` in the `Snapshot` and
  restore them with the listing.
- L18 (`6092f23`) a closed window's expanded folders stay watched (`watch.rs:138`).
- L19 a list keeps its compare result after leaving the compare view (`list/compare_view.rs:160`).
  `Compared.result` keeps the `SharedResult` alive for the tab's life after it navigated away. Fix: drop `compared`
  when `load_look` finds the list is no longer in a compare view.
- L20 Windows: virtual files of one drop with the same name overwrite each other (`windows/dnd/virtual_files.rs:63`).
  Several Outlook mails with the same subject dragged in at once: only the last arrives, no error (also `:148`,
  `:155`, `:176`). Fix: unique names for later duplicates (core `unique_name`) when building `items`.
- L21 (`06f279f`) Linux netlink watch ends for good on `ENOBUFS` / `EINTR` (`linux/netwatch.rs:22`).
- L22 Wayland clipboard read has no time limit (`linux/clipboard/wayland.rs:35`).
  `pipe.read_to_end` without a deadline: a hung clipboard owner blocks the paste worker for good. Fix: poll the pipe
  with a deadline like `x11::fetch` (1.5 s).
- L23 the server preview cache is never trimmed and a half-written copy can be shown (`remote_files.rs:28`).
  The `remote-preview` cache (up to 32 MB per file and version) is never trimmed; `copy.is_file()` is true while a
  download still writes it, so quick look can show a truncated file (preview pane and quick look have their own
  workers). Fix: download under a temporary name and rename when complete; cap the cache.
- L24 a `known_hosts` read error is shown as an unknown host key forever (`filemar-remote/src/sftp_auth.rs:46`).
  Any `check_known_hosts_path` error becomes `UnknownHostKey`, but an accept is honored only on `Ok(false)` (`:34`): a
  `known_hosts` with a non-UTF-8 byte means no SFTP server can be connected. Fix: report a read or parse error as its
  own problem naming the file, or honor the accept there too.
- L25 a remembered server's connect navigates whatever tab is active when it ends (`app/remote_connect.rs:30`).
  Clicking a slow remembered server, then switching tabs: the other tab jumps to the server up to 20 s later, without
  feedback meanwhile. Fix: remember the tab id at the click and navigate only that tab if it still exists.
- L26 a tab drag's hover gap can stay open in another process' window (`runner/peers.rs:183`, `app/tab_drag.rs:112`).
  The worker keeps only the last `Hover` of a batch whatever pid it goes to, so the old peer misses its `Hover{at:
  None}`; `cancel_drag` (Esc) never calls `hover_peer(None, ..)`. Fix: deduplicate hovers per pid keeping any `at:
  None`; call `crate::runner::hover_peer(None, 0, cx)` wherever a drag ends without a drop on a peer.
- L27 every start deletes `.new` / `.download` / `.old` of another running process (`update/mod.rs:130`).
  Single instance off: a second filemar's start deletes the first one's downloaded `<exe>.new` ("Restart to update"
  then fails), its `.download` (Linux), its `.old` (`await_start` then takes any program for a good start). Fix: clean
  up only in the restarted process (`from_pid`) or when no peer is alive; per-process names for `.download` / `.new`.
- L28 update source threads blocked on a dead share are abandoned, one per check (`update/check.rs:39`).
  One `update-source` thread per source and check, abandoned after the 40 s `SOURCE_TIMEOUT`: on a hard-mounted dead
  share every check (4 h) and "Check now" adds a blocked thread. Fix: an in-flight flag per source; skip and report
  unreachable while the previous probe has not returned.
- L29 permission check boxes compute from the drawn mode, several chmod threads race (`dialogs/props_details.rs:115`).
  On a slow SFTP server: "Group: write" (644 → 664), then "Others: read" before the first answer sends 646 and undoes
  the first change; two chmod threads race (`properties.rs:262`). Fix: update `details.mode` at once (put it back on
  error) and run changes one after another on one worker.
- L30 (`06f279f`) the autostart switch re-reads in a loop when `current_exe` fails (`prefs/autostart.rs:75`).
- L31 (`d7e8170`) Properties' metadata loop does not check cancel (slow on servers; `dialogs/properties.rs:372`).
- L32 a compare result tab dragged to another window is dropped like one restored from disk (`tabs/session.rs:47`;
  job ids restart with every process, so keeping it needs a check that the result is this process's).
  Fix: keep a compare tab on a move within the process when `crate::compared::get(id)` has its result; drop it when
  restored from disk.

## Review 2026-11-16

Date: 2026-11-16 · Base: `66a26b7` (main) · Scope: the whole repository (~89k lines: all crates, scripts, tests,
tools) plus the uncommitted version bump

## How this review was done

The code was split into nine areas, and each area was reviewed separately, read-only, against `CLAUDE.md` and
`docs/gpui-port.md`. Every finding was traced through the code paths that reach it (callers, guards). Nothing was built
or run, except one PowerShell 5.1 check for `clean.ps1`. The high-severity findings were spot-checked a second time.
Line numbers refer to `66a26b7`.

Severity: **high** = data loss, a crash, or a security problem users can plausibly hit. **medium** = a wrong result or
a security weakness under specific conditions. **low** = an edge case, a rule violation, or a polish issue.

## Status

Fixed after the review (2026-11-16). Every high-severity finding is fixed; the fixed items are removed from the
sections below (their numbers are kept, so the remaining items keep theirs).

High (each fix checked against its commit):

- 8.1 (`df15e81`) – the terminal typed `cd` behind text the user had typed at the prompt (`rm -r ` + `cd -- '…'`):
  the "Shell follows folder" setting and command are removed. A shell tab navigated by the user still types `cd`,
  and `cd_command` now empties the input line first (Ctrl+E Ctrl+U for bash/zsh/fish, Escape for PowerShell and
  cmd); a test checks this for every shell family.
- 6.1 (`8771a40`) – going to a cached folder while another one was still on its first load mixed both listings:
  `show_folder` drops the loader of the folder shown so far and resets `reloading`.
- 7.1 (`e693fda`) – a click between the stars of a non-ASCII password character panicked the UI thread: pointer
  positions in text fields (also the IME path) snap to character boundaries (`char_floor`). Also fixes 7.8: Ctrl+X
  does nothing in a masked field.
- 6.2 (`1341b8f`) – folder sizes were set through stale item indices (panic or wrong items): results carry the
  listing stamp and are matched by name after a reload; an unload cancels the calculation.
- 8.2 (`08774ab`) – the process quit during a copy when its last window was merged into another process: it now
  waits for running file operations (`exit_when_done`). Also fixes 8.3: "Cancel and quit" waits up to 3 s for the
  cancelled operations to clean up. The rest (tabs lost when the other process does not take them) is fixed in
  `df6328b` (see below).
- 9.1 (`741b4a8`) – "Add tab to new group" grouped another tab: it looks the tab up again after it left its old
  group; a test covers it.

Medium (each fix checked against its commit):

- 1.4 (`25dafd9`) – an unreadable settings file was silently replaced by the defaults: only a missing settings file
  means defaults; a file that cannot be read is reported as unreadable and kept as `.bad` (test). A card at the bottom
  of the file list ("Default settings loaded") says so until it is closed.
- 6.6 (`beacaed`) – thumbnails of a closed tab never appeared again: `release()` also removes the pending requests of
  the list that went away, so their thumbnails are asked for again.
- 6.7 (`beacaed`) – with two windows, one sprite atlas grew without bound: evicted images are kept until every window
  that paints file lists has dropped them from its sprite atlas (`icons/evicted.rs`, tests); closed windows are
  forgotten, and at most 16 MB are held for windows that do not paint.
- 8.6 (`e76c763`) – a minified script or a very wide CSV stalled the UI thread: a preview line keeps at most 2,000
  characters (cut with an ellipsis), and a table preview shows at most 40 columns (tests).
- 5.1 (`d604046`) – the menu already ran on its own STA thread (`filemar-platform/src/windows/context_menu.rs`), so
  the UI did not freeze; what was left is fixed: verbs get the window's real HWND as owner, and "Show more options" is
  disabled and not shown inside archives.
- 1.1 (`3aa8d04`) – on Windows an archive could write through its own symlink (`d -> …` plus `D/x` or `d./x`): the
  links of an archive are made last, after all files and hard links, so no spelling of a link's path (case, trailing
  dot, 8.3 short name) leads through one; a link is not made below a link on disk, and names ending in a dot or space
  are refused on Windows (tests; the link tests run on Linux only).
- 1.3 (`3aa8d04`) – extract with overwrite truncated the old file in place and deleted it on error, and wrote through
  a link at the destination: files, hard links and links are made under a temporary name next to the old item and
  then take its place (tests).
- 1.2 (`3159f4e`) – undoing a cross-volume move after "keep both" skipped, merged or renamed an unrelated item of the
  "keep both" name: the item is moved straight back to its original name (`file_ops::move_as`, test).

Data loss and crashes (after the high items):

- 6.4 (`3d3141d`) – watcher changes read before a search started were merged into the search results (names without
  a folder, an out-of-bounds panic on paint): `apply_changes` drops them while a search is shown.
- 2.1 and 2.2 (`8b5a593`) – a resize with the cursor on the right half of a wide character dropped the scrollback and
  the screen, and shrinking inside a full-screen program cut off the shell's latest output: the cursor is also found
  on a spacer cell (else it goes to the last row), the screen choice never drops rows, and the shell's screen is
  reflowed with the cursor saved on entering the alternate screen (tests).
- 8.2, the rest (`df6328b`) – a process whose last window went to another process quit before that process had the
  tabs, so a bundle that came back was lost: given bundles are counted (`Peers::giving`), and the process quits only
  when each one arrived or came back and opened in a window.

Security (the first items of the suggested order):

- 4.1 (`8842a20`) – field codes inside a quoted `Exec` command string (`sh -c "convert %f out.png"`) were expanded
  raw, so a file name could run commands: they expand shell-quoted, as in GLib; quotes around the code alone (`"%f"`)
  still pass the plain path (test).
- 3.1 and 3.2 (`c71a9f9`) – pipe time limits did nothing on Windows, and another user could connect to or take
  filemar's pipe: own named pipes with overlapped I/O, so a read or write ends at its time limit (tests); a pipe is
  named after the user's SID, owned by the user and grants only the user, and a client refuses a pipe another user
  owns (and connects for identification only). The single-instance name contains the session (one instance per RDP
  session); user names are no longer part of socket names. A panicking handler gives its slot back, and the exit waits
  at most 0.5 s for each other process.

Core (section 1, the rest):

- 1.5 (`f22126f`) – a validly signed manifest of another architecture installed a program that cannot run, and the
  update was not rolled back when the new program died at start: the manifest names its `target` (signed with the
  rest; `deploy.*` write it, `publish.py` checks it against the file name) and one of another target is refused
  (test). The old process quits only once the new program confirms that it runs (first thing in `main` it creates
  `<program>.started`, named in `FILEMAR_UPDATE_STARTED`); when it ends first or stays silent for 15 s, the old
  program is put back and the updates page says why. The test fixture is signed again with a new test key.
- 1.6 (`e9c9b55`) – an item typed in another case than the archive spells it (`ß`, `ẞ`) got a wrong name or panicked
  on extract: the part to cut off is measured on the archive's spelling (test).
- 1.7 (`ebfda5c`) – names that are not valid Unicode were converted lossily: `unique_name` works on OS strings
  ("keep both", links, new items; test), renames and their undo entries carry `OsString` pairs, and disk usage
  enters such folders by their real name (test; it keeps the name on disk for the path).
- 1.8 (`89c6318`) – compressing a drive root stored absolute paths: a root is stored under its drive letter or share
  name (`root` for `/`; test).

Platform, Windows (section 3, the rest; `01bc825`):

- 3.3 – each virtual file asks for its contents by its position in the descriptor, so a dropped entry (`..`, `C:`) no
  longer shifts the later items onto their neighbour's contents.
- 3.4 – pasting virtual files reports the items that could not be written (when all failed, as the paste error)
  instead of a "file not found" per item.
- 3.5 – a failed `CopyFileEx` removes the destination only when this call created it: the progress routine records the
  destination's identity, which must still match.
- 3.6 – file identity uses the 128-bit `FileIdInfo` (the file index where that is not supported); an id of zero is
  unknown.
- 3.7 – the preview thread reads its command channel before every wait, so a thread message lost in a modal loop loses
  no command (no message-only window needed).
- 3.8 – `ConPty` is made before the waiter thread, so a failed thread start ends the shell; `Console` closes on drop.
- 3.9 – `create_icon` refuses a buffer that is not exactly `width * height * 4` bytes.

Wrong targets, first batch (2026-11-16):

- 6.3 (`b47a6f2`) – a new item's result carries its full path: after navigating away, undo removes the item that was
  made, and reselect, inline rename and the refresh after a rename apply only while its folder is shown.
- 5.3 (`7bc727e`) – a typed path's probe and a volume mount act only on the tab they started from; when another tab
  is shown by the time they end, nothing happens.
- 6.5 and 6.8 (`31046ca`) – the media facts, the cut marks and the unreachable drives are keyed on the index epoch.
- 8.4 (`c44cca7`) – a download worker holds the update files for its whole run: a restarted download waits for the
  cancelled one, which can no longer break or remove its files.

Linux thumbnailers and MIME types (tests run on Linux only; not yet run there):

- 4.9 (`7f9b814`) – each thumbnailer run gets a new folder of its own; without it there is no thumbnail, the cache
  folder is never bound into the sandbox.
- 4.11 (`7f9b814`) – a thumbnailer runs in a process group of its own; at the time limit the whole group is killed
  (test).
- 4.12 (`9ce6ee7`) – named pipes, sockets and devices get their `inode/*` type without being opened; content
  sniffing opens without blocking and reads regular files only (test).

Tab groups and the settings window (2026-11-16):

- 9.2 and 9.3 (`58c1e3b`) – a split view goes into, out of and past a group as one unit: the group commands on the
  right half take the left half along, and a group (also an empty one) moves past an ungrouped split view as a whole
  (tests).
- 7.2 (`ba72a92`) – each hash run has its own number and a new run stops the one still going.
- 7.3 (`0720cf7`) – resetting a shortcut to a default another command uses now shows the conflict.
- 7.4 (`fc590d8`) – a new name equal to the name of a skipped item is flagged; the check repeats until nothing
  changes (test).
- 7.5 (`2cbb5c4`) – an import drops the typed changes still waiting and the fields made from the old values.

Core, section 2 (2026-11-16):

- 2.3 to 2.5 (`d4acf50`) – a day whose midnight does not exist (DST starting at 00:00) starts at its first valid local
  time (`datetime::day_start`, test with a time zone that skips 00:00); the filter text is lowercased per character
  like the stored names (Greek capitals with a final sigma match; test); a `*` in the pattern is a wildcard before it
  is compared as a literal (test).
- 2.6 (`e51597e`) – a zero-width joiner joins the next character into the cell only when neither side is a letter or
  digit (emoji); Devanagari and Arabic letters keep their cells (test).
- 2.7 (`f444a67`) – the landscape scan takes the top folders as OS strings and keeps names that are not valid Unicode
  as on disk (`Tree::os_name`), so such folders are read and `Tree::path` leads to the real item (test on Unix only;
  not yet run there).
- 2.8 (`c8add52`) – `has_skipped_extension` compares with `eq_ignore_ascii_case`, no allocation per file.

Release process (2026-11-16):

- 10.1 (`24c91b0`) – the version is committed as 0.1.6 (0.1.3 to 0.1.5 were used up by failed, uncommitted runs).
- 10.2, 10.3, 10.6 and 4.8 (`5513dbd`) – only a `dist` build bumps the version; when the build fails (or is
  stopped), `Cargo.toml` and `Cargo.lock` are put back, so no number is used up (checked with a failing build in
  PowerShell 5.1). `-Minor`/`-NoBump` apply only to `-Dist` and exclude each other. The binary is copied from
  cargo's target directory (`cargo metadata`), so `CARGO_TARGET_DIR` is honored.
- 10.4 (`5513dbd`) – `deploy` packs under the version of the program in `publish/` (Windows: its version resource;
  Linux: `publish/.version`, written by `build.sh`) and refuses it when that is not the version in `Cargo.toml`.
- 4.3 (`c1bfb7e`) – `clean.ps1` checks tracked paths without writing to stderr; it runs in PowerShell 5.1.
- 4.6 and 4.13 (`9099293`) – `publish.py` makes a Codeberg release only on the tag `v<version>` already pushed
  there; a manifest published again is removed before its new signature goes up (clients see an unreachable source
  in between instead of an invalid signature), also for `--share`.

Wrong targets, second batch (2026-11-16):

- 5.2 (`0c61b12`) – a new shell tab opens through `Tabs::open`: it joins the active tab's group and lands behind its
  split view and the pinned tabs (test).
- 8.5 (`7768dd4`) – a restart names the process it replaces (`--from-pid=<id>`); with single instance off the new
  process waits (up to 15 s) until that one has quit before it decides whether another process owns the session. A
  process that does not own the session hands its windows over in `restart-<pid>.json` instead of overwriting
  `session.json`; the new process brings them back (and removes the file). Not yet checked by hand.
- 9.4 (`5618095`) – a stand-in frame (none painted within 500 ms) is no sample: the line logs `FAILED` with the
  number of frames not painted, the median covers the painted ones only.

Wrong targets, third batch (2026-11-16):

- 8.8 (`bf48cfc`) – items on no known volume (an unmapped network share) are copied, not moved: two such paths no
  longer count as one volume (test).
- 7.6 (`87dc9e1`) – the "Replace" confirmation of a tab session is keyed on the session (name and save time), not on
  its index.
- 9.6 (`ace5d94`) – tabs that closed during a detached drag are left out; only the tabs still open decide whether the
  whole window was dragged out (test).
- 9.7 (`8f8f8c5`) – when tabs with an empty folder are left out on restore, the active index follows them, and a split
  view loses its pairing with a dropped half (tests).
- 5.9 (`797b203`) – Quick Jump offers tabs by id; a tab that closed meanwhile is not shown.
- 8.7 (`029c5ff`) – cmd gets no `cd` command for a path with `%` or `!` (test).
- 8.9 (`f7e7099`) – an operation that cannot start is reported in the window's status bar.
- 6.10 (`89f6b82`) – only the newest read of a folder in the navigation pane's tree is applied, and a change while a
  read runs reads the whole folder (test).

Everything below is still open.

## Top priorities

No open security item is left; see the suggested order at the end.

---

## 1. Core: file operations, archives, undo, settings, update (`crates/filemar-core`)

All items of this section are fixed (see Status).

Checked and found fine: replace-via-temp, `remove_tree`, cross-volume moves, rename swaps and case-only renames,
`write_atomic`, SSHSIG verification, update tar extraction, media parsers, `launch` parsing.

## 2. Core: terminal emulator, listing, search, scape, i18n

All items of this section are fixed (see Status).

Checked and found fine: CSI parsing, cursor/scroll-region math, grid edits, `natural_key` vs `natural_cmp`, sort
total order, name arena, content scanner, 3D projection, plural rules, `.po` parser, `datetime.rs`, `build.rs`.

## 3. Platform: Windows and shared code (`crates/filemar-platform`)

All items of this section are fixed (see Status).

Checked and found fine: FFI buffer lengths, NUL terminators and ownership, ConPTY draining, `\\?\` prefixes, reparse
and cloud tags, OLE drag, STGMEDIUM release, WinHTTP https-only, the temp folder.

## 4. Platform: Linux; scripts, tests, tools

<!-- 4.1 is fixed (see Status); the comment keeps the next item numbered 2. -->

2. **medium – `linux/xdg.rs:49` (`URI_PATH`, used by `thumbnails.rs:14`).** Sub-delims (`!$&'()*+,=:@`) are
   percent-encoded, unlike GLib/KDE. For names like `photo (1).jpg` the MD5 differs from Nautilus/Dolphin: the shared
   thumbnail cache is never hit and duplicates are written. **Fix:** GLib's safe set; adjust the `uris` test.
<!-- 4.3 is fixed (see Status); the comment keeps the next item numbered 4. -->

4. **medium – `scripts/install.sh:162`.** `Exec=$exe %U` is unquoted: a home folder with a space or `%` breaks the
   menu entry and the default folder handler.
5. **low-medium – `linux/autostart.rs:27-34` (`exec_arg`, also `default_fm.rs:46`), `desktop_entry.rs:39`.** No `%%`
   escape and no second-level backslash escape when writing; `parse` does not undo `\s`, `\\`, `\n`.
<!-- 4.6 is fixed (see Status); the comment keeps the next item numbered 7. -->

7. **low – `linux/shell.rs:32`, `desktop_entry.rs:169`, `terminal.rs:57`.** Lossy path conversion: non-UTF-8 names fail
   in `xdg-open`, "Open with" and "Open in terminal".
<!-- 4.8 and 4.9 are fixed (see Status); the comment keeps the next item numbered 10. -->

10. **low – `linux/thumbnailers.rs:134, 46-54`.** Thumbnailer `Exec` split on whitespace without quote handling; the
    group is ignored and `Exec = …` (with spaces) is not recognized.
<!-- 4.11 to 4.13 are fixed (see Status); the comment keeps the next item numbered 14. -->

14. **low – `scripts/headless.sh:40, 55`.** `$XDG_RUNTIME_DIR` under `set -u` → "unbound variable" instead of a clear
    message.
15. **low – `linux/desktop_entry.rs:78`.** Desktop file IDs are only looked up flat; `kde4-okular.desktop` in a
    subfolder is missing from "Open with".

Checked and found fine: `local_socket.rs` (0700, `SO_PEERCRED`, flock), `temp_folder.rs`, `pty.rs` (`CLOEXEC`,
`setsid`), `connect.rs`, `update.rs` (https-only), `signing.py`, `release.sh`, `deploy.ps1` (PowerShell 5.1),
`tests/loc_limit.rs`, `tools/vpointer`.

## 5. App window (`crates/filemar/src/app`)

<!-- 5.2 and 5.3 are fixed (see Status); the comment keeps the next item numbered 4. -->

4. **low – `context_menu.rs:174`.** With no list (shell tab), every file command reports "enabled" but does nothing.
5. **low – `list_glue.rs:170`, `context_menu.rs:186`.** "Extract here/to" is enabled for an archive inside an archive
   and ends in an error card.
6. **low – `dialog.rs:273`, `file_ops.rs:224`, `trash.rs:66`, `undo.rs:96, 99`, `tagging.rs:158, 245`.** Counts go
   through `tf!` instead of `tn!` ("1 items renamed"), against the i18n rule.
7. **low – `terminal_actions.rs:316, 322`.** Hard-coded shortcut labels `"Ctrl+Shift+C"`, `"Ctrl+V"` (German shows
   "Strg" elsewhere). **Fix:** `keymap::label`.
8. **low – `address.rs:50-61` (with `crates/filemar/src/widgets/text_input.rs:293`).** Tab in the address bar ignores
   modifiers: Shift+Tab moves forward, Ctrl+Tab is swallowed.
<!-- 5.9 is fixed (see Status). -->

Checked and found fine: no GPUI state off the UI thread, blocking work on workers, confirmations for permanent
deletes, custom commands launched with an argument vector, keyboard `typing()` handling, undo/redo.

## 6. File list, sidebar, navigation, icons, watcher

<!-- 6.3 to 6.8 are fixed (see Status); the comment keeps the next item numbered 9. -->

9. **low (performance) – `list/nav.rs:366`.** `stash()` skips caching during a background reload: folders the watcher
   keeps refreshing are never cached, so Back/Up miss the < 1 ms target.
<!-- 6.10 is fixed (see Status); the comment keeps the next item numbered 11. -->

11. **low (performance) – `icons/worker.rs:66-84`.** The LIFO request stack is never pruned while scrolling; workers
    decode thumbnails for every row passed. **Fix:** cap the stack.

Checked and found fine: layout and hit-testing, selection across reloads, search/compare/tags staleness checks, watcher
debounce, no UI-thread I/O, no hard-coded texts.

## 7. Settings window, widgets, dialogs

<!-- 7.2 to 7.6 are fixed (see Status); the comment keeps the next item numbered 7. -->

7. **low – i18n rule violations:** `widgets/slider.rs:83` (`value == 1`), `dialogs/confirm.rs:80` (`running == 1`);
   counts via `tf!` in `dialogs/disk_usage.rs:122, 166, 182`, `dialogs/rename_view.rs:186, 188`, `prefs/files.rs`
   (`prefs.forget_views_folders`).
<!-- 7.8 is fixed (see Status); the comment keeps the next item numbered 9. -->

9. **low – `widgets/number_field.rs:45` vs `:73`.** Shows the unclamped value but uses the clamped one; batch rename
   keeps `digits = 0`.

Checked and found fine: no UI-thread I/O in properties, disk usage, batch rename, backup; rename execution never
overwrites.

## 8. Background operations, preview, terminal UI, update, runner

<!-- 8.2 is fixed (see Status). -->
<!-- 8.3 is fixed (see Status); the comment keeps the next item numbered 4. -->

<!-- 8.4 and 8.5 are fixed (see Status). -->
<!-- 8.6 is fixed (see Status); the comment keeps the next item numbered 7. -->

<!-- 8.7 to 8.9 are fixed (see Status). -->

Checked and found fine: the update signature check (exact manifest bytes, namespace, `verify_strict`, pinned key, no
downgrade or replay), https-only downloads, size caps, single-entry extraction with hash check, atomic persistence,
bracketed paste stripping ESC, image decode limits. (The missing target binding is item 1.5.)

## 9. Tabs, commands, self-test, theme, window registry

<!-- 9.2 to 9.4 are fixed (see Status); the comment keeps the next item numbered 5. -->
5. **low – `bench/measure.rs:323-324`.** The search timer starts after `bench_search` returns, so the start cost is not
   measured.
<!-- 9.6 and 9.7 are fixed (see Status); the comment keeps the next item numbered 8. -->

8. **low – `theme/metrics.rs:108-110`.** `TAB_CLOSE_MIN_WIDTH` (96) is below `TAB_MIN_WIDTH` (100), so the rule in
   `app/tab_bar.rs:245` never applies.

Checked and found fine: no duplicate default shortcuts, keymap round-trip, overrides applied everywhere, animations
come to rest, tab close/move logic, window registry and session saving, `build.rs`.

## 10. Build and release process

<!-- 10.1 to 10.4 are fixed (see Status); the comment keeps the next item numbered 5. -->

5. **low – `crates/filemar-platform/src/linux/thumbnailers.rs:96`.** The thumbnail failure cache path contains
   `CARGO_PKG_VERSION`: every bump discards it and leaves old folders behind.
<!-- 10.6 is fixed (see Status). -->

## Suggested order

1. Security: done (1.5 and 4.9 are fixed).
2. Wrong results: done (5.2, 8.5, 9.4; before them 9.2, 9.3 and 7.2–7.5).
3. Release process: done (10.5, low, is left).
4. Wrong targets among the low items: done (third batch).
5. The i18n rule violations (5.6, 5.7, 7.7), then the remaining low items; the Linux items together with a test run
   on Linux; the performance items (6.9, 6.11) with measurements on real hardware.
