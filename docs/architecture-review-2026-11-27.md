# Architecture review 2026-11-27

Base: ZIP snapshot of 2026-11-27 (version 0.1.13, no git metadata) · Scope: `crates/filemar-core`,
`crates/filemar-platform`, `crates/filemar/src/app`, `crates/filemar/src/list` (~84k lines) · Focus: code quality and
architecture – efficiency, several ways of doing the same thing, consistent interfaces, idiomatic Rust.

Line numbers refer to the snapshot.

Revised after feedback (same day): A1 keeps the view states (switching a view must stay instant) and adds the
view lifecycle; A5 keeps translation in core, as the project intends.

## Status (2026-11-28)

Every finding is done; none is tested by hand yet (test plan `docs/test-plan.md`, section 20 says what first).
Milestone tags for `git bisect`: `done-b15`, `done-a5`, `done-a9`, `done-small`, `done-a6`, `done-a10`,
`done-followups`, `pre-a7`, `done-a7`; the last tested state is `tested-a3`.

| Item | State | Commits |
|---|---|---|
| A1, A2, A3, A8 | done and tested (2026-11-27) | see each |
| A4, B11–B14 | done (2026-11-27), test plan sections 18–19 | see each |
| B15 | done | `3e3f77aa` |
| A5 | done | `6e298747` … `7db42afc` |
| A9 | done | `85d3cf01` … `c2cabc22` |
| N1, N2, N4, N5, i18n items | done (N3 earlier) | see "Minor items" |
| A6 | done | `b694aa5c` … `1eab8220` |
| A10 | done; `Root` keeps its glue (see A10) | `7721c2ae` … `e92f752a` |
| Follow-ups (splits, references by name, icon key) | done | `8b6013bf` … `30c5015d` |
| A7 | done | `cf1beb9c` … `6abfb36c` |

Bugs found and fixed on the way (each in its own commit, steps to reproduce under its item): B15 (A4), the lossy
folder comparison of the old local engine `331dfe80` and `LocalPath::of` taking a server root for a local path
`9aa90614` (both A7).

Product decisions, not built (yours):
- B8 – the preview of a file inside an archive: extract it for the preview like Open and Copy do, or keep "No
  preview for files inside an archive"?
- Tag views list real files but cannot rename or delete them (saved-search results can): allow it or keep them
  read-only?
- B14/B15 – should the compare view mark a pair whose verdict rests on what could not be read ("content not
  readable"), instead of showing the verdict by the times?
- A1 – dropping view states through the memory budget: per view (space and calendar would scan from disk again
  when shown).
- A7 – server operations now follow the local engine's rules (folder merge on a move within one server, conflict
  questions, a server root refused, special files reported, item-counted delete, `.tmp` temp names, a failed move
  across file systems removing nothing of that source); each can be reverted if unwanted. A German UI copies in
  place as "- Kopie" (asked for).
- A7 – operation paths are parsed with rules that take every real folder as real (an unseen folder named like an
  archive is not refused); stricter parsing with the learned folders is a one-line change.
- A9 – the context-menu key (`"menu"`) and the dead keys (`~`, `^`, `°`) have no `Key` variant; adding them would
  make them bindable as shortcuts.

## How this review was done

- Read-only review of the four areas, every finding checked against the code before it was written down.
- `cargo clippy` (default lints, then `-W clippy::pedantic -W clippy::nursery`) on `filemar-core`, `filemar-platform`
  and `filemar-i18n` with Rust 1.97 (`--ignore-rust-version`; the pinned 1.98 toolchain could not be downloaded).
- Copy-paste detection with jscpd 4.3 (min. 70 tokens / 8 lines) over the four areas.
- grep-based metrics for patterns (counts below are for the named directories).

Not done: the `filemar` crate was not compiled (GPUI needs system libraries), Windows code was read but not compiled,
nothing was run, the `unsafe` blocks of `filemar-platform/src/windows` (328) were not audited in detail. The earlier
reviews (`docs/CODE-REVIEW.md`, `docs/findings-2026-11-26.md`) focus on bugs; this one complements them on structure.

## Summary

The code is careful and disciplined at the level of functions: the core is built for performance, the project rules
hold, duplication is low and clippy is clean. The weak points are structural: two very large types (`FileList`,
`Root`) whose files share all private state, and several parallel mechanisms for the same concern (cancellation,
errors, background work, staleness stamps, path comparison, location kinds). Many bugs of the earlier reviews (stale
item indices per view, server or virtual paths reaching local-only code) belong to classes that this structure
invites.

## Strengths

- **Listing design** (`listing/mod.rs`): names in one string arena, 56-byte `FileItem`s, sort and filter on index
  vectors, a natural-sort prefix key, sort on compact entries with `par_sort_unstable_by` above a threshold
  (`listing/sort.rs:146`), a pass-through hash for the name index (`listing/changes.rs:28`).
- **Rules hold:** no code file over 600 lines; no `cfg(target_os)` in core or in the app crate; platform differences
  reach core as values and traits (`PathCase`, `NameRules`, `DirReader`, `Files`).
- **Low duplication:** jscpd finds 0.51 % duplicated lines (36 clones in 84k lines).
- **Clippy:** default lints give no warning in core, platform and i18n. Pedantic/nursery report mostly style; the two
  "looks like a bug" hits (`file_ops/conflict.rs:101`, `scape/glide.rs:73`) are false positives.
- **Command registry:** one table feeds menus, shortcuts, palette and tooltips; `Root::run_command` and
  `command_state.rs` keep what a command does and whether it is enabled in one place each.
- Exclusive creation (`create_new`) wherever a free name is picked, so the check-then-create pattern cannot
  overwrite.

## Findings

### A1 – `FileList` is a god object; the special views have no common interface

Status: done (2026-11-27), `434f33c8` … `2ae45789` (steps 1a–5o): `ScanJob<T>`, the `ListView` trait with enter and
leave, `ViewStates`, `ListCore` with `ViewCx` / `ListInfo`. Still open: the memory budget does not drop view states
yet (a dropped space or calendar state would scan from disk again when shown).

Finding:
- `FileList` (`list/mod.rs:102`) has 83 fields and about 1,000 methods in 129 files.
- Every list holds the state of all eight special views at once (`scape`, `timeline`, `metro`, `fps`, `plat`,
  `space`, `calendar`, `library`).
- Which view handles an event is decided by if-chains in at least seven files: `canvas.rs:78–87` (paint),
  `keys.rs:36–69` (keys), `pointer.rs:68–77`, `drag.rs:87–130`, `actions.rs:155–170`, `show.rs:116–119`, `look.rs`.
- The per-view entry points have different signatures: `fps_key_down(event, window, cx)`,
  `plat_key_down(event, cx)`, `scape_key_down(ks, cx)`.
- Each view has its own scan state type (seven): `timeline/scan.rs:15`, `metro/scan.rs:37`, `space/scan.rs:31`,
  `scape/scan.rs:33`, `plat/live.rs:52`, `calendar/scan.rs:37`, `fps/live.rs:39`. Those of calendar and space are
  nearly identical (`fits`, `running`, `progress`, `stop`, `Drop`).

- The view lifecycle has no single place: `set_mode` (`look.rs:242–262`) calls enter hooks for four views with
  different signatures (`timeline_entered()`, `metro_entered()`, `fps_entered(from)`, `plat_entered(from)`); leave
  and release hooks for four views are checked on every frame in paint (`canvas.rs:65–76`: `fps_release`,
  `plat_release`, `space_leave`, `calendar_leave`); landscape, timeline, metro and library have no leave hook, so
  whether their work should stop when the view goes is not stated anywhere.

Effect: a new view, or a new kind of event, means touching about ten places; a missed one is the bug class of M11
(drops in the landscape hit the 1×1 grid) and of 2.6 and 3.1–3.4 of the 2026-11-26 findings (stale indices per view).

Suggestion:
- `trait ListView { fn enter(..); fn leave(..); fn paint(..); fn key_down(..) -> bool; fn pointer(..); fn hit(..);
  fn listing_changed(..); … }` with one signature per event; `set_mode` calls `leave` of the old view and `enter` of
  the new one, paint no longer checks the mode.
- Keep the states of views that were shown, so switching back stays instant and needs no new scan (today a finished
  result survives leaving; only running scans stop). Hold them in one `ViewStates` container, created on first use
  (`Option<Box<Scape>>` …), which the memory budget (`budget.rs`) may drop like a stashed folder. Whether a view's
  state is dropped is a decision per view, not a side effect of the structure.
- Open, left for later: the `ViewStates` (made in step 4) are not yet dropped by the memory budget. Dropping one
  changes behavior: space and calendar scan from disk and today keep their finished result across an unload, so a
  dropped state would mean a new scan when the view is shown again. Decide per view before adding it.
- Staleness after a reload goes through the listing stamp (A2), not through dropping the state.
- A generic `ScanJob<T>` (control, run id, source/fits, progress, cancel on drop) instead of seven scan types; the
  calendar and space ones first.
- Views get a narrow context (listing, view order, selection API) instead of all 83 fields: split `FileList` into
  disjoint fields (`core: ListCore` with listing, order, view, selection, stamps; `views: ViewStates`; the rest), so
  `self.views.active_mut(mode).key_down(&mut self.core, ..)` borrows them separately.

### A2 – Item indices are untyped; their validity is checked by hand

Status: done (2026-11-27).
- Step 1, `IndexStamp { load, epoch }` as the one stamp of item indices (`ListingStamp` and `BuiltStamp` hold it):
  `3f0ed55a`.
- Stale-index bugs found by the audit, fixed before step 2: `7333397a`, `c65430b5`, `a4ee0b2a`, `7113b17e`,
  `f05f7bcf`, `72d1f476`, `56251d91`, `07370d79`, `fb415135`, `148a363b`, `84d42a3c`, `40c8271c`, `414266ea`.
- Step 2, `ItemIx` and `ItemVec` in core, `Listing` accessors by `ItemIx`: `327a5e7f`, `aaeea337`, `8696eaec`.
- Step 5, `ItemRef` with `ListCore::resolve` (same stamp, in range, not removed) and `ListCore::accepts` for
  batches: `48f32898`, `46bbc4c7`, `73f10342`, `c09711fc`, `43fa4e38`, `d22a259c`, `d1c52db2`, `49e8efb8`,
  `996c7cc4`, `5702653b`.
- Numbers (app crate): `as usize` 800 → 499 (`list/` 736 → 449; none of them can touch an item index, `ItemIx` has
  no `as` conversion); calls like `.item(i as usize)` 174 → 0; `.as_usize()` in `list/` 6 (compare view files,
  an element id, the platformer map's rows), `ItemIx::new` / `from_usize` in `list/` 1 each.
- Deviation from the suggestion: `ItemRef` holds an `IndexStamp`, not a `ListingStamp` (the content version does
  not change what an index means), and `resolve` / `accepts` are on `ListCore`, which the views get.
- Follow-up, not built: references the user sees (landscape road, platformer walk goal, followed cursor,
  first-person spots) are let go after a refresh that renumbers the items. They could be found again by a hash of
  the item's name kept beside the `ItemRef` (looked up like the folder sizes after a reload), so the road stays
  chosen, the walk goes on, the camera keeps its place and files keep their spots. The cost is 8 bytes per kept
  reference (per spot for the room) and one hash per reference on a renumbering refresh.

Finding:
- Index vectors are `Vec<u32>`, the `Listing` accessors take `usize` (`listing/mod.rs:141–194`): 145 calls of the form
  `.item(i as usize)` in the app crate (733 `as usize` in `list/` overall, not all of them indices).
- Whether an index is still valid is compared by hand at 26 places (`generation != self.load_generation` and
  similar).
- One concept, several shapes: `ListingStamp` (`list/content.rs:60`), the tuple `built_stamp() -> (u64, u64, u32)`
  (`content.rs:44`, used by metro, space and calendar), `icon_generation: (u64, u64)` (`list/mod.rs:228`),
  `Option<(u64, bool)>` in scape (`scape/scan.rs:34`), plain `load_generation` elsewhere.

Suggestion:
- Newtype `ItemIx(u32)` with `Index<ItemIx>` on `Listing` and the index vectors as `Vec<ItemIx>`.
- `ItemRef { ix: ItemIx, stamp: ListingStamp }` for everything that leaves the UI thread or outlives a frame, and
  `FileList::resolve(r) -> Option<ItemIx>` as the only way back. The staleness check is then enforced by the types.
- One stamp type for all workers (extend `ListingStamp` with what `built_stamp` adds).

### A3 – Location kinds are encoded in path strings

Finding: `::Tag:`, `::Compare:`, `::Search:`, `::Jobs`, `::ThisPC`, `::Trash`, `::Mount:`, `::Server:`, `sftp://`
and archive paths all travel as `PathBuf` and are told apart by prefix checks: `is_remote` 59, `virtual_folder::*` 66,
archive checks 24, `has_local_items` 22 – about 170 places. The loader dispatches by an if-chain over them
(`list/loader.rs:59–110`). L7 (a server path handed to the preview host) and 2.5 (`cd ::Search:<name>` sent to a shell)
belong to this class.

Suggestion: parse once at the boundary into `enum Location { Local(PathBuf), Archive { archive, inner },
Remote(RemotePath), Virtual(VirtualFolder) }`; local-only functions take a `LocalPath`. Strings stay only in the
session file and the address bar.

Status: done (2026-11-27), manually tested (tags `tested-a3-1-5` for steps 1–5, `tested-a3` for all of it).
- Step 1, core's transfer end renamed to `Endpoint`, freeing the name: `b45997b5`.
- Steps 2–4, core `place::Place` and `PlaceKind` (named so because the platform's `Location` already means the
  navigation pane's drives), parsed once and kept privately by `ListCore` and `Tab` with one setter each, the loader
  as one `match`: `9523f0da`, `4d399713`, `7b28c18f`, `f1bf4fb0`, `64bce51a`.
- Step 5, every area asking the place instead of checking prefixes, `virtual_folder.rs` folded into
  `place/text.rs` (private to the place module): `bfe8c909`, `44fc3718`, `9415afc5`, `e98616e9`, `4897dace`,
  `461b96d3`, `3eb96e7b`, `e67084f6`, then `4b2191df` (item icons and thumbnails by a borrowed `ItemAt`).
- Step 6, core `LocalPath`, taken by every `Platform` function that opens, starts, shows or reads a path: lent by
  a local place, checked by `LocalPath::of` for outside input, or `LocalPath::from_system` where the system hands
  out the path: `c8d8ea9f`, then `c80886be` (the restored shell folder checked, not trusted).
- Bugs of this class fixed on the way: B1 `967dd59c`, B2 `25a528e5`, B3 `d2cd167a`, B4 `5f368a2b`, B5 `1e92a8f2`,
  B6 `cc39c1fa`, B7 `9210a6ef`, B9 `80008cbf`, B10 `8a212535` (a server file's local copy reaches the preview
  host); `54cba3c1` (nameless tags and saved searches never reach a place constructor's assert); `1d1e3fc7`
  (message ids instead of std's English "invalid input parameter" / "entity not found" for a path not on this
  computer, a bad server address and an archive item's preview; a link drop only from and into this computer);
  B11 `194319ee` (a shell's folder report is followed only from this computer, not from a server it went to by ssh).
- Numbers (lines in `crates/*.rs` without definitions, comments and `use` lines; before = `454f4875`, the base of
  A3, after = `3e193c7b`; the finding's numbers above were counted on `224e1f03` a little differently):

  | Check | before | after |
  |---|---:|---:|
  | `is_remote(path)` on a path's text | 46 | 27 (item paths of operations, shelf, clipboard, dialogs, not places) |
  | `.is_remote()` on a kept place or list | 10 | 19 |
  | `virtual_folder::*` (prefix checks of virtual places) | 121 | 0 (`place::text`, private to the place module) |
  | archive checks (`in_archive`, `split_archive_path`, `is_archive_name`) | 22 | 12 (8 in the archive code itself) |
  | derived checks (`has_local_items`) | 23 | 21 (all read the kept place's kind) |
  | kind of an unkept path (`kind_of`, `PlaceKind::of`) | 0 | 22 / 19 |
  | `LocalPath::from_system` | 0 | 11 (12 after step 6) |
  | `require_local` / `local_path` (checked `LocalPath::of`) | 0 | 13 / 8 |

Notes for later, not built:
- A search hit's icon and thumbnail key (`ItemAt::Below`) is hashed from its root, subfolder and name, so it differs
  from the same file's key in its folder's view and the image is asked for twice. Hashing the parts as if they were
  joined (without building the path) would let both share one cache entry.
- Nameless entries left out of an import are named in the import question by their field names (`tags`,
  `saved_searches`); they could get a message id.
- `apps_for` answers "apps for a name" for server files (by the name's extension); it could get its own signature
  instead of a path that is not on this computer.
- `crates/filemar-core/src/settings.rs` has 574 lines, close to the 600-line limit; split it before it grows.
- Platform errors still shown with std's English kind text, none reached by a path not on this computer: udisks
  `NotFound`, Windows `eject` and `attributes` `InvalidInput`, FTP's starting `NotFound`, a missing
  `SSH_AUTH_SOCK`.
- A restored shell folder inside a real folder named like an archive (`x.zip/sub`) that has not been learned yet at
  start starts the shell in the home folder.

Known gap, accepted: a shown folder `x/backup.zip` that is replaced on disk by a file of that name keeps the folder
kind until the next refresh (F5). Before A3 every check read the learned archive folders live and followed at once;
now the kind is parsed when the folder is shown, refreshed or prefetched.

Product decisions, not built:
- B8 – The preview of a file inside an archive says "No preview for files inside an archive", while Open and Copy
  extract the item first. Extract it for the preview too, or keep the preview off for archive items?
- Tag views list real files but cannot rename or delete them, while saved-search results can be renamed and
  deleted and compare results deleted. Allow rename and delete in tag views too, or keep them read-only?

### A4 – Cancellation is modeled in six to seven ways

Finding:
- `Result<_, Cancelled>` (`control.rs:21`; folder sizes, disk usage, compare tree, scape).
- `io::ErrorKind::Interrupted` (`hash.rs:130`, `library.rs:109`, `file_ops/conflict.rs:98`,
  `remote/transfer.rs:312`).
- `io::Error::other(t("common.cancelled"))` (`archive/meter.rs:9`, deliberately not `Interrupted`: `io::copy` retries
  that forever, as its comment says).
- `CopyError::Cancelled` (`file_ops/copy.rs:15`).
- `stop: &dyn Fn() -> bool` in seven APIs (`DirReader::read_dir_until`, `RemoteFs::list`, `ArchiveIndex::open`,
  `totals_until`, …).
- `Arc<AtomicBool>` (`list/loader.rs:50`).
- `OpOutcome::cancelled`.

`Interrupted` means "try again" in `std`, so using it for cancellation is a trap that `meter.rs` already had to work
around. `DirReader::read_dir_until` (`dir_reader.rs:49`) ends with `Ok` when stopped: a partial listing looks
complete, and every caller must remember to check `control.is_cancelled()` afterwards (`library.rs:108`).

Suggestion:
- One `Cancelled` type; `impl From<Cancelled> for io::Error` as `io::Error::other(Cancelled)`, and
  `fn is_cancelled(e: &io::Error) -> bool` by downcast.
- APIs take `&Control` everywhere (closures and flags go).
- Partial results say so: `Result<Completion, io::Error>` with `Completion::{Done, Stopped}`.

Status: done (2026-11-27), `121570a6` … `b9248254`; not yet tested by hand (`docs/test-plan.md` section 19).
- Bugs found in the inventory, fixed first: B12 `c79cbf92` (a folder compare by content stopped while reading a
  subfolder's last file decided that pair by its times and cached the verdict as if read), B13 `2aa9ac82` (hashing
  and the conflict's content compare did not retry a read interrupted by a signal, and Properties took it as a
  cancel).
- Found after the steps: B14 `bfc62125` (a folder compare by content whose "same" rested on a file that could not
  be read, its times standing in for its bytes, was cached as a content result, so comparing again never read the
  file again).
- Step 2, core `control`: `Cancelled` (shown "Cancelled", an `std::error::Error`, carried in `io::Error` as
  `io::Error::other(Cancelled)`), `Cancelled::is` (also through wrapping errors and their sources), `Completion`,
  `Control::child` (cancelled with its parent or alone, pauses with the root) and `Control::never` (one shared
  control for reads that cannot be cancelled): `121570a6`.
- Step 3, the sites that made or detected a cancellation: file copy (`CopyError` gone, `Tick` returns
  `Result<(), Cancelled>`, Windows maps an aborted `CopyFileEx` to `Cancelled` only when its own tick cancelled)
  `d88e9e15`, archives `1c2c22c8`, hash and library shelf `b547775d`, server transfer `1caf3cfb`, update download
  (app and both platforms) `e6fdebde`, Properties' hash result `1f516ea9`.
- Step 6 before step 4, the list loader's `AtomicBool` became a `Control`: `f254494d`.
- Step 4, stop closures became `&Control`: `DirReader::read_dir_until` `a7ccee1a`, `RemoteFs::list` and
  `Endpoint::list` `2b0dc099`, `ArchiveIndex::open`/`open_cached` and the tar listing `36bab5f2`, counting
  (`totals`, `small_totals`, a copy's count thread with a child control instead of its `finished` flag) `c5de792a`.
- Step 5, partial results typed: a stopped folder read or server listing fails with `Cancelled` instead of `Ok`
  (`b0f1aef3`, `11faaf02`; the library's check afterwards and the transfer walk's went), counts return
  `Completion` and `small_totals` tells a cancel from "too large" (`11b31da9`), an extraction for a drag fails with
  `Cancelled` instead of returning partial copies, and a stopped archive listing sends no error text (`b9248254`).
- Numbers (before = `194319ee`, after = `b9248254`):

  | Check | before | after |
  |---|---:|---:|
  | `ErrorKind::Interrupted` made as a cancel | 7 | 0 (10 EINTR retry loops and 1 pass-through stay) |
  | `io::Error::other(t("common.cancelled"))` | 1 (3 uses) | 0 |
  | `CopyError` | 1 enum, 6 `Cancelled` uses | 0 |
  | stop closures `Fn() -> bool` in signatures | 14 | 0 (one private `limit` closure in `add_totals`) |
  | `AtomicBool` cancel flags | 1 | 0 |
  | detection by error kind or empty text | 2 | 0 (`Cancelled::is`: 4) |
  | stopped reads ending with `Ok` | 4 APIs | 0 |
  | `is_cancelled()` calls outside `control.rs` | 56 | 62 (closures inlined; checks after a partial `Ok` gone) |

Left as they are, on purpose: the checks "an error after a cancel is the cancel" (update, sync, archive extract and
compress, server transfer), where a killed program or a broken stream fails as a consequence of the cancel; the
"deliver nothing after a cancel" guards in workers; `Result<_, Cancelled>` in the nine scans; the private typed
values `Pair::Cancelled`, `hash_file`'s `None` and `ConflictHandler::resolve`'s `None`; the trash restore and purge
callbacks that return "go on" (`Platform::trash_restore_each`, `trash_purge_each`). The updater's
`Result<_, String>` with "update was cancelled" goes with A5: an area error enum gets a `Cancelled` variant, and its
`From<io::Error>` maps an error that carries `Cancelled` to it.

Open question (product decision, not built): should the compare view mark a pair whose verdict rests on a file
that could not be read ("content not readable"), at the top level and for a subfolder (B14), instead of showing
the verdict by the times like any other?

B15 – a folder that cannot be read on one side is left out by the subfolder walk (`TreeCompare::same_level`
returns "same" for it), and that verdict was cached like any other, in every mode: once the folder is readable
again, comparing again keeps the old "same". Reproduce: `A/s/t` and `B/s/t` with different contents, `chmod 000
B/s/t`, compare with **Compare subfolders** (any mode): `s` same; `chmod 755 B/s/t`, compare again without F5:
still same. Design: `same_level` reports an unreadable folder through the walk's `unread` flag (the one B14 added
to `Verdict`), so a "same" verdict that skipped a folder says `unread` and is not cached; a difference found
elsewhere stays a cached result, as for files. No other change; the compare view still shows the pair as before.
Status: done (2026-11-28), `3e3f77aa`, tag `done-b15`; not yet tested by hand.

### A5 – Error handling is inconsistent

Finding:
- Mostly `io::Error`, but core translates the text at creation (`io::Error::new(kind, t("…"))`), mixed with
  untranslated English: "no folder", "no name" (`file_ops/new_item.rs:13–14`), "no parent folder"
  (`undo/revert.rs:179`), "tar archive is cut off", "damaged tar header" (`update/tar.rs:39, 83, 92`), "cancelled"
  (`hash.rs:130`).
- 16 × `Result<_, String>` in core and platform (`update/`, `rename/execute.rs`, `compare_files/link.rs`,
  `trash_folder.rs`, `Platform::trash_restore`, `Platform::trash_purge_each`).
- Per-path errors as `Vec<(PathBuf, String)>` (`file_ops::Trash`, `file_ops/mod.rs:68`) and as `Vec<OpError>`
  (`file_ops/mod.rs:100`).
- Two error enums in core (`CopyError`, `SignatureError`).

Translating in core is intended (i18n lives in core), so that stays. What is needed:
- Give the untranslated English texts message ids.
- Replace `Result<_, String>` with typed errors: small hand-written enums per area whose `Display` uses `t()`; no
  new dependency needed.
- One per-path error type (`OpError`) everywhere, also for `file_ops::Trash`.

Status: partly done (2026-11-27), `f8f3a672`: the English error texts of core, platform, remote and the updater
have message ids (19 new ids in `en.po` and `de.po`; "cancelled" uses `common.cancelled`); only the errors of the
socket between filemar processes stay English, they only reach the log. Still open: typed errors instead of
`Result<_, String>`, one per-path error type.

Design of the rest (2026-11-28):
- Step 1, one per-path error: `OpError { path, message }` gets `OpError::new` and `Display` ("path: message") and
  replaces every `(PathBuf, String)` error list: `file_ops::Trash::{trash, restore} -> Vec<OpError>` (and
  `SystemTrash`, `NoTrash`), `undo::Reverted::errors`, `compare_files::unlink`, `rename::execute_many`,
  `RenameResult::errors` (the full path instead of the bare name), `archive::compress::Skipped`, and the platform's
  `TrashRestored::Failed` / `TrashPurged::Failed`. The message stays the translated text (core translates at
  creation, as A5 decided): `OpOutcome` is cloned and compared, which a boxed cause would not allow.
- Step 2, typed errors per area, each a small enum whose `Display` uses `t()`/`tf!`, no new dependency:
  `rename::RenameError` (`rename_one`; the batch's own rename becomes `io::Result`), a private `LinkError` in
  `compare_files::link` (turned into `OpError` at its edge), `settings::ImportError` (read, TOML, not a settings
  file), and `update::UpdateError` for the whole updater, core and app (`parse_manifest`, `check_address`,
  `check_package_address`, `release_asset`, `prepare`, the app's check, fetch and download), with a `Cancelled`
  variant that its `From<io::Error>` picks for an error carrying `Cancelled` (A4). The check's "no release yet"
  test on the error text (`e.contains("404")`) becomes a match on `ErrorKind::NotFound`, which both platforms'
  `download` give for HTTP 404. `Phase::Failed` keeps the shown text (UI state, cloned).
- Step 3, platform trash: `trash_purge_each -> io::Result<()>`. Deviation: no enum; its only failure is that the
  trash cannot be listed, an I/O failure like every other in the platform crate, so one variant would add nothing.
- Step 4, the English texts a user can see in platform and remote get message ids: std's kind texts ("timed out",
  "entity not found", "unexpected end of file", "invalid input parameter", "unsupported") made by the SSH agent,
  the SFTP timeouts, FTP's resolve and stat, udisks, a missing `SSH_AUTH_SOCK`, Windows eject and attributes, the
  Windows network connect and the `Unsupported` defaults of `Platform`.
- Stays: `filemar-remote` has no `Result<_, String>`; the app's UI channels that carry an already shown text
  (loader, operation task, library shelf, Properties' mode, autostart, sync dry run, drop, server address form)
  are UI state, not an area's error; the socket between filemar processes stays English (log only).
- Risks: only types and texts change; a missed `to_string()` would show a debug text, so every `Display` is
  written by hand.

Status: done (2026-11-28), `6e298747` … `7db42afc`, tag `done-a5`; not yet tested by hand.
- Step 1 `6e298747`: `OpError::new` and `Display`; the trash, undo, unlinking, batch renames (`RenameResult` by
  path), skipped archive items and `TrashRestored::Failed` / `TrashPurged::Failed` carry `OpError`.
- Step 2: `RenameError` `077afb33`; `settings.rs` split first (574 lines; `settings/{mod,kinds,store}.rs`, same
  paths and string literals) `6c4a474a`, then `ImportError` and the private `LinkError` `2b76f486`; `UpdateError`
  `4bbab37f` (both platforms' `download` give `NotFound` for HTTP 404, the check matches the kind).
- Step 3 `ea2fc967`: `trash_purge_each -> io::Result<()>`. Step 4 `7db42afc`: 7 new ids (en, de), `Unsupported`
  through one `unsupported()` with `common.not_supported_system`.
- Numbers (before = `b9a51d28`, after = `7db42afc`):

  | Check | before | after |
  |---|---:|---:|
  | `Result<_, String>` in core / platform / remote | 14 / 4 / 0 | 0 / 1 / 0 |
  | `Result<_, String>` in the app crate | 26 | 20 (UI channels, see "Stays") |
  | `(PathBuf, String)` / `(OsString, String)` error lists | 11 types and signatures | 0 (`OpError`) |
  | error enums in core | 1 (`SignatureError`) | 5 (+ `RenameError`, `ImportError`, `UpdateError`, private `LinkError`) |
  | std kind-only errors in platform and remote | 26 | 8 |

- Left on purpose: platform's one `Result<_, String>` is the cached pipe identity of the socket between filemar
  processes (log only); of the 8 kind-only errors, the sockets' `AddrInUse` / `TimedOut` and the temp folder's
  `AlreadyExists` stay internal, and the SSH agent's `UnexpectedEof` and the transfers' `BrokenPipe` (a write
  after the end) cannot happen in use.

### A6 – The `Platform` trait: 92 methods, mixed concerns, mixed conventions

Finding (`filemar-platform/src/lib.rs:90–408`):
- Some areas are services of their own (`dir_reader()`, `files()`, `attributes()`, `tags()`, `trash()`), others are
  flat methods. The trash has both: `trash()` plus six flat `trash_*` methods.
- "Not supported" is said four ways: a `Capabilities` flag, `Err(Unsupported)`, `false` meaning "the caller does it"
  (`toggle_maximized`, `begin_window_drag`), and `None` / empty `Vec` / no-op.
- Starting programs has nine entry points with different argument types: `launch(&str, &[String], ..)`,
  `run_capture(&str, &[&str], ..)`, `run_elevated(&Path, &str)`, `run_as_admin`, `run_as_user`, `open`, `open_with`,
  `open_terminal`, `hand_off_command_line`.
- Thread affinity ("Blocking: workers only", "UI thread") exists only in doc comments.
- Dead methods, leftovers of the removed self-test, 0 callers: `send_chord`, `send_click`, `window_snapping`,
  `memory_usage`, `private_memory`, `named_memory`, `trash_restore`. Their implementations (`windows/input.rs`, both
  `memory.rs`) go with them.
- Both implementations are mostly one-line forwards to module functions (jscpd finds the same 10–20-line blocks in
  `linux/mod.rs` and `windows/mod.rs`).

Suggestion:
- Split by area into traits (`Shell`, `Icons`, `Clipboard`, `Locations`, `TrashBin`, `Volumes`, `WindowChrome`, …),
  following the pattern already used for `DirReader` and `Files`.
- Optional features as `Option<&dyn Volumes>` instead of a flag plus default errors.
- One `LaunchRequest { program, args: Vec<OsString>, dir, elevation, window }` for all program starts.
- UI-thread functions (drag, native menu, window chrome) in a trait of their own, so worker code cannot reach them.

Status: dead methods removed (2026-11-27), `e0011fa0`: `send_chord`, `send_click`, `window_snapping`,
`memory_usage`, `private_memory`, `named_memory`, `trash_restore` with `windows/input.rs` and both `memory.rs`.
Still open: the split into traits.

Design of the split (2026-11-28):
- `Platform` keeps what nearly every area asks (`name`, `capabilities`, `path_case`, `name_rules`) and the
  services it already hands out (`dir_reader`, `files`, `attributes`, `tags`), and gains one accessor per area,
  each returning `&dyn Area` (the platform's unit struct implements every area trait, so an accessor is `self`):
  `trash_bin()` (`trash`, `trash_room`, `trash_content`, `trash_items`, restore and purge), `icons()` (type, item,
  program and place icons, type names, thumbnails), `launcher()` (open, open with, apps, folder programs, program
  starts, terminal, find program, console, rsync path style, elevation state), `clipboard()`, `places()`
  (locations, drives, clouds, pinned folders, shell folders, disk space, volume watch, eject), `network()`
  (reconnect, disconnect, connect server, schemes, SSH agent, network watch), `items()` (file details,
  permissions, links, shortcut targets), `system()` (command line, restart registration, autostart, default file
  manager, tray, font, language, accent, installation, download, memory limit, host names) and `shells()`.
  Callers write `filemar_platform::current().icons().thumbnail(..)`.
- UI-thread functions get their own trait `WindowChrome` (file drag, native menu, window border, maximize,
  window drag, virtual files, preview host), reached only through `filemar_platform::ui_thread()`, which checks in
  debug builds that it is always called on the same thread (the first caller's, GPUI's UI thread). `Platform` no
  longer offers them, so worker code reaching them is visible at the call.
- Optional features as `Option<&dyn Area>` instead of a `Capabilities` flag plus `Unsupported` defaults:
  `volumes()` (mount, unmount, mountable volumes; Linux), `WindowChrome::native_menu()` and `preview_host()`
  (Windows), `launcher().elevation()` (run as administrator; Windows), and `network().free_drive_letters()`
  returning `Option<Vec<char>>` (one method, so no trait). Their flags leave `Capabilities`; what stays there are
  facts, not features: `trash_name`, `open_with_dialog`, `shell_links`, `system_border`, `system_caption`,
  `slash_share_lists`.
- One `LaunchRequest { program: OsString, args: Vec<OsString>, dir: Option<LocalPath>, run_as: RunAs }` with
  `RunAs::{Normal, Admin, Unelevated}` for `launch`, `run_elevated`, `run_as_user` and the restart:
  `launcher().launch(&request) -> io::Result<Started>` (`Started::Declined` when the user refused elevation) and
  `capture(&request) -> io::Result<Vec<u8>>` for `run_capture`. Each platform dispatches to the code it has today,
  so what starts and how stays the same. `open`, `open_with`, `run_as_admin` of a file (the system's verb on a
  document), `open_terminal` and `hand_off_command_line` stay their own functions: they do not start a given
  program.
- `apps_for` takes `AppsFor::{Local(&LocalPath), Named(&OsStr)}`: a local file may be sniffed, a server file is
  known by its name only.
- Steps, one commit each: (1) the area traits with accessors, callers moved; (2) `WindowChrome` and
  `ui_thread()`; (3) optional features out of `Capabilities`; (4) `LaunchRequest`; (5) `apps_for`.
- Risks: wide but mechanical; Windows code is only cross-checked (clippy), never run here: its forwarding stays
  one-to-one. No behavior change intended.

Status: done (2026-11-28), `b694aa5c` … `1eab8220`, tag `done-a6`; not yet tested by hand (Windows only
cross-checked).
- Step 1 `b694aa5c`: nine area traits in `src/areas/`, per OS implemented in `{linux,windows}/areas_files.rs` and
  `areas_programs.rs`; 92 calls moved. Step 2 `1eebf223`: `WindowChrome` (not `Send`/`Sync`, so its object cannot
  go into a worker closure) and `ui_thread()`. Deviation: `has_preview_handler` is called by the preview loader on
  a worker, so it is not a UI-thread function; it became `Platform::previews()` in step 3.
- Step 3 `d09fb526`: `volumes()`, `previews()`, `WindowChrome::native_menu()` / `preview_host()`,
  `launcher().elevation()`, `network().free_drive_letters() -> Option<Vec<char>>`; six flags left `Capabilities`
  (`connect_server` was true everywhere and gated nothing). The preview object trait was renamed `NativePreview`
  (name clash with the new `PreviewHost`).
- Step 4 `6b53bdc8`: `LaunchRequest` / `RunAs` / `Started`, `launch` and `capture`; `run_elevated`, `run_as_user`
  and `run_capture` gone. The restart's elevated command line stays byte-identical on Windows (absolute program,
  two arguments without spaces, same folder); Windows reports a declined elevation as `Started::Declined`.
- Step 5 `1eab8220`: `apps_for(AppsFor::{Local, Named})`; Linux looks a name up by its globs only.
- Numbers (before = `a68036c3`, after = `1eab8220`):

  | Check | before | after |
  |---|---:|---:|
  | methods on `Platform` | 87 | 19 (8 services, 11 accessors) |
  | area traits | 0 (+ `DirReader`, `Files`, `Attributes`, `TagStore`) | 15 (largest: `System` 15, `Launcher` 14) |
  | `Capabilities` flags | 12 | 6 (facts only) |
  | program-start entry points | 9 | `launch`, `capture` + 5 that do not start a given program |
  | `Unsupported` default bodies in the trait | 6 | 0 |

### A7 – Two transfer engines and three file system abstractions

Finding:
- `file_ops::transfer` / `transfer_copy` and `remote::transfer` implement the same rules separately
  (`remote/transfer.rs:1–6`: "with the rules of the local engine where they apply").
- Two free-name generators: `unique_name` for OS strings and `free_name` for `&str` (`naming.rs:35`, `:58`).
- The suffix `" - Copy"` is a literal three times (`file_ops/transfer.rs:133, 150`, `remote/transfer.rs:175`) and not
  translated (Explorer uses the localized "- Kopie").
- `DirReader::read_dir_until` takes `&Path`, gives `&OsStr` names and `stop: &(dyn Fn() -> bool + Sync)`;
  `RemoteFs::list` (`remote/mod.rs:56`) takes `&str`, gives `&str` names and `stop: &dyn Fn() -> bool`.

Suggestion:
- One `trait Vfs { list, stat, open_read, create, make_dir, rename, remove_file, remove_dir }` with a local
  implementation (on top of `DirReader` and `Files`) and the remote one, and one transfer engine on it. Local-only
  extras (file identity, `CopyFileEx`, trash, undo) become optional capabilities of the local implementation.
- At least: one generic free-name function over `OsStr` with an `exists` callback, and the suffix as an i18n id.

Design (2026-11-28; tag `pre-a7` before it):
- `vfs` module in core: `trait Vfs` (`list` with a visitor and `&Control`, `stat` without following links,
  `open_read`, `create` (a new file, `VfsWriter` with `finish` / `abort`; dropped without `finish` it removes the
  partial file), `make_dir`, `rename` (to a missing name; `CrossesDevices` means copy + delete), `replace`,
  `remove(path, kind)`, `set_modified`, and path arithmetic `join` / `parent` / `same_path` / `is_under`, so
  server paths keep `/` and local ones `PathCase`). Paths stay `&Path` in filemar's own text form (local byte-exact,
  a server path as `sftp://user@host:port/…`), the form operations, outcomes, conflicts and undo already carry.
  `Entry` holds the local `std::fs::Metadata` (what `Files` takes, so no second stat) or a server `ItemMeta`.
- `LocalFs { files: Arc<dyn Files>, case }`: each method is the std call used today; its fast paths are its
  `Files` (identity, `copy_file` with tick and cancel, links, folder metadata, unlock), reached through
  `Vfs::local() -> Option<&LocalFs>`. Deviation from "optional capabilities": a concrete `LocalFs` rather than a
  `dyn` trait, as there is one local implementation whose capabilities already are a trait object.
  `RemoteVfs` wraps `RemoteFs` (replacing `remote::Endpoint`) and remembers each folder's listing once per
  operation, so a server folder is still listed once (count, then walk). A resolver picks each side's `Vfs`.
- One engine, `file_ops/engine/`: the local engine's rules on a `Pair { src, dst }` of file systems. When both
  sides are this computer the calls are today's, word for word (same `Files::copy_file` arguments, same folder
  order), so copy speed stays. Across file systems it streams in 256 KiB chunks. Rename first only on the same file
  system; identity checks (same file, into itself through links) only locally, otherwise by text. Trash and the
  undo entry stay local-only.
- One `free_name(name: &OsStr, is_dir, mark: Option<CopyMark>, exists)`; the copy mark from the new id
  `ops.copy_name` (en "{} - Copy", de "{} - Kopie"), split at `{}` without allocating; keep-both "(2)" stays
  unlocalized; `has_copy_mark` also knows the current language's mark.
- Q14 (the A3 row "item paths of operations"): `ItemPath { Local(LocalPath), Remote(RemotePath) }` in `OpRequest`;
  `involves_server`, the job card's local paths, into-itself, the conflict card's content compare and the inline
  rename ask the typed path or the place instead of the text.
- Steps, each keeping copy, move, delete, rename and undo working: (1) `vfs` unused; (2) free name and the
  localized mark; (3) engine added unused, `OpContext.hub`; (4) server operations switch, `remote/transfer.rs` and
  `endpoint.rs` go; (5) local copy switches; (6) local move and undo's `move_as`, old engine files go; (7) delete;
  (8) leftovers (one path in `run`, counting for the job queue and compress on the engine); (9–10) Q14.
- Behavior that changes for server places, because they now follow the local engine's rules (A7's purpose; to
  be confirmed in testing, each can be reverted): a move within one server merges folders and asks about conflicts
  instead of failing with "target exists"; a server root as a source is refused like a local root; uploading a
  pipe, socket or device is reported instead of blocking; deleting on a server counts items with a scanning phase;
  temporary names end in `.tmp` instead of `.part`. A German UI copies in place as "- Kopie".
- Risks: the largest change of the review. Checked per commit with clippy, the Windows cross check of the platform
  crate (it compiles core for Windows) and by reading the switched path against the old one; copy speed only on
  the user's Linux hardware.

Status: done (2026-11-28), `cf1beb9c` … `6abfb36c`, tag `done-a7` (base `pre-a7`); not yet tested by hand, copy
speed not measured.
- Step 1 `cf1beb9c` `vfs` (`Vfs`, `Entry`, `VfsWriter`, `LocalFs`, resolver, `RemoteVfs`); step 2 `6d02667c` one
  `free_name` with `CopyMark` and `ops.copy_name`; step 3 `dade70e0` the engine unused, `OpContext.hub`; step 4
  `6535c732` server operations on the engine, `remote/transfer.rs` and `endpoint.rs` gone.
- Bug fixed first `331dfe80`: the old local engine compared folders by a lossy string key, so two folders whose
  names differ only in bytes that are not valid Unicode counted as one. Reproduce (Linux): `mkdir $'/t/\xff'
  $'/t/\xfe'`, a file `$'/t/\xff/f'`, move it into `$'/t/\xfe'` – nothing happened, no error; a copy made `f - Copy`.
- Step 5 `087f8e11` local copy, step 6 `529ad9bb` local move and undo's `move_as` (old engine files gone), step 7
  `c5fcbbe7` delete (`Vfs::list_paths`: the delete stack keeps a path per pending item as before, not a
  `Metadata`), step 8 `98332587` one path in `file_ops::run`, counting for the job queue and compress on the
  engine. The engine's local branch was compared line by line with the old one, and a throwaway harness on the real
  Linux `Files` (tmpfs and disk) gave identical outcomes, trees and undo results for copy, replace, keep both,
  skip, copy in place, into itself, moves on one and across volumes with merges and their undo, deletes, and the job
  queue's count limits.
- Bug fixed before step 9 `9aa90614`: `LocalPath::of` took a server root (`sftp://host/`, whose std parent
  `sftp:` reads as a local folder) or a bad server address for a local path. Reproduce: a shell tab whose saved
  folder is `sftp://host/` (session file) started in the relative folder `sftp:/host`; with step 9 a paste into a
  server root would have gone to that local folder.
- Step 9 `a55fd1b3`: `place::ItemPath` in `OpRequest`; every operation is parsed once at `ops::start_transfer`
  (paste, drop, shelf, list transfers, trash, delete, the upload of an edited server file); a path neither local nor
  on a server is refused with `common.not_on_this_computer`. Parsed with the place rules that treat every real
  folder as real (`ItemRules`), so an item below a folder named like an archive that no reader has seen yet still
  works (archive items are extracted before an operation gets them). Step 10 `6abfb36c`: `Conflict.local`, the
  inline rename by the list's place, server files opened by their place kind.
- Server behavior that now follows the local rules (see the design; to be confirmed in testing) and further
  differences found on the way: a move across file systems that failed for some item removes nothing of that source
  (the local rule) and records the move only when the source is gone; removal errors after such a move come as one
  "copied, but source not deleted" error; a file onto a server folder of its name is an error without a question;
  a download onto a read-only local file replaces it; a request mixing local and server sources copies the local
  ones with the platform's fast path. Kept: folders merge into a server's link to a folder; folder times are not
  set on servers.
- Noted, not changed: skipping a conflict books a link's length as copied bytes while the count gives links none,
  so the progress can pass its total (it is clamped).
- Numbers (before = `pre-a7`, after = `6abfb36c`):

  | Check | before | after |
  |---|---:|---:|
  | transfer engines | 2 (`file_ops::transfer`, `remote::transfer`) | 1 (`file_ops/engine/`) |
  | file system abstractions for operations | 3 (`DirReader` + `Files`, `RemoteFs`, `Endpoint`) | `Vfs` (on `Files` and `RemoteFs`; `DirReader` stays for listings) |
  | free-name functions | 2 | 1 (`unique_name` a wrapper) |
  | `" - Copy"` literals | 4 | 0 (`ops.copy_name`) |
  | `is_remote(` on a path's text, app / core | 20 / 6 | 15 / 1 (the parser) |
  | … in `ops/`, `file_ops/`, `remote_files.rs` | 4 / 4 / 1 | 0 / 0 / 0 |
  | lines in `file_ops/`, `remote/`, `vfs/` | 2,641 | 3,027 (the engine handles both sides) |

### A8 – Path comparison goes through lossy strings

Finding:
- `PathCase::os_eq` (`paths.rs:34`) handles names that are not valid Unicode correctly, but seven places compare
  whole paths as `case.eq(&a.to_string_lossy(), &b.to_string_lossy())`: `list/nav.rs:72, 96`, `app/compare.rs:240`,
  `app/sidebar.rs:71`, `app/outside.rs:25`, `list/prefetch.rs:63`, `list/library/mod.rs:201`.
- `PathCase::path_key` and `is_under` (`paths.rs:42–52`) are lossy too: two different non-UTF-8 paths can compare
  equal.
- `History` keeps `String`s (`history.rs:14–19`); `Root::history_jump` (`app/navigation.rs:54–63`) turns the lossy
  string back into a `PathBuf`. On Linux, Back / Forward into a folder whose name is not valid UTF-8 goes to a path
  that does not exist.
- Each comparison allocates two strings.

Suggestion: `PathCase::same_path(&Path, &Path)` and `is_under` that compare component by component with `os_eq`;
`History` with `PathBuf` (serialized as bytes where JSON needs it).

Status: done (2026-11-27), `40e9ee62`: `PathCase::same_path` and a component-wise `is_under`, the seven lossy
comparisons replaced; `History` keeps `VecDeque<PathBuf>` (saved as strings in `session.json`, lossy for names that
are not valid Unicode, like the tab's own path). `path_key` stays lossy (map keys).

### A9 – Several ways for background work, global state, platform access and keys

Finding:
- Background work: `std::thread::Builder` + `oneshot` + `cx.spawn` written out inline (28 oneshot channels; the
  helper `on_worker`, `app/external.rs:22`, is used 8 times); `FileList`'s shared `Async` channel with a wake pump
  (`list/mod.rs:257`); `background_executor().spawn` for blocking calls (`theme/mod.rs:37`, `shelf/mod.rs:182`);
  progress by timer polling (`ops/mod.rs:114`). 52 spawns ignore a failed thread start (`let _ =`); harmless today
  because the dropped sender ends the waiting task, but nowhere stated.
- Global state: GPUI globals (`Shared`, `Operations`, `Icons`) and seven process-wide `static Mutex`es
  (`commands/keymap.rs:43`, `sync/mod.rs:37`, `compared.rs:23`, `archive.rs:14`, `remote_files.rs:107`,
  `list/prefetch.rs:21`, `update/check.rs:18`).
- Platform access: `Shared::get(cx).platform` (75), a cached `self.platform` field (56),
  `filemar_platform::current()` (10). `current()` is a `&'static dyn`, so the other two add nothing.
- Keys: raw key strings are matched at 56 places in 40 files (`list/keys.rs:72` `"up"`, `"pageup"`, …), beside the
  typed `commands::key::Key` used by `app/keyboard.rs`.

Suggestion: pick one way each and write it into `CLAUDE.md` – e.g. `spawn_worker(name, f) -> Task<T>` for one-off
work, the pump for streams; GPUI globals for shared state; `filemar_platform::current()`; `Key` for every key match.

Design (2026-11-28), one convention each, written into `CLAUDE.md` when done:
- Background work: a module `worker.rs` in the app crate. `worker::run(cx, name, work, done)` runs `work` on a new
  named thread and hands its result to `done(&mut E, T, &mut Context<E>)` on the UI thread while the entity lives;
  `run_in` the same with the `Window`; `run_app` for code without an entity; `worker::spawn(name, job)` for a
  thread without a result (the dialogs' message channels; it replaces `dialogs::spawn_worker`). A thread that cannot
  start is told once (notice + log) and `done` never runs: the 52 silent `let _ =` spawns say nothing today, and
  the dropped sender only ends the waiting task. All inline `thread + oneshot + cx.spawn` sites (28) and
  `external::on_worker` (kept as a thin wrapper that shows the error text) go through it; the two
  `background_executor().spawn` with blocking calls (theme, shelf) too, so blocking work never occupies GPUI's
  shared executor. Streams keep `FileList`'s `Async` pump; the operations' progress timer stays (it paces the UI,
  it is not background work).
- Shared state: GPUI globals. Of the seven `static` locks only `commands/keymap.rs` is used by the UI thread
  alone; it becomes a `Keymap` global and its functions take `&App`. The others stay, each because a worker
  thread or code before the app exists must reach it: `compared.rs` (the list loader reads compare results),
  `archive.rs` (folder readers record real folders named like archives), `remote_files.rs` (the watcher thread),
  `sync/mod.rs` (the rsync finder thread), `list/prefetch.rs` (started in `main` before GPUI runs),
  `update/check.rs` (the source probe threads). Each gets a comment saying so.
- Platform access: `filemar_platform::current()` only. `Shared::platform` (132 reads) and the per-entity fields
  (`ListCore::platform` and the dialogs', operations', preview's, updater's, icon worker's) go; functions that only
  passed the field on lose the parameter. Core and the platform crate keep their parameters (core has no platform
  access of its own; it is handed what it needs).
- Keys: `Key::of(&Keystroke) -> Option<Key>` and matches on `Key` variants instead of GPUI's key strings (about
  230 places in 40 files); every name used already has a variant, so `Key::ALL` (what shortcuts can be bound to)
  does not change.
- Risks: mechanical and wide; behavior stays (only the thread-start failure is now told). After each rename step
  the string literals of the changed files are compared, apart from the key names that became variants.

Status: done (2026-11-28), `85d3cf01` … `c2cabc22`, tag `done-a9`; conventions in `CLAUDE.md` (GPUI rules); not
yet tested by hand.
- Step 1 `85d3cf01`: `worker.rs`, 24 sites converted, `dialogs::spawn_worker` became `worker::spawn`; theme and
  shelf left the background executor (threads "accent", "shelf-check"). `3b325f13`: a thread that cannot start is
  told with a notice by every helper. Deviation: `done` gets `Option<T>` (not `T`): `None` is what a failed
  `rx.await` meant before, so the sites that reset state then (clipboard paste) keep doing it.
- Step 2: the kept statics say why `2a55f465`; `Keymap` global `3a453111` (`Shared::save_settings(cx)` applies the
  keymap, as the settings' global did before).
- Step 3 `2c6c2452`: `Shared::platform` and 8 per-struct fields gone, 49 parameters dropped.
- Step 4 `8637dbcb`: `Key::of`, 248 key names became variants; `c2cabc22`: the text field's
  `InputEvent::Key(&str)` became `Key(Key)`, `BackTab`, `Paste`.
- Numbers (before = `858fa2cb`, after = `c2cabc22`):

  | Check | before | after |
  |---|---:|---:|
  | inline `thread + oneshot + cx.spawn` sites | 28 | 4 (below) |
  | `background_executor().spawn` with blocking work | 2 | 0 |
  | process-wide `static` locks in the app crate | 7 | 6 (each says why) |
  | `Shared::get(cx).platform` and similar | 132 | 0 |
  | stored `platform` fields / parameters in the app crate | 9 / 49 | 0 / 0 |
  | raw key-string matches | ~230 | 6 (below) |

- Left on purpose: four oneshot uses are not one-off work: the folder picker's read returns a `Future` awaited
  inside other tasks; the compare keeps its `Task` to cancel it and ticks progress; the compare export starts after
  the save dialog inside its own task (going through the entity first would drop the write when the window closes
  meanwhile); drag and drop's sender is the platform's drag-ended callback. Key strings left: `"menu"` (the
  context-menu key) and the dead keys `"~"`, `"^"`, `"°"`, `"dead_circumflex"` have no `Key` (adding them would
  make them bindable), and the fps/platformer panels look up their user-set keys by name.

### A10 – The 600-line rule splits files, not responsibilities

Finding: `Root` is implemented in 73 `impl Root` files (22 fields, about 555 methods), `FileList` in 129 files. All of
them are submodules of the module that defines the type, so each sees every private field: there is no encapsulation
between, say, the platformer and the selection. The view modules touch `sel`, `listing`, `view` and
`load_generation` directly (e.g. `list/plat/`: `self.listing` 38 times, `self.view` 27, `self.sel` 23).

Suggestion: when a file is split for the limit, split out a type with its own interface where the code allows it
(A1 and A6 are the main candidates), so the limit also bounds coupling.

Design (2026-11-28), for `Root` (A1 already split `FileList`):
- `Root` holds its parts as fields (`fops`, `chrome`, `dialogs`, `previews`, `compare`, `find`, `split`, `shelf`,
  `side`, the menus). Behavior that reads and changes one part only moves into that part's own `impl`, in the
  part's module, taking the `cx: &mut Context<Root>` (or `&App`) it needs as a parameter: GPUI hands the context
  separately, so `self.compare.cancel(cx)` borrows one field and nothing else. The part's fields become private to
  its module, so the other `impl Root` files can only use its methods; that is the narrow interface. What
  coordinates several parts (a command that touches the list, the chrome and the operations) stays an `impl Root`
  method: the window glue.
- One part per commit, smallest first: split, side column, shelf, compare, find, previews, menus (menu bar, tool
  menu, palette), chrome, dialogs, file operations. A Root method that calls only one part's methods after the move
  may stay as a thin forward where commands or other modules call it by name; otherwise its callers call the part.
- `FileList`'s view command wrappers (`fps_show_automap`, `plat_pick_up_selection`, `fsn_prune`, … 31 methods in
  the views' `list_view.rs`, `across.rs`, `metro/board.rs`): `ListView` gets `fn command(&mut self, vcx, cmd: Cmd,
  cx) -> bool` (handled) and `fn command_state(&self, vcx, cmd: Cmd) -> Option<bool>` (enabled; `None` = not this
  view's command); `FileList::view_command(cmd, cx)` and `view_command_state(cmd)` call the active view through
  `with_view` / `read_view`, and `app/list_glue.rs` / `command_state.rs` send the views' commands there. Queries
  used for other things than commands (`plat_carries` for a drag, …) stay readers through `read_views`.
- Numbers to report: `impl Root` files and methods, fields of each part visible outside its module, `FileList`'s
  view wrappers.
- Risks: behavior stays; the parts' private fields will expose places where another module reached in, which then
  get a method (or stay glue).

Status: done (2026-11-28), `7721c2ae` … `e92f752a`, tag `done-a10`; not yet tested by hand.
- Step 1 `7721c2ae`: `ListView::command` / `command_state`, `FileList::view_command` / `view_command_state`; 35
  wrappers gone (`across.rs` deleted). Kept, as they are not commands: `is_plat` (Delete's target),
  `holds_pointer`, `in_birds_eye` (a check mark; `ListView` has no checked state), `fsn_found`, the folder-change
  notifications, `timeline_unit`, metro's board pointer handlers and the scape's readers.
- Parts with their own impl and private fields: `SplitUi` `5f16aa8d`, `SideColumn` `b3550a0a`, `ShelfUi`
  `6f28f011` (then a folder module `a5802b81`), `CompareState` `c1513bd5`, `FindUi` `f06d680c`, `Previews`
  `9f8c4424`, `MenuBarState` / `ToolMenu` (a struct now, holding the wheel) / `PaletteUi` `9897eeb3`, `Chrome`
  `1e31aeb2` (17 fields private), `Dialogs` `db230afa`, `FileOpsState` `187e139e` (no longer `pub(crate)` on
  `Root`, 15 fields private); `app/dialog.rs` split into host and entry points `e92f752a`.
- Where it stopped: `Chrome`'s `nav` (`crate::nav::NavBar`) and `sidebar` (`crate::sidebar::Sidebar`) keep public
  fields used about 70 times across the app; hiding them means changing those modules' design, not moving code.
  `Dialogs`' three remembered values are read by the entry points in the same module.
- Numbers (before = `d6b7d16f`, after = `e92f752a`):

  | Check | before | after |
  |---|---:|---:|
  | `fn` in `impl Root` blocks | 479 | 420 |
  | files with `impl Root` | 72 | 71 |
  | Root parts whose fields other app files can touch | 10 of 10 | 1 (`Chrome::nav`/`sidebar` sub-parts) |
  | `FileList` view command wrappers | 35 | 0 |

- What this does and does not do: the parts now have interfaces, but most of `Root`'s 420 methods are glue that
  coordinates tabs, lists and parts; they are still one type over 71 files. Taking that further means a
  different window structure (parts as their own GPUI entities), which A10's suggestion did not ask for.

## Minor items

- N1 – Unused `pub` functions (rustc does not report unused `pub` items of a workspace crate): `filter_indices`,
  `sorted_indices`, `insert_position` (`listing/`), `name_search` (`search/mod.rs:81`), `push_utf16`
  (`listing/mod.rs:224`), `start_copy_as` (`file_ops/mod.rs:140`), `save_png` (`image_util.rs:39`), `take_bell`,
  `mark_all_dirty` (`terminal/mod.rs`), `undo_forward` (`history.rs:63`), `reopen_window`, `find_tab_session`
  (`session.rs`), `heading_to` (`fps/walk.rs:90`), `object_of` (`plat/level.rs:172`), `Image::is_visible`
  (`types.rs:23`). Use `pub(crate)` where possible so the compiler finds such items. Done (2026-11-27) in `e0011fa0`,
  with `NameHit` and `History::undo_back`, which had no callers either; `pub(crate)` not yet.
- N2 – Commented-out code: `trace.rs:44–63`, `app/mod.rs:147–149`.
- N3 – `History::navigated` drops the oldest entry with `Vec::remove(0)` (`history.rs:38`); `VecDeque` fits. Done
  in `40e9ee62`.
- N4 – The fps and platformer label functions return `String` per frame (`t(..).to_owned()`,
  `plat/labels.rs:56–67`, `fps/labels.rs`); `Cow<'static, str>` avoids the copies. Few labels per frame, so not
  urgent.
- N5 – Clippy pedantic items worth taking: `f32::midpoint` (`plat/level.rs:109, 118, 133`), slices instead of owned
  vectors for parameters that are only read (`compare_files/mod.rs:160, 232`, `remote/transfer.rs:162`),
  `&self` instead of `&mut self` where nothing is changed (`remote/transfer.rs:306`).

Follow-ups (item 7 of the 2026-11-28 run), design:
- Splits below 400 lines, by responsibility and with the same string literals: `list/timeline/mod.rs` (551),
  `list/scape/mod.rs` (491), `list/scape/paint.rs` (451); `settings.rs` was split during A5.
- References the user sees, found again after a renumbering refresh (A2's follow-up): a `NamedRef` beside
  `ItemRef` that also keeps a 64-bit hash of the item's name (case folded like the listing's name index), and
  `ListCore::resolve_named(&mut NamedRef) -> Option<ItemIx>`: the `ItemRef` when it still resolves, else the item
  of that name in the new listing (looked up the way folder sizes are carried over a reload), re-stamped in place.
  Used by the landscape's chosen road, the platformer's walk goal, the timeline's and landscape's followed cursor
  and the first-person room's spots. Cost: 8 bytes per kept reference and one lookup per reference after a
  renumbering refresh; nothing on a frame where the stamp still matches. Two items of one name cannot exist in a
  folder, so a hit is the same item unless it was replaced by another of that name (then it is the new one, as
  Explorer keeps a selection by name).
- The search-hit icon and thumbnail key: `ItemAt`'s `Hash` hashes the folder's components and then the name, so
  `Below(root, dir, name)` (components of `root`, then of `dir`) and `In(root/dir, name)` give one key without
  building the path; the image is asked for once. The keys are in-memory only (no cache file changes).
- Status: done (2026-11-28), tag `done-followups`; not yet tested by hand.
  - Splits: `timeline/` `8b6013bf` (mod 269, frame 194, zoom 109), `scape/mod.rs` `0eeccf6f` (217, scene 181,
    camera 122), `scape/paint.rs` `771de3d4` (288, `paint/labels.rs` 191); same literals.
  - `NamedRef` `d6222ce5`: reuses core's `NameIndex` (the one folder sizes use; new `lookup_hash`), names keyed
    exactly as that index keys them (not case folded, deviating from the design text, which assumed folding). The
    name lookup runs only within the same load (a refresh keeps the load, a search or another folder does not), so
    a search never finds a same-named hit elsewhere. All five references use it; the platformer's goal also moves
    to where the item now stands, and the first-person room is kept across a renumbering refresh with its spots
    re-mapped (so the player keeps the place). Noted: after F5 the list cursor goes to the first selected item, so
    a view following the cursor may now fly there.
  - Icon key `30c5015d`: components of the folder (and of a search hit's subfolder), then the name.
  - Noted, not a reachable bug: `NameIndex` keeps the first item of a 64-bit hash collision only, and its
    `lookup_hash` has no linear fallback (its `find` has one).

Small items, status (2026-11-28; these were small enough that each commit carries its own design in its message):
- N2 done `a4172f2d`: the commented-out startup measurement (`trace.rs`, `main.rs`, `Root::new`, `open_window`,
  the list's receiver) removed; `trace::first_frame` lost its unused window parameter.
- N4 done `08706675`: the platformer's sign texts, both views' folder names and the first-person door titles are
  `Cow`; a `String` is made only for formatted texts.
- N5 done `a6f03e61`: `f32::midpoint` in the platformer level; `split` and `finish` of the duplicate search and
  the server transfer's `top_level` take slices (the duplicate search copies one group fewer); `stream` takes
  `&self`. The other pedantic hits (scape midpoints, calendar, compress, revert) were not in the list; left.
- The i18n check warns about ids without a German text: `a1e9b72d`.
- Nameless tags and saved searches left out of an import are named by message ids: `0072e0cc`.
- N1 design: in the four library crates (`filemar-core`, `filemar-platform`, `filemar-remote`, `filemar-i18n`)
  every `pub` item (functions, methods, types, constants, fields, modules) that no other crate names becomes
  `pub(crate)` (or private where its own module is the only user). Found by a name search over the other crates
  (conservative: a name used elsewhere for anything stays `pub`), then confirmed by the compiler. Items the
  compiler then reports as dead are removed when nothing uses them, listed here. Re-exports (`pub use`) stay where
  another crate uses the path. The app crate is a binary, where `pub` is crate-wide already and rustc reports dead
  items; it is not changed.
- N1 done `52ed5907` (i18n, 4 items), `aa96d4bf` (remote, 5), `1504faf0` (platform, 134 and two re-exports),
  `f40f9dff` (core, 176 and 13 re-exports narrowed). Dead items the compiler then found, removed: core
  `StdDirReader`, `NoTrash`, `NoAttributes`, `PortableFiles`, `NoTags` (test stand-ins without tests),
  `PlaceKind::items_real`, `file_ops::copy_as`, `file_ops/new_item.rs` (`create_item`, `new_item_job`),
  `rename/many.rs` (`execute_many`, `rename_many_job`) and their three message ids; platform
  `Listener::set_nonblocking` (Linux). Windows-only helpers of the shared `image_util.rs` moved into
  `windows/gdi.rs`; `SystemTrash::new` takes the precise-time function as an `Option` (one constructor). Left
  `pub` although no other crate names them: types in public signatures (about 45). Limit: an item whose name
  another crate uses for something else stays `pub`.

Item 4 (small items) done, tag `done-small`; not yet tested by hand.

## Suggested order

1. A2 (`ItemIx`, `ItemRef`, one stamp type), then A3 (`Location`): most type safety for the effort, can be done step
   by step.
2. A4 and A5: one cancellation type; English texts translated; typed errors instead of `Result<_, String>`.
3. A1: `ScanJob<T>` first, then the `ListView` trait with enter/leave, the `ViewStates` container and the split into
   `ListCore` and views.
4. A6 and N1: split the `Platform` trait, remove dead code.
5. A8 and A9: small, mostly mechanical.
6. A7 (optional, largest): `Vfs` with one transfer engine.

## Appendix: metrics

| Metric | core | platform | app | list |
|---|---:|---:|---:|---:|
| Lines (all) | 24,261 | 12,812 | 15,730 | 31,268 |
| Comment lines | 13 % | 12 % | 8 % | 10 % |
| `std::thread` spawns | 3 | 19 | 16 | 29 |
| `.clone()` | 119 | 52 | 362 | 233 |
| `.unwrap()` | 0 | 7 | 0 | 0 |
| `.expect(` | 9 | 1 | 1 | 1 |
| `unsafe` | 3 | 328 | 0 | 0 |
| `Result<_, String>` | 11 | 5 | 0 | 1 |

- jscpd: 0.51 % duplicated lines, 36 clones (largest: `fps/panels.rs` ↔ `plat/panels.rs`, 23 lines;
  `calendar/scan.rs` ↔ `space/scan.rs`, 22 lines).
- Clippy pedantic + nursery: 2,389 warnings in core, platform and i18n, mostly `use_self` (693), `must_use` (549),
  doc style and numeric casts.
