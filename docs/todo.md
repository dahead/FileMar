# Open todos

Everything still open, collected on 2026-12-01 from the removed review, findings, plan and test documents. Details
of an item are in git: `git show 87835ce3:docs/<file>` (named per item). Line numbers there refer to older code;
check each item against the code before working on it.

## Bugs

- **"Open folders with filemar" on Linux**: `scripts/install.sh`'s `exec_arg` quotes every path, so xdg-mime skips
  the desktop entry and reports Thunar although `mimeapps.list` lists filemar first. Fix: quote only where the
  desktop entry specification asks, like the platform's `desktop_entry::exec_arg`. Waits for the user's OK.
  (`architecture.md`, end of part E)
- **Case-only rename on a case-insensitive server** always fails (`remote/items.rs`). Fix: when `to` equals `from`
  ignoring case, rename directly or through a temporary name. (`CODE-REVIEW.md` L1)
- **Windows quick look of a server file** hands the `sftp://` path to the preview host (`preview/load.rs`,
  `NativeSlot::place`). Fix: never `Loaded::Native` for remote paths, or carry the local path in it. (L7)
- **Windows: virtual files of one drop with the same name overwrite each other** (`windows/dnd/virtual_files.rs`):
  several Outlook mails with the same subject, only the last arrives. Fix: `unique_name` for later duplicates. (L20)
- **Server preview cache** (`remote_files.rs`): never trimmed (up to 32 MB per file and version), and a download still
  being written can be shown truncated. Fix: download under a temporary name, rename when complete; cap the cache.
  (L23)
- **`known_hosts` read error shown as an unknown host key forever** (`filemar-remote/src/sftp_auth.rs`): a
  `known_hosts` with a non-UTF-8 byte blocks every SFTP server. Fix: report read/parse errors as their own problem
  naming the file, or honor the accept there too. (L24)
- **A remembered server's connect navigates whatever tab is active when it ends** (`app/remote_connect.rs`), up to
  20 s later, without feedback meanwhile. Fix: remember the tab id at the click. (L25)
- **i18n rule violations**: `widgets/slider.rs` (`value == 1`), `dialogs/confirm.rs` (`running == 1`); counts via
  `tf!` instead of `tn!` in `dialogs/disk_usage.rs`, `dialogs/rename_view.rs`, `prefs/files.rs`
  (`prefs.forget_views_folders`). (`CODE-REVIEW.md` 7.7)
- **`widgets/number_field.rs`** shows the unclamped value but uses the clamped one; batch rename keeps `digits = 0`.
  (7.9)
- **`theme/metrics.rs`**: `TAB_CLOSE_MIN_WIDTH` (96) is below `TAB_MIN_WIDTH` (100), so the rule in `app/tab_bar.rs`
  never applies. (9.8)
- **Thumbnail failure cache** (`linux/thumbnailers.rs`): its path contains `CARGO_PKG_VERSION`, so every version bump
  discards it and leaves old folders behind. (10.5)

## Performance

- **Watcher batch**: 1,000 changes take 12.1 ms at 100k items (`listing::apply_changes`), target < 5 ms. Measure on
  the user's Linux hardware first (a later run measured 2.7 ms).
- **Refresh's UI part** measured higher after R7 although R7 changed no code of that path; confirm on the user's
  hardware, and if it holds, move the drop of the old 100k listing in `listing replaced` (`list/browsing/read.rs`)
  out of the span or off the UI thread. (`review-patterns-2026-11-30.md` R7)
- **`stash()` skips caching during a background reload** (`list/browsing/nav.rs`): folders the watcher keeps
  refreshing are never cached, so Back/Up miss the < 1 ms target. (`CODE-REVIEW.md` 6.9)
- **Icon request stack never pruned while scrolling** (`icons/worker.rs`): workers decode thumbnails for every row
  passed. Fix: cap the stack. (6.11)
- **Landscape contact shadows**: check that frames stay below 4 ms with 100k items. (`todo-views.md`)

## Refactoring

- **God objects and illogical code** (`FileList`, the classic view, the view registration, `app/active_list.rs`,
  R2 (d), `Shells` / `TabMoves`, R10 (b)'s leftovers): one plan, `docs/plan-god-objects.md`.
- **Choices as a column of the command table** (optional, like owner and toggle). (R6 (c))

## Decisions for the user

- **"Files changed" entry** (R3 (b)): (1) one `files_changed(folders, Reread::{Unwatched, Always}, select, cx)`;
  `refresh_folders` (undo/redo, drag out, pane rename) then also rechecks search hits, deep items and scanned
  subfolders in other lists (more correct, a behavior change); or (2) two entries with clear names, `files_changed`
  and `reread(select)`, no behavior change.
- **The workspace's read type** (R10 (a)): `WinRead::tabs()` panics for the workspace's own calls. (1) a generic read
  type the compiler enforces (`WinRead<'a, NoTabs>`, a type parameter on every `with_part`), or (2) `tabs()` returns
  `Option<&Tabs>` (recommended: small).
- **Preview of a file inside an archive**: extract it for the preview like Open and Copy, or keep "No preview for
  files inside an archive"?
- **Tag views** list real files but cannot rename or delete them (saved-search results can): allow it?
- **Compare view**: mark a pair whose verdict rests on what could not be read ("content not readable") instead of
  showing the verdict by the times?
- **Memory budget**: drop view states per view (space and calendar would then scan from disk again when shown)?
- **Server operations follow the local engine's rules** (folder merge on a move within one server, conflict
  questions, a server root refused, special files reported, item-counted delete, `.tmp` temp names): each can be
  reverted if unwanted.
- **Operation path parsing**: stricter parsing with the learned folders (an unseen folder named like an archive is
  refused) is a one-line change.
- **Keys without a `Key` variant**: the context-menu key and the dead keys (`~`, `^`, `°`); adding them makes them
  bindable.
- **FSN vs. landscape**: whether the FSN view replaces the landscape view.

## View ideas (not decided)

Timeline (rejected for good: water reflection, ripples, break marks, fan or cover-flow looks, a continuous zoomable
axis, on-screen unit switch, the lightning bolt):
- Facade depth (2.5D): a darker side face, a roof edge and a soft moon shadow per tower; decide after a prototype.
- Clouds in the light theme: a few soft clouds with parallax instead of the faint stars.

3D landscape:
- Thumbnails on the roofs of near image and video blocks, from the icon cache.
- "More not shown" at a platform's edge as a hinted row of fading blocks, not only a line in the info panel.
- Scanned items: dragging picked items out; cut, copy, delete and rename on them.

## Manual tests

Nothing since the architecture review is tested by hand yet: the architecture review's fixes (A4–A10, B11–B15,
the small items), the migration M4–M8 and the pattern review R1–R10. The test plan with every check, ordered by risk,
is `git show 87835ce3:docs/test-plan.md` (section 28 says what first, sections 29–34 cover M4–M8 and R1–R10).
Windows: testers on real Windows hardware, not the VM.
