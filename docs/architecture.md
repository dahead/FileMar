# filemar architecture

The target architecture of the whole workspace (filemar, filemar-core, filemar-platform, filemar-remote,
filemar-i18n), the rules that keep it, the check that enforces them and the migration plan. Every number in part A was
measured at commit `0d0e358e` (2026-11-28).

## Status

| Step | Area | State | Tag | Commits |
|---|---|---|---|---|
| Phase 1 | analysis, target, rules, plan (this document) | done 2026-11-28, approved with changes, amended after the review (below) | – | `566a7767`, `d288bdf4`, `c260cd7d` |
| M0 | architecture check, baseline, lints | done 2026-11-28 | `done-arch-check` | `ddfa962e` |
| M1 | core: cycles and leaf contexts | done 2026-11-28 | `done-arch-core-graph` | (a) `50ebe2aa`, (b) `de3d1785`, (c) `ecb9a11e`, (d) `692daadb`, (e) `66f6fdda`, (f) `343eac60`, (g) `296ac0ea`, `f34406f4`, (h) `bade45e6` |
| M2 | core: objects (Term, Engine, Scene, …), facades, `pub` | done 2026-11-28 | `done-arch-core` | (a) `14cfddf7`, (b) `487a0c03`, (c) `cc4af68a`, (d) `eb22947a`, `9097dcb9`, `51d27811`, `79164433`, (e) `cbf03bd1`, (f) `c81438cb`; fixes `ec83bf6a`, `9baa50fc`, `c06d0e03` |
| M3 | crate splits: i18n runtime, filemar-term, filemar-fs (with its ports), filemar-scenes; then ports, fs's contexts | done 2026-11-28 | `done-arch-crates` | before M3: `de4abacc`, `c294446a`, `168e2860`; (a) `c75b8729`; (b) `fda2f66b`, `980d7bed`, `4da90c23`; before (c): `9b56ff11`; (c) `8bfcea43`, `0423de26`; after (c): `f2903c2b`; (d) `5f1303c7`; (e) `9d24f22b`; (f) `84ff97c4` |
| M4 | platform and remote adapters | done 2026-11-28 | `done-arch-adapters` | (a) `9a9afe12`, (b) `7c7aca05`, (c) `31a62317`, (d) `6ce2e7d8` |
| M5 | app module cycles first, then app base: theme, anim, widgets, commands, shared, workers, `pub(crate)` | done 2026-11-28 | `done-arch-app-base` | (0a) `55b9b9a8`, (0b) `b94738e5`, (0c) `afc27aa0`, (0d) `672c28b0`, (0e) `19971134`; (a) `a387a7a0`; (b) in (0a); (c) `1cd85f2d`; (d) `ba197c53`; (e) `11be69c8` |
| M6 | app services and feature UIs (ops, icons, tabs, terminal, dialogs, prefs, …) | done 2026-11-28 | `done-arch-services` | (a) `2f779c64`, (b) `ba6f8c87`, (c) `48ad6c53`, (d) `acf0ad10`, (e) `499c4770`, (f) `7eb44013`, `7637c4ad`, (g) `dd968dc5`, `af2fc474`, `08b46f32`, `7feda893`, (h) `36038f52`, (i) `976c0e6b`, `6cdc86ff`, (j) `7f21d6b2`, (k) `8f9f8fc6`, `7c94f57c`, (l) `c4285ed0`, `e8591329`, (m) `f3a2c720`, `c63d5bd0`, (n) `db9dd0b2`, `123b3c89`, (o) `9767eded`, `91eaac9d`, `957b12da`, (p) `609d70dc`, `b7306483`, (q) `a3044045`, `f74a1ba4`, (r) `62f6acf0`, `9ff603b2`, (s) `e592eef8`, (s1) `1a5237ce`, (s2) `b334b246`, `9cd2d029`, (s3) `bbe0ab91`, (s4, s6) `8ae19108`, (s5) `486ac1c2` |
| M7 | the file list: timing harness, ListCore, FileList, the eight views | open | `done-arch-list` | notify mode proven (no commit of its own), (h0) `15a50908`, (a0) `55d27e60` (its timing accepted; the list's comparison identical), the pending press's fix `d36919f5`, (a) `70cf1066`, (b) `f78db882` (accepted: its total's watcher batch 100k did not come from (b), part E), (c) `359e037f`, (d) `c51390c1`, (e1) `d29fd247`, (e2) `7b43c87d` |
| M8 | the window: Root's parts, command routing | open | `done-arch-window` | – |
| M9 | final: this document, CLAUDE.md summary, test plan | open | `done-arch` | – |

Where to pick up: M7 (e3), the next part of `Annotations` (`PlaceItems`), to be designed. Since (e2) there are no
tests, no gate and no architecture check (decisions during M7e2): every substep is designed into this document, built
and committed. Each finished substep adds its commit here.

Decisions of the approval (2026-11-28):
- Crate splits: filemar-fs, filemar-scenes, filemar-term, and the translation runtime into filemar-i18n.
- A port belongs to the crate that calls it (the client owns the interface): the file system and server ports go
  into filemar-fs, the scene input port into filemar-scenes, into core only the ports core itself calls (B.1 lists
  each port with its callers). Ports only the app calls (`Icons`, `Clipboard`, `Previews`, `Volumes`, `Network`,
  `Places`, …) stay the platform crate's API: the app is the composition root and a binary, which no other crate can
  depend on.
- Window parts are plain structs with a context and a request queue, the command table's `owner` column and
  `CommandTarget`; one helper makes every call into a part (commands, keys, events, worker results by closure) and
  then runs the queued requests; every case where the order of effects changes is reported here. Parts that already
  render as their own cached view keep that. `Root` and `FileList` hold a few aggregates that route to their parts,
  so both stay within R6 without an exception.
- Saved records (`Settings` and the others) are plain data and keep public fields; `WindowChrome` stays in the
  platform crate.
- Lints: all four (plus `unreachable_pub`); not yet migrated modules get `#![allow(…, reason = "migrated in Mx")]`.
- M7 does not wait for manual measurements: a headless timing harness measures the list's hot paths and the views'
  table builds before and after each M7 substep; the numbers are recorded here; a regression over 5 % in any case
  stops the work and is reported.
- The app's module cycles are broken first, at the start of M5, before objects move out of `Root` and `FileList`.

Corrections of the review (2026-11-28), built into the parts below:
1. The scene preferences (`FpsSettings`, `PlatSettings`, `PlatKeys`, `FpsKeys`, `DateKind`, `TimeUnit`, `Remembered`)
   stay in filemar-scenes with their owner; core's `Settings`/`Session` embed them (core → scenes). No format change.
2. `Root` holds aggregates (`Workspace`, `Bars`, `SidePanes`, `Transfers`, `Navigator`, `Actions`, `DialogHost`,
   `WindowLink`) that route to their parts; `FileList` likewise (`Annotations`). Both within R6.
3. Ports with the crate that calls them, each listed with its callers (B.1).
4. No `Root::deliver(Owner, Msg)` and no central message enum: a worker's result goes by closure to the owning part,
   through the same helper that makes every part call and then runs the requests.
5. `FileList`'s parts by responsibility and invalidation, each owning its stamp: `ItemFacts`, `Marks`, `PlaceItems`,
   `VirtualItems`, `TagMasks`, `Summaries`, `FolderColors` instead of "Extras" and "Decorations"; `RenameEditor` is
   its own part.
6. `syn` is in `Cargo.lock` (2.0.119, through the proc-macro crates), so filemar-arch is built on `syn` instead of a
   hand-written lexer and parser; a tool-only dependency on a locked crate adds no crate.
7. The `.po` catalogs move into `crates/filemar-i18n/i18n/` (git mv, the tool's and scripts' paths updated once);
   the extractor and the tool commands stay in the binary target, so the runtime library every crate uses stays small.
8. Safety net without tests: the M7 timing harness (part E) and, for M2 (`Term`, `Engine`) and M7's risky substeps, a
   throwaway before/after comparison harness per substep (same inputs, identical outputs; not committed, the result
   noted in part E).
9. core's `places` context (favorites, history, recent folders) is renamed `navigation`, so it is not confused with
   fs's `Place`.

Decisions after M3c (2026-11-28):
- Unreadable stores: the session and the tag index get a notice card like the settings, naming the `.bad` copy; the
  machine cache stays in the trace log only (own commit `f2903c2b`, M3 notes in part E).
- fs's contexts: fs's modules are grouped into the contexts of B.2 (`path`, `listing`, `server`, `transfer`,
  `compare`, `search`, `usage`, …) as the last substep of M3 (M3f), after M3d and the ports step (M3e), before the
  `done-arch-crates` tag: one mechanical commit for the move and the import paths in every crate, with the
  string-literal comparison; the rules file gets fs's context layers.

Decisions after M5 (2026-11-28):
- `Key`, `Modifiers` and `KeyboardShortcut` with the shortcut notation's parsing move from `commands::key` into the
  L0 module `keys`, so the widgets depend on a value type below them instead of on the command registry; the
  `widgets→commands` edge goes (first commit of M6).
- The base modules' statics (`anim::SOFTWARE`, `theme::UI_FONT` and the other UI-thread render caches) are not
  turned into GPUI globals: they go on the allow list with their reason (UI-thread-only caches read in paint code
  that has no context). One written from another thread is reported instead: it needs another design.
- The platform's failure static, which also holds the log sink since M5e, gets a name and a doc comment that say both.
- M6: `TextInput` and `PopupMenu` each get a throwaway before/after comparison like `Term`'s: recorded sequences of
  key, mouse, IME and clipboard events must give identical text, selection, scroll and undo history (`TextInput`) and
  identical open, highlight and selection states (`PopupMenu`); not committed, the result in part E.
- M6 goes one service per commit, over as many sessions as needed; the status and "where to pick up" stay current.

Decisions after M6j (2026-11-28):
- `prefs` gets a throwaway before/after comparison like `TextInput`'s: every page driven by recorded events in GPUI's
  test context (switches, choices, sliders with their release, typed fields with their pause, reset buttons,
  shortcut recording, import and export through answered file dialogs), comparing the settings TOML and what the
  dialog shows after each step, with a sensitivity check; not committed, the result in part E.

Decisions after M6r (2026-11-28):
- The prefs comparison is run to the end (the code before M6k's code commit against it, with sensitivity checks).
  Harness sources are kept in the ignored `target/harness-src/`, since the scratch folder is lost with a reboot.
- Comparison harnesses get a notify mode: a frame is drawn only when GPUI marked the window dirty (a view was
  notified, the window refreshed), not every step, so a state change without `cx.notify()` leaves the old frame and
  shows up as a difference. Every comparison from now on runs in this mode (the list and each view in M7, the
  window's parts in M8), with a sensitivity check that drops one `cx.notify()`.
- Checks and harness runs are gated on their exit codes: run without pipes or with `set -o pipefail`, so a failing
  check cannot be hidden.

Decisions before M7 (2026-11-28):
- Side-effect audit of the prefs harness (M6k): from the settings pages, these calls reach outside the process: "Start
  with the system" (`System::set_autostart`, on Linux `$XDG_CONFIG_HOME/autostart/filemar.desktop`), "Open folders with
  filemar" (`System::set_default_file_manager`: `inode/directory` in `$XDG_CONFIG_HOME/mimeapps.list`, and a desktop
  entry in `$XDG_DATA_HOME/applications` when none is installed), "Open download page" (`Launcher::open_url`, `xdg-open`
  or `gio open`) and "Open settings folder" (`Launcher::open`); reading only: the two switches' states, folder programs,
  the system's bookmarks, accent colors (portal over D-Bus), fonts (`fc-match`), shells, rsync's version. Every run had
  HOME, `XDG_CONFIG_HOME`, `XDG_DATA_HOME` and `XDG_CACHE_HOME` in throwaway folders and its own settings folder, and
  never clicked "Open settings folder", so the 338 switch clicks of a run wrote only there; the real `mimeapps.list`
  (last written 2026-11-15, folders: `filemar.desktop;thunar.desktop`, `xdg-mime query default inode/directory` =
  `thunar.desktop` before and after), `~/.config/autostart` (no filemar entry),
  `~/.local/share/applications/filemar.desktop` (the installed one, 2026-11-27) and `~/.config/filemar` were unchanged;
  nothing to restore. From 20:47 to 22:11 the real `xdg-open` ran: the release page button opened browser windows
  (Firefox and Chromium, with throwaway profiles in the run's home: the real profile's history has no visit that day) on
  the desktop. From now on every harness and timing run goes through `scripts/sandbox.sh`: HOME, the XDG folders, TMPDIR
  and `FILEMAR_CONFIG_DIR` in a temp folder, no display, no D-Bus, logging stubs for every opener, browser, terminal,
  elevation, desktop database and network tool filemar starts, and a guard that fails when the real associations,
  autostart, desktop entries, bookmarks or settings changed.
- The gate before every commit is the committed `scripts/gate.sh`: every check, then the commit and the push to both
  remotes, only when all passed.
- M7 starts by proving the notify mode: a comparison against a variant without one `cx.notify()` must differ in the
  notify mode (result in the comparison table of part E).
- M7 follow-up: `compared::REGISTRY` and `remote_files`' `COPIES` stayed statics because the list had no context to
  reach a GPUI global (M6s4, M6s5); once the list's parts have their context in M7, both are revisited (substep (r)).

Decisions after M7a0 (2026-11-29):
- (a0) is accepted as it is (its two cases above 5 % came from the timing tool's new cases and code layout).
- A change to the timing tool gets its own commit before a substep, never inside one.
- A case under 0.1 ms is reported but does not stop the work (`compare --floor`, default 0.1 ms, the before side's
  median).
- Small regressions must not add up: after every substep the timing is also run against the start of M7 (h0's
  libraries with the same tool source, `compare --total`); the work stops when a case is more than 10 % slower in
  total, or a case of the performance targets (first rows: listing build and shown order; the sorts; the filter
  keystroke; the watcher batch) more than 5 %. Both numbers, against the substep before and against h0, are recorded
  with the M7 timing table.
- The notify mode has a known gap: a missing `cx.notify()` after a click on an element with hover or pressed styles
  cannot show, because GPUI redraws the window then anyway.
- The watcher batch (12.1 ms at 100k items against the 5 ms target, already at h0, `listing::apply_changes`) is not
  part of the migration: its own item after M7.
- "Open folders with filemar" (xdg-mime reports Thunar although `mimeapps.list` lists filemar first) is checked and
  recorded as a bug with the findings; its fix is its own commit after the user's OK.

Decisions after M7b (2026-11-29):
- (b) is accepted: the watcher batch 100k in its total against h0 (+23.5 %) cannot come from (b) (byte-identical
  timing binaries; it was +22.1 % at (a0) already).
- For the rest of M7 the watcher batch is out of the stop rule against h0: its number is still measured and recorded
  with each substep's total, but it does not stop the work; it is its own item after M7. The stop rule of the paired
  comparison against the substep before (5 %) still covers it.

Decisions during M7e2 (2026-11-29):
- When the paired comparison's two timing binaries are byte for byte the same (a substep that changes only the app),
  its cases above 5 % are noise of the same program: they are recorded, not measured again alone. That timing says
  nothing about the substep itself; the app's own hot paths (painting the rows, rebuilding the shown order) are not
  measured by the timing harness.
- From (e2) on no tests are run any more: no comparison harness, no timing harness, no sensitivity variants (the
  user, 2026-11-29: the testing took most of the time). Each substep is designed, built and committed through the
  gate (`scripts/gate.sh`: clippy, rustfmt, the i18n and architecture checks, a build); the test plan's items stay
  for the user's manual tests.
- After (e2) the gate (`scripts/gate.sh`) and the architecture check (`crates/filemar-arch` with its rules and
  baseline) were deleted (the user, 2026-11-29): nothing runs before a commit any more. The rules of part C stay the
  target of the migration, but no tool enforces or counts them; what this document says about the check, the
  baseline and the gate below records how the steps up to (e2) were done.

## Principles (normative)

1. Dependency direction: the app depends on core; platform and remote implement ports (traits) that the calling library
   crate defines (fs, scenes, core); i18n is at the bottom. No cycles between modules; a module uses only modules below
   it or its own children. The allowed edges are written down (part C, rule R1).
2. The module is the unit of encapsulation, the crate the strongest one. A type's fields are private. Its inherent
   impl lives in the module that defines it: no inherent `impl T` in other files (trait impls are exempt). A type
   that grows too large gives part of its state to a new type; it is never split into impl blocks.
3. One responsibility per type: at most 12 fields and 30 inherent methods per type, at most 600 lines per file (aim
   400). Going over means extracting a type, not a file. Exceptions are listed with a reason.
4. Composition and delegation: an owner holds its parts and delegates to them. A part never reaches into a sibling or
   into its owner's fields, and there are no chains like `a.b.c.x` across objects. Work across parts goes through the
   owner's interface, a request object or an event.
5. Interfaces: `pub(crate)` by default; `pub` only for a crate's API, exported from its root. No `pub` fields on types
   with invariants (plain data records may have them). Traits where there are several implementations or a port to
   the outside (OS, network, file system); enums for closed sets, matched only by their owner or through methods on
   the enum.
6. State and threads: the UI thread owns UI state; workers get owned or immutable inputs and send messages back;
   shared mutable state only through `Control`, channels and GPUI globals. No new statics.
7. One mechanism per concern: background work, errors, cancellation, commands and keys, settings access, logging,
   i18n.
8. Domain and presentation are separate: core holds domain logic and models without UI types; the scene models of the
   special views are separated from the file-system domain (decided in B.1: by crate).
9. filemar-core is split into crates along its contexts where that makes APIs explicit or builds faster, each split
   justified (decided in B.1).

---

## A. Current state (measured)

### A.0 How it was measured

A scratch tool (not in the repository) parsed every `.rs` file of `crates/` with `syn` and wrote facts (types,
fields, impl blocks, methods with receivers, field accesses, struct literals, `use` and `crate::`/`super::` paths,
statics); a script aggregated them. Limits: both sides of a `cfg` are counted; macros are not expanded; a type is
resolved by its name (the nearest definition in an enclosing module, else the only one in the crate; ambiguous names
are skipped); a field use away from `self` is counted only when exactly one type has a field of that name, so the
"uses outside" columns are lower bounds.

Terms used below:
- *Spread*: inherent `impl T` blocks in files other than the one that defines `T`.
- *Private uses outside*: `self.f` with `f` a private field of `T`, inside an `impl T` in another file. That is legal
  Rust (the file is a child module of `T`'s module), and it is exactly the missing encapsulation.
- *Open object*: a struct with a non-private field and at least one inherent `&mut self` method (it keeps state that
  others can also change behind its back).

### A.1 Per crate

| crate | files | lines | files > 400 | files > 600 | types | types with spread | spread impls | private uses outside | types > 30 methods | structs > 12 fields | statics |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| app (`filemar`) | 439 | 85,403 | 22 | 0 | 547 | 25 | 233 | 3,414 | 17 | 34 | 42 |
| core | 169 | 25,453 | 2 | 0 | 374 | 8 | 15 | 78 | 1 | 7 | 10 |
| platform | 113 | 12,965 | 1 | 0 | 109 | 0 | 0 | 0 | 0 | 0 | 24 |
| remote | 8 | 1,217 | 0 | 0 | 16 | 0 | 0 | 0 | 0 | 0 | 2 |
| i18n (lib + tool) | 6 | 1,202 | 0 | 0 | 13 | 0 | 0 | 0 | 0 | 0 | 0 |

Further counts:
- Open objects: app 45, core 25, i18n 1. Structs with both private and non-private fields: app 70, core 16.
- Objects (private fields, inherent methods) defined in a file that also declares child modules, so every child sees
  their fields: app 35 (`Root`, `FileList`, all eight view states, `Tabs`, `Tab`, `Operations`, `Icons`,
  `SettingsDialog`, `Preview`, `PopupMenu`, …), core 15 (`Engine`, `Listing`, `FileItem`, `Place`, `Term`,
  `UndoStack`, …).
- Field chains of depth ≥ 2 (`a.b.c`): app 496, core 16, platform 2.
- `pub` in the app crate (a binary, so `pub` means crate-wide anyway): 1,562 items and 994 methods `pub`, 16 items and
  4 methods `pub(crate)`.
- Library crates' `pub` items whose names no dependent crate uses: core 47 of 645 top-level items, platform 17 of 199,
  remote 2 of 13, i18n 1 of 26. core has 115 `pub mod`s, so its whole tree is its API.
- Settings access: 62 `update_global::<Shared, _>` write sites, 177 `Shared::get(cx).settings` reads, in 135 files.
- Background threads: `worker::run/run_in/run_app/spawn` at 47 places, but direct `std::thread::spawn/Builder` in
  35 app files (13 in `list/`), plus 12 in the platform adapters and the core pools.
- Logging: 23 `eprintln!` beside the `trace` module.

### A.2 Types by spread and size (top 30)

| crate | module | type | fields | inherent fns | trait fns | files with inherent impl | private uses outside (files) |
|---|---|---|---:|---:|---:|---:|---:|
| app | `app` | `Root` | 21 | 432 | 1 | 74 | 310 (55) |
| app | `list` | `FileList` | 49 | 339 | 2 | 48 | 1,133 (43) |
| app | `list::plat` | `Plat` | 49 | 134 | 11 | 18 | 304 (17) |
| app | `list::scape` | `Scape` | 37 | 125 | 10 | 20 | 352 (19) |
| app | `list::timeline` | `Timeline` | 37 | 88 | 11 | 16 | 331 (14) |
| app | `list::fps` | `Fps` | 35 | 101 | 11 | 11 | 217 (10) |
| app | `list::metro` | `Metro` | 32 | 89 | 14 | 10 | 209 (10) |
| app | `list::space` | `Space` | 32 | 70 | 11 | 9 | 196 (8) |
| app | `list::calendar` | `Calendar` | 32 | 54 | 8 | 7 | 185 (6) |
| app | `list::library` | `Library` | 24 | 68 | 9 | 6 | 112 (5) |
| app | `tabs` | `Tabs` | 8 (7 pub) | 64 | 0 | 6 | 0 |
| app | `list::core` | `ListCore` | 27 (24 open) | 42 | 0 | 3 | 0 |
| core | `settings` | `Settings` | 68 (all pub) | 14 | 1 | 3 | 0 |
| app | `prefs` | `SettingsDialog` | 33 | 16 | 2 | 3 | 31 (2) |
| core | `terminal` | `Term` | 20 (16 pub) | 51 | 9 | 3 | 0 |
| app | `ops` | `Operations` | 13 (6 pub) | 53 | 0 | 4 | 12 (2) |
| core | `scape::scene` | `Scene` | 7 (all pub) | 23 | 0 | 6 | 0 |
| core | `file_ops::engine` | `Engine` | 11 | 29 | 0 | 3 | 78 (2) |
| app | `widgets::text_input` | `TextInput` | 17 (15 open) | 44 | 10 | 2 | 0 |
| app | `app::chrome` | `Chrome` | 20 | 35 | 0 | 1 | 0 |
| app | `list::list_info` | `ListInfo` | 19 | 37 | 0 | 1 | 0 |
| app | `terminal` | `TermSession` | 13 | 33 | 10 | 2 | 0 |
| app | `app::file_ops` | `FileOpsState` | 16 | 30 | 0 | 1 | 0 |
| app | `ops::task` | `Task` | 29 (23 open) | 21 | 0 | 1 | 0 |
| app | `icons` | `Icons` | 16 | 23 | 0 | 1 | 0 |
| app | `dialogs::properties` | `Properties` | 14 | 19 | 3 | 3 | 2 (1) |
| app | `dialogs::saved_search` | `SavedSearchDialog` | 22 (all pub) | 12 | 2 | 2 | 0 |
| app | `prefs::rows` | `Rows` | 13 | 20 | 0 | 1 | 0 |
| app | `tabs::bar` | `BarState` | 21 (17 pub) | 2 | 0 | 1 | 0 |
| app | `shared` | `Shared` | 17 (14 pub) | 9 | 0 | 1 | 0 |

Spread types in core: `Scene` (5 foreign files), `Settings`, `Term`, `Engine` (2 each), `Room`, `Row`,
`ArchiveIndex`, `CursorShape` (1 each).

How `Root`'s 432 methods use its 21 fields, by file (the field sets show the natural parts): `tabs` is used in 40
files, `chrome` in 28, `id` in 18, `fops` in 13, `menu` in 11, `shelf` 7, `find` 5, `previews`, `dialogs`, `menu_bar`,
`font`, `split`, `palette` 4 each. 9 files with `impl Root` use no field at all (`tagging.rs`, `compare_result_bar.rs`,
`folder_open_with.rs`, `menu_extras.rs`, …): they are functions of other parts that only need the window's context.

`FileList`'s 49 fields: `core` is used in 44 of its 48 files, `search` 14, `order`/`rename`/`views` 9, `reselect` 8,
`message`/`loader`/`find`/`error` 6; 30 fields are used in one or two files only (the parts that want out:
`sized`, `media`, `groups`/`type_groups`/`group_rows`/`grouped`, `cache`/`unloaded`/`shown_at`, `compared`, `tags`,
`labels`, `trash`, `tagged`, `unreachable`, `cut`, `summaries`, `type_ahead`, `file_drag`/`drop_folder`, …).
`nav.rs` touches 18 fields, `receive.rs` 16, `budget.rs` 11, `stamp.rs` 12: loading, reloading and the folder cache
are one responsibility spread over four files.

The eight view states share one shape: a scan slot (`scan`, `tree`, `refreshes`, `stale`), a camera with a glide, a
pick set (`picked`, `cursor`, `anchor`), hover and tooltip (`hovered`, `tip`), a layout (`area`, `scroll`, `hits`),
drag and drop (`drop`, `press`), live updates (`live`), plus the view's own model.

### A.3 Non-private fields used across modules

Attributed uses (unique field names only) outside the defining module's subtree: 3,436 on 200 types; another
~10,000 field uses could not be attributed (the name is a field of several types). Top:

| crate | type | open fields / fields | uses outside | files |
|---|---|---:|---:|---:|
| app | `ListCore` | 24 / 27 | 349 | 85 |
| app | `Shared` | 14 / 17 | 332 | 150 |
| core | `Settings` | 68 / 68 | 287 | 82 |
| app | `theme::Palette` (record) | 12 / 12 | 279 | 87 |
| core | `timeline::Skyline` | 11 / 13 | 96 | 39 |
| app | `ViewStates` | 9 / 9 | 96 | 21 |
| app | `KeyboardShortcut` (record) | 2 / 2 | 76 | 35 |
| core | `scape::Group` (record) | 6 / 6 | 71 | 19 |
| app | `Chrome` (`nav`, `sidebar`, …) | 3 / 20 | 70 | 14 |
| app | `sidebar::Row` (record) | 14 / 14 | 69 | 10 |
| app | `Tab` | 12 / 13 | 52 | 15 |
| app | `ops::Task` | 23 / 29 | 50 | 7 |
| app | `ScrollState` | 4 / 8 | 50 | 23 |

Records (palette, shortcut, scene groups, sidebar rows) are fine by principle 5; `ListCore`, `Shared`, `ViewStates`,
`Chrome`, `Tab`, `Task`, `ScrollState`, `Skyline` keep invariants and are not.

### A.4 Statics (78)

- app 42: `allocator` (the global allocator, a thread_local frame clock), `anim` (`START`, `SOFTWARE`, `PROBED`, a
  thread_local of delayed frames), `archive::REAL_FOLDERS`, `commands` (`INDEX`, `UNAVAILABLE`, `TRASH_NAME`,
  `MISSING`, the tables `COMMANDS`, `ALIASES`), `compared::REGISTRY`, `drop` (thread_local), `list/compare_view::RUNS`,
  `list/fps/art::ART`, `list/plat/art::ART`, `list/plat/sprites::SPRITES`, `list/prefetch::PREFETCHED`,
  `list/text` (thread_local name cache), `notice::SENDER`, `ops/progress` (`EPOCH`, thread_local), `remote_files`
  (`ORPHANS`, `WATCHED`, `POLLER`), `runner/exit::INSTALLING`, `sync` (`STATE`, `VERSION`, `DONE`), `tabs::NEXT_ID`,
  `tag_index::WORKERS`, `terminal::NEXT_ID`, `theme` (`UI_FONT`, `mono::FAMILY`, `palettes::SYSTEM_ACCENT`), `trace`
  (`TRACE`, `DONE`), `update/check::IN_FLIGHT`, `widgets/focus` and `widgets/wheel_zoom` (thread_locals).
- core 10: `archive/cache::CACHE`, `control::NEVER`, `datetime::CURRENT`, `file_ops/engine/copy::NEXT`,
  `file_ops/scan::LOCAL`, `i18n` (`RULES`, `CURRENT`), `ids::COUNTER`, `scape/scan::POOL`, `store::SEQUENCE`.
- platform 24: `failure::HANDLER`, `lib::UI_THREAD`, `temp` (`DIR`, `SWEPT`, `NEXT`), `thumbnail::GATE`, Linux
  (`TRASH`, the getdents buffer, `dir_reader::POOL`, `icons::THEME`, `mime::DB`, `thumbnailer_sandbox::AVAILABLE`,
  `thumbnailers` `ALL`/`NEXT`), Windows (`TRASH`, `context_menu` `MENU`/`REGISTERED`, `dnd::DRAGGING`,
  `drive_watch` `CHANGED`/`REGISTERED`, `icons::INIT`, `pipe_security::IDENTITY`, `tray::REGISTERED`, `util::COM`).
- remote 2: `pool::HUB`, `runtime::RUNTIME`.

Most are constants, caches or id counters; the ones holding mutable shared state are `archive::REAL_FOLDERS`,
`compared::REGISTRY`, `list/prefetch::PREFETCHED`, `remote_files::WATCHED`, `sync::STATE`, `update/check::IN_FLIGHT`,
`archive/cache::CACHE`, `datetime::CURRENT`, `temp::DIR`, `pool::HUB` (each commented with the thread that needs
it).

### A.5 Module dependency graphs

Edges are `use` and `crate::`/`super::` paths, grouped by top-level module.

app: 39 top-level modules, 210 edges, **one cycle of 34 modules** (everything but `glyphs`, `allocator`, `trace`,
`launch`, `update`). The big flows go the right way (`list→theme` 183, `prefs→widgets` 122, `dialogs→widgets` 115,
`app→commands` 111); the cycle comes from a few back edges:
- base modules reaching up: `anim→shared` (2), `theme→widgets` (1), `widgets→shared` (5), `widgets→commands` (9)
  with `commands→widgets` (1), `notice→windows` (1);
- services reaching into UI: `icons→app` (2), `icons→list` (1), `compared→list` (2), `ops→app` (1), `ops→list` (2),
  `ops→drop` (1), `remote_files→windows` (1), `watch→app/list/windows` (3), `network→shared` (4) with
  `shared→network` (2);
- feature UIs reaching into the window: `list→app` (1), `drop→app` (10), `shelf→app` (3), `find→app` (1),
  `dialogs→app` (1), `prefs→app/windows/tabs/dialogs/list`, `tabs→windows` (3), `tabs→jobs/terminal`;
- process modules in a ring: `runner→windows` (13), `windows→runner` (6), `runner→app` (6), `windows→app` (2).

Inside `app::app` (77 submodules): cycles `[app, compare_files, dnd, keyboard, remote_connect, tab_drag_out]`,
`[dialog, saved_searches, sync]`, `[tool_cycle, toolbar]`. Inside `app::list` (63 submodules): **one cycle of 43**,
the parent `list` and its children using each other (505 child-to-ancestor uses). Inside `app::ops`: `[ops, history,
queue, task, visible]`, `[card, conflict]`; inside `app::tabs`: `[bar, drag]`.

core: 52 modules, 179 edges, two cycles.
- File system cycle of 9: `archive, cloud, compare_files, file_ops, place, remote, rename, undo, vfs`. The edges that
  close it: `file_ops→undo` (`UndoEntry::from_outcome` called in `file_ops`, `UndoEntry` built in `file_ops/attrs.rs`
  and `job.rs`), `vfs→file_ops` (the `Files` port, `FileIdentity`, `remove_entry` live in `file_ops` but `LocalFs`
  needs them), `vfs→remote` (`vfs::resolve` picks `RemoteVfs`), `place→remote` (`RemotePath` is a value that `place`
  needs, but lives with the server service), `place→archive` (`ArchiveFormat::browsable`, a name rule),
  `remote→cloud` (the constant `cloud::server::NEEDS_HOST`).
- Settings cycle of 3: `folder_view, settings, zoom` (`folder_view` and `zoom` use `settings::{ViewMode, Column,
  IconSizes, Settings}`, which `settings` stores).
- Upward uses: `file_ops` 40, `archive`, `listing` 13 each, `cloud` 11, `terminal` 10, … (children naming their parent
  module).

platform: one cycle of 10, the crate root and its adapters: `windows→crate` (95), `linux→crate` (81), `areas→crate`
(31), and the root choosing an adapter (`crate→linux`, `crate→windows`). The root holds both the facade
(`current()`) and helpers the adapters share (`capture`, `unsupported`, `types`).

remote: one cycle of 5 (`crate, ftp, pool, sftp, sftp_auth`): the same root-facade-plus-helpers pattern.

Cross-crate: app→core everything; app→platform (`current()`, types); platform→core (ports `DirReader`, `Files`,
`TagStore`, `Trash`, values); remote→core (`RemoteFs`, `vfs`, `listing`); core→i18n. No upward crate edge. But
most ports the app uses (`Icons`, `Launcher`, `Clipboard`, `Places`, `Network`, `Items`, `System`, `Shells`,
`Volumes`, `Previews`, the `Platform` trait itself) are defined in the platform crate, not in core.

### A.6 The 20 worst offenders

| # | crate | type | why |
|---:|---|---|---|
| 1 | app | `Root` | 432 methods in 74 files, 310 private uses outside its file; `id` and `tabs` public |
| 2 | app | `FileList` | 49 fields, 339 methods in 48 files, 1,133 private uses outside its file |
| 3 | app | `Plat` | 49 fields, 134 methods in 18 files, 304 private uses outside |
| 4 | app | `Scape` | 37 fields, 125 methods in 20 files, 352 private uses outside |
| 5 | app | `Timeline` | 37 fields, 88 methods in 16 files, 331 private uses outside |
| 6 | app | `Fps` | 35 fields, 101 methods in 11 files, 217 private uses outside |
| 7 | app | `Metro` | 32 fields, 89 methods in 10 files, 209 private uses outside |
| 8 | app | `Space` | 32 fields, 70 methods in 9 files, 196 private uses outside |
| 9 | app | `Calendar` | 32 fields, 54 methods in 7 files, 185 private uses outside |
| 10 | app | `Library` | 24 fields, 68 methods in 6 files, 112 private uses outside |
| 11 | app | `ListCore` | 24 of 27 fields open, used 349 times in 85 files |
| 12 | app | `Shared` | 14 of 17 fields public, used 332 times in 150 files; 62 write sites |
| 13 | core | `Settings` | 68 public fields used in 82 files (a persisted record: the access is the problem) |
| 14 | app | `Tabs` | 64 methods in 6 files, 7 of 8 fields public |
| 15 | app | `Operations` | 53 methods in 4 files, 6 public fields |
| 16 | app | `Chrome` | 20 fields, 35 methods; its `nav` and `sidebar` parts are public and used ~70 times |
| 17 | core | `Term` | 20 fields (16 public), 51 methods in 3 files |
| 18 | core | `Engine` | 29 methods in 3 files, 78 private uses outside its file |
| 19 | app | `SettingsDialog` | 33 fields, 3 files, 31 private uses outside |
| 20 | app | `TextInput` | 17 fields (15 open), 44 methods |

Structural offenders beside the types: the app's 34-module cycle, `app::list`'s 43-submodule cycle, core's 9-module
file system cycle.

---

## B. Target

### B.1 Crates

```
filemar-i18n            gettext model, plural rules, extractor, and the translation runtime (t, tf!, tn!)
    ↑
filemar-fs              the file system domain: places, listings, reading, Vfs, transfers, archives, compare,
    ↑   ↑               rename, search, the server model and its ports
    │   filemar-scenes  the scene models of the special views (landscape, timeline, metro, first person,
    ↑   ↑               platformer, space, calendar, library) with their saved preferences and their port
filemar-core            the application model: settings, session, stores, navigation (favorites, history, recent
    ↑                   folders), tags, undo, jobs, launching, cloud, update (ports: launch lookup, tag store)
    ↑──────────────┐
filemar-platform   filemar-remote      adapters: platform implements fs's file system ports and defines the
    ↑              ↑                   app's OS ports (Platform, areas); remote implements fs's server ports
filemar (app)                          the GPUI binary and composition root

filemar-term            the terminal emulator: depends on no workspace crate, only the app uses it
```

Allowed crate edges (Cargo dependencies): i18n → none; fs → i18n; scenes → fs; term → none; core → fs, scenes, i18n;
platform → core, fs, i18n; remote → fs, i18n; app → all. Nothing else. (scenes and term show no text, so they do not
depend on i18n; core has not used term since M3b.)

Where a port lives: in the crate that calls it (the client owns the interface). As applied (checked in M3e): core's
own ports are `LaunchLookup` and `TagStore`; fs's are `DirReader`, `Files`, `Trash`, `PlaceRules`, `ConflictHandler`,
`RemoteFs`, `RemoteWriter` and `RemoteHub`; scenes' is `RootEntries`; remote's is `AgentSocket` (since M4). No other
library crate calls the platform crate, so its area traits, which only the app calls, stay its API (below). Every port, with the modules that
call it (today's core module names, the fs/scenes context in brackets) and who implements it:

| port | lives in | called by | implemented by |
|---|---|---|---|
| `DirReader` | fs `listing` | `search`, `saved_search` (fs `search`); `compare`, `compare_files` (fs `compare`); `disk_usage`, `folder_sizes` (fs `usage`); `scape`, `calendar`, `library` (scenes); the app's loader | platform (Linux, Windows) |
| `Files` | fs `vfs` | `vfs::LocalFs`, `file_ops` (fs `transfer`), `archive` (extract, compress), `compare_files` (collect, link); core `undo` (revert) | platform (Linux, Windows); fs's portable scan stand-in |
| `Trash` | fs `transfer` | `file_ops`, `compare_files` (unlink); core `undo` (revert) | platform (`trash.rs`) |
| `TagStore` | core `tags` | `undo` (revert); the app's tagging and tag index | platform (Linux, Windows) |
| `PlaceRules` | fs `path` | `place` (`PlaceKind::of`, parents), core `launch` | fs's default rules; platform (`place_rules()`); the app's archive and op specs |
| `ConflictHandler` | fs `transfer` | the transfer engine (asks per conflict) | fs (the queue-backed handler); the app's conflict dialog feeds it |
| `RemoteFs`, `RemoteWriter` | fs `server` | `remote::vfs::RemoteVfs` | remote (`sftp`, `ftp`) |
| `RemoteHub` | fs `server` | `vfs::resolve`, `file_ops` (server sides), `remote::items` | remote (`pool::Hub`) |
| `RootEntries` | scenes `scape` | `scape::fsn` (scene build reads the shown items on demand) | the app (`list::scape::scene`) |
| `AgentSocket` | remote `agent` | `sftp_auth` (agent authentication) | the app (`shared::SystemAgent`, handed to `Hub::use_agent` at start) over platform's `network().ssh_agent()` |
| `LaunchLookup` | core `launch` | `launch::resolve` (path style, shell folders, "is a file", place rules) | the app's `launch.rs` (`SystemLookup`) over the platform; a trait since M2e |

Not ports: `Vfs`/`VfsWriter` (fs-internal trait with its two implementations `LocalFs`, `RemoteVfs`), `Favorites`
(an extension trait on `Vec<Favorite>`). core's `update` and `cloud` call no port: they are pure (manifest, signature,
rsync arguments, client config parsers) or use `std::fs` directly on the program's own files; the app does the network
and the platform reads the cloud clients' files.

Ports only the app calls stay the platform crate's API: `Platform` and the area traits (`TrashBin`, `Icons`,
`Launcher`, `Clipboard`, `Places`, `Network`, `Items`, `System`, `Shells`, `Volumes`, `Previews`, `PtyControl`,
`TrayHandle`) and `WindowChrome`. The app is the composition root; a binary cannot hold a trait another crate
implements, so the adapter crate holds them and keeps the cfg-free facade (`current()`) beside them. Exception to
principle 1, with that reason.

The splits and why:
- **filemar-fs** (from core: ~11k lines). Today the file system modules form a 9-module cycle inside core, and every
  core module can reach every other one. As a crate, its API is its root's re-exports, the app model (settings,
  session) cannot leak into transfers or listings, and the cycle has to stay broken. Build: settings or session
  changes no longer recompile fs.
- **filemar-scenes** (~7k lines: `scape`, `timeline`, `metro`, `fps`, `plat`, `space`, `calendar`, `library`).
  Principle 8: scene models are presentation models (cameras, rooms, terrain, skylines) over file data. As a crate
  they can use only fs's public API (they need listings, `Control`, `DirReader`, disk usage and dates, about 40
  uses in total; folder colors and tags come in from the app as data) and fs cannot see them. They compile in parallel with core. Their persisted preferences
  (`FpsSettings`, `PlatSettings`, `PlatKeys`, `FpsKeys`, `DateKind`, `TimeUnit`, `plat::kind::Remembered`) stay in
  filemar-scenes with the view that owns them, as plain records; core's `Settings` and `Session` embed them as fields
  (core → scenes is an allowed edge), so the saved format does not change and scenes never see a core type.
- **filemar-term** (~2k lines). Self-contained (its only core uses are `percent_decode`, `split_args`, `copy_path`,
  `place`, which become parameters or move with it), brings its own dependency (`vtparse`), compiles in parallel.
- **i18n runtime into filemar-i18n**: fs, core, platform, remote and the app translate; the runtime (catalog embedding,
  `t`, `tf!`, `tn!`, `tr_mark!`, plural rules, the current language) has no dependency and belongs with the gettext
  model. The `.po` catalogs move with it (`git mv crates/filemar-core/i18n crates/filemar-i18n/i18n`; the tool's
  `workspace::CATALOGS`, the scripts and CLAUDE.md are updated once), so filemar-i18n's own `build.rs` reads its own
  folder. The library target is only the runtime (and the plural rules it needs); the gettext model (`.po` parsing,
  the catalog checks) is shared by the build script and the binary, and the extractor and the tool's commands live
  only in the binary target, so no crate that translates compiles them.
- **Ports with their callers** (table above): the file system and server ports move with fs, `RootEntries` with
  scenes, `LaunchLookup` is core's own. `WindowChrome` (native drag, native menu, window frame, preview host) stays a
  platform-crate API: it works on raw window handles on the UI thread and only the app uses it.

Not split, and why:
- **Archives** stay a context of fs: their code is 1.4k lines; their heavy dependencies (zip, tar, xz, zstd, 7z)
  compile in parallel either way, and their API (index, browse, extract, compress) is explicit as an fs facade.
- **Update** stays a context of core: 0.8k lines, used once, its API is two functions and a type.
- **Settings** cannot leave core: it aggregates every context's preferences.

### B.2 Contexts and facades per crate

Each context is one top-level module with a facade (its `mod.rs` declares private children and re-exports the API;
it defines no object types itself). Only facades are `pub mod` in a library crate; their children are private.

#### filemar-i18n
- Library target (`src/lib.rs`, what every crate depends on): `runtime` with `Catalogs` (embedded languages),
  `set_language`, `t`, `tf!`, `tn!`, `tr_mark!`, and `plural` (the rules it evaluates). Owns the two statics today in
  `core::i18n` (`RULES`, `CURRENT`), which stay allowed: translation is read from every worker.
- `src/gettext/` (`po`, catalog checks): declared by the binary (`mod gettext;`) and by `build.rs` through
  `#[path]` (a crate's build script cannot use the crate itself; build scripts are the one place `#[path]` is
  allowed); not part of the library.
- Binary target (`src/main.rs`, `src/tool/`): `extract`, `workspace` and the commands `update`, `status`, `check`,
  `new`.
- `i18n/`: the catalogs (`filemar.pot`, `<code>.po`); `build.rs` checks them against English and writes the static
  tables, as core's `build.rs` does today.

#### filemar-fs (contexts in layer order, lower first)

| context | from core | facade (public API) | objects and what they own |
|---|---|---|---|
| `ids` | `ids` | window, group and pair ids, temporary names | values only |
| `control` | `control` | `Control`, `Cancelled`, `Completion`, `Progress` | `Control`: the cancel/pause flags of one job |
| `path` | `paths`, `naming`, `place` (with `RemotePath` in its `remote_url` leaf) | `LocalPath`, `ItemPath`, `Place`, `PlaceKind`, `PlaceRules` (port), `Rules`, `RemotePath`, `Server`, `Protocol`, `PathCase`, `NameRules`, `unique_name`, `free_name`, `ArchiveFormat` | values only; `Place` owns a path and its parsed kind |
| `listing` | `listing`, `dir_reader`, `datetime`, `stack` (file stacks: files that belong together by name) | `Listing`, `FileItem`, `ItemIx`, `ItemVec`, `NameIndex`, `sort_indices`, `Filter`, `GroupBy`, `apply_changes`, `DirReader` (port), `DateFormat`, `date_format`, `unix_now`, `stack_key` | `Listing`: names arena + items; `NameIndex`; `DateFormat` (the current format, one static) |
| `search` | `search`, `saved_search` (the child `saved`) | `SearchOptions`, `walk`, `content_search`, `SavedSearch`, `run_saved_search`, `saved_by_name`, `upsert_saved` | the walk and the content search (functions over a `Control`) |
| `usage` | `disk_usage`, `folder_sizes`, `hash`, `media` | `UsageTree`, `scan_usage`, `squarify`, `folder_sizes`, `HashAlgorithm`, `file_hash`, `MediaInfo`, `read_media` | `UsageTree` |
| `vfs` | `vfs` (without `resolve`), the `Files` port and `FileIdentity` from `file_ops` | `Vfs`, `VfsWriter`, `Entry`, `EntryKind`, `LocalFs`, `Files` (port) | `LocalFs` over the platform's `Files` |
| `server` | `remote` (with `Scheme`, `ServerAddress` from `cloud::server` since M3c) | `RemoteFs`, `RemoteHub`, `RemoteWriter` (ports), `Server`, `ServerAddress`, `Scheme`, `RemoteVfs`, `create`, `rename` | `RemoteVfs`: a `Vfs` over a `RemoteFs` |
| `transfer` | `file_ops` (with `vfs::resolve` as its `sides` since M1d), `job_queue` | `OpRequest`, `run`, `OpKind`, `OpOutcome`, `OpError`, `Conflict`, `ConflictHandler`, `Trash` (ports), `JobKind`, `plan_queue`, `queue_drives`, `small_totals` | `Engine` (one transfer; split in M2 into `ConflictAsk`, `Planner`, `Copier` and the function `remove_copied`), the queue's rules as functions |
| `archive` | `archive` | `ArchiveIndex`, `open_index`, `browse`, `extract`, `compress`, `ArchiveFormat` | `ArchiveIndex`; the index cache (allowed static) |
| `compare` | `compare`, `compare_files` (the child `files`) | `CompareMode`, `Comparison`, `compare`, `CompareResult`, `compare_files`, `current_presence`, `Keep`, `LinkPair`, `link`, `unlink` | `Comparison` (folder compare), `CompareResult` (duplicates, content) |
| `rename` | `rename` | `RenamePlan`, `RenameProblem`, `execute` | `RenamePlan` |

Edges inside fs follow the contexts' order written in the rules file (since M3f: `ids`; `control`, `path`; `listing`;
`search`, `usage`, `vfs`; `server`; `transfer`; `archive`, `compare`, `rename`); the M1 changes that made fs's cycle
go are listed in part E. M1 moved `undo`, `job`
and `tags` to the application model (undo also reverts tags, folder colors and saved searches; only core's undo and
the app call `TagStore`). `folder_colors` was put into fs in M1f and moved back to the application model after the
review of M1 (below the `core` table).

#### filemar-scenes
One context per view, each with the same facade shape: a `Model` built from a listing or a scan, a `Scan` input (the
owned data a worker produces), and the view's pure logic (layout, physics, ray casting, level generation): `scape`
(`Scene`, `Camera`, layout, flights), `timeline` (`Skyline`, `TimeUnit`), `metro` (`Map`, layout), `fps` (`Room`,
`Player`, ray), `plat` (`Level`, `Body`, `Terrain`, houses), `space` (rings), `calendar` (`DayCounts`), `library`
(`Shelves`). Each view's persisted preferences are plain records in its context (`fps::FpsSettings`, `fps::FpsKeys`,
`plat::PlatSettings`, `plat::PlatKeys`, `plat::Remembered`, `calendar::DateKind`, `timeline::TimeUnit`), embedded by
core's `Settings`/`Session`. Port: `scape::RootEntries` (the shown items, read on demand while a scene is built; the app
implements it over its list). A shared `scan` context holds the one scan helper they use (the parallel tree walk with
its pool, today `scape::scan::POOL`). No scene type has a public field that carries an invariant: `Scene`, `Skyline`,
`Room`, `Player`, `Body`, `Camera` get private fields and methods (A.3 shows 96 outside uses of `Skyline`'s fields).

#### filemar-term
`Term` (the emulator, owns `Screen`s and `Modes`), `Screen` (`Grid` + cursor + scroll region), `Grid`/`Row`,
`Parser` (vtparse glue), `Marks`. `Term` today has 20 fields and 51 methods in 3 files; it splits into these
objects, each owning its state.

#### filemar-core (application model)

| context | facade | objects |
|---|---|---|
| `store` | `Store<T>` (load, save, sequence) | `Store` |
| `settings` | `Settings` (record, embeds the scene preferences from filemar-scenes), `kinds` (`ViewMode`, `Column`, `IconSizes`, `Theme`, …), `import`/`export` | `Settings` is a persisted record (exception to the field limit, reason: the TOML format is frozen); access rules in B.5 |
| `session` | `Session`, `WindowSession`, `TabState` | records |
| `navigation` (since M1h: the former `places`, `history`, `sidebar`; named so it is not confused with fs's `Place`) | `Favorite`, `Favorites`, `History`, `RecentFolders`, `SectionLayout` (the pane's sections) | `History`, `RecentFolders` (private fields) |
| `shelf` | `Shelf`, `ShelfItem` | `Shelf` (the session-wide collection for one transfer) |
| `folders` | `FolderView`, `FolderApps`, `Zoom` | `FolderViews` (saved views) |
| `launch` | `LaunchRequest`, `CustomCommand`, `ShellInfo` (today `terminal::shell`), `command_line`, `address`, `copy_path`, `LaunchLookup` (port) | values |
| `cloud` | `RsyncPair`, `RememberedServer`, `CloudSettings`, `CloudFolder` | `RsyncPair` |
| `tags` | `TagStore` (port), `TagIndex`, `Tag` | `TagIndex` |
| `undo` | `UndoEntry`, `UndoStack`, `UndoEntry::from_outcome`, `revert` | `UndoStack`; reverts transfers, renames, links, and also tags, folder colors and saved searches, so it is application model (moved from fs in M1) |
| `job` (from `file_ops::job`, `file_ops::start`, M1c) | `Job`, `JobResult`, `start` | `Job`: one worker thread with its control, progress and result; above undo, since a result carries its undo entry (the producers below return their `OpOutcome`) |
| `update` | `check`, `verify`, `Package`, `PackageKind` | – |
| `folder_colors` | `FolderColors`, `Rgb`, `PALETTE`, `next_group_color` | `FolderColors`: a saved map path → color in `Settings` (inherited by subfolders) |

Two placements checked after M1 (2026-11-28):
- Folder colors come from the settings (`Settings::folder_colors`, saved in the settings file), not from the file
  system's metadata (no `desktop.ini` or extended attribute is read or written). So `folder_colors` is application
  model in core, the lowest layer of that band (`tags` uses its `PALETTE` and `Rgb`, session's tab groups `Rgb`). The
  one scene that shows folder colors, `space`, gets them as data: `space::folder_colors` is generic over the color
  value and takes the root's color, the colored folders below it and the path case rule; the app reads them from
  `FolderColors`. A dependency alone is no reason to put a module into a lower layer.
- Tags: no scene model reads tags. In core only `settings`, `tags` itself and `undo::revert` use the `tags` module;
  the landscape and metro views get their nodes' tag values from the app (`NodeTags` in `list/scape/scan.rs` and
  `list/metro/scan.rs`, read from the app's tag index), as data. So `tags` stays in core, and filemar-scenes does not
  depend on it.

### B.3 Communication patterns

One pattern per kind of collaboration:
1. **Delegation**: an owner calls its parts' methods. A part's state is reachable only through its methods.
2. **Context and requests** (part → owner): a part that needs its owner or a sibling gets a context struct with
   read access to what it may see and a request queue (`ViewCx` + `ListRequest` today in the list; `WinCx` +
   `WindowRequest` in the window). The owner runs the requests after the part returns. Parts never get `&mut` of
   their owner.
3. **Events** (entity → entity): GPUI events (`cx.emit`), subscribed by the owner (`ListEvent` today).
4. **Workers** (thread → UI): `worker::run`/`run_in`/`run_app` hand one result to a `done` on the UI thread;
   streams use an owned channel and a pump (the list's `Async`). Workers get owned or immutable inputs.
5. **Process-wide state**: GPUI globals with private fields and methods (`Shared`, `Keymap`, `Operations`,
   `Icons`); the allowed statics (rule R8) only where a worker or pre-GPUI code needs them.
6. **Commands**: `Cmd` → its owner (a column of the command table) → the owner's `CommandTarget` impl (B.4).
7. **Ports**: the crate that calls a port defines it (fs for the file system and server ports, scenes for
   `RootEntries`, core for `LaunchLookup`; the ports only the app calls stay the platform crate's API); platform,
   remote and the app implement them; the app, the composition root, wires them (`filemar_platform::current()`,
   `filemar_remote::hub()`).

### B.4 The app

#### Layers (top-level modules)

| layer | modules | may use |
|---|---|---|
| L0 base | `allocator`, `trace`, `notice`, `worker`, `persist`, `glyphs`, `theme`, `anim`, `format`, `keys` (keys and shortcuts as values) | std, GPUI, core crates |
| L1 controls | `commands` (registry, keymap), `widgets` | L0 |
| L2 services | `command_menu` (the table's commands as menu entries), `shared`, `network`, `places`, `tag_index`, `watch`, `remote_files`, `archive`, `compared`, `icons`, `launch`, `update`, `sync`, `ops`, `shelf` (the shelf's items), `window_list` (the open windows, the `Process` port) | L0–L1, listed L2 edges |
| L3 features | `list`, `tabs`, `nav`, `find`, `sidebar`, `preview`, `shelf_view`, `terminal`, `jobs`, `dialogs`, `prefs`, `toolbar`, `drop` | L0–L2, listed L3 edges |
| L4 window | `app` | L0–L3 |
| L5 process | `windows`, `runner`, crate root (`main`) | everything |

Allowed same-layer edges as built in M5 (the rest is forbidden; the rules file lists them): L0 `theme→worker`,
`notice→trace`, `persist→{notice, worker}`, `worker→{notice, trace}`, `anim→theme`; L1 none (since M6: `keys` is
L0, menu folding is the L2 module `command_menu`); L2
`shared→{places, update, network, tag_index}`, `places→network`, `ops→{compared, archive, shared}`, `sync→{ops,
shared}`, `remote_files→archive`, `shelf→{shared, ops, archive, window_list}`, `window_list→compared`; L3
`list→{drop, icons}`, `tabs→{list, terminal, jobs}`, `prefs→{dialogs, toolbar}`, `dialogs→list`, `find→list`,
`shelf_view→{drop, toolbar}`, `preview→list` (read-only facade); L5 `runner→windows`. The back edges of A.5 became
calls in the other direction: a lower module takes a callback or a port the layer above installs at the start (B.3
pattern 7): `theme::read_settings_with` (the settings the base layers read, installed by `Shared`'s creator),
`notice::start` and `remote_files::start` (the function that shows a message, asks about an upload),
`watch::on_every_change` and the lists' `watch::Listener`s, `ops::card::on_details`,
`list::budget::count_shown_with`, `drop::DropHost`, `shelf_view::ShelfWindow`, `window_list::Process` (what a
window asks of the process: opening windows, the other processes, the tray, quitting; the runner implements it);
icons wait by entity id; the rsync job is a closure `sync` hands to `ops` (`JobBody`).

#### The window: Root's parts

`Root` stays the GPUI entity of a window and keeps only three jobs: **composition** (it owns the parts), **render**
(it lays out the parts' elements and the cached bar views) and **routing** (commands, keys, list events, worker
results and requests to the part that owns them). It holds aggregates, not the 16 parts, so it stays within R6 (12
fields, 30 methods) without an exception:

```rust
pub(crate) struct Root {
    workspace: Workspace,   // tabs, split, the lists and their subscriptions
    bars: Bars,             // Frame, Menus, StatusBar, Palette, and the cached bar views (`app/parts.rs`)
    panes: SidePanes,       // NavPane, PreviewPart, ShelfPart, Terminals, and the side column's layout
    transfers: Transfers,
    navigator: Navigator,
    actions: Actions,       // ItemActions, CompareSession, SearchUi
    dialogs: DialogHost,
    link: WindowLink,       // also the window's session id (today the public `Root::id`)
    focus: FocusHandle,
}
```

An aggregate owns its parts as fields, routes commands, keys and worker results to them (one `match` on the
`Owner`), and coordinates only inside its group (e.g. `SidePanes` decides which pane takes the side column's width);
it has no state of its own beyond what the group shares (the cached bar views, the side column's layout). The same
limits apply to it: at most 12 fields, 30 methods. The table lists the leaf parts and their aggregate. Today's 21
fields of `Root` go: `tabs`, `split`, `list_subs`, `refocus` to `Workspace`; `menu`, `menu_bar`, `tool_menu` to
`Menus`; `palette` to `Palette`; `parts` to `Bars`; `font` and the window half of `chrome` to `Frame`; `side`,
`previews`, `shelf` to `SidePanes`; `fops` to `Transfers`; `find` to `SearchUi`; `compare` to `CompareSession`;
`dialogs` to `DialogHost`; `id`, `closed` to `WindowLink`; `focus` stays.

| part | in | replaces (today's files) | owns | public interface (examples) | collaborators |
|---|---|---|---|---|---|
| `Workspace` | Root | `split`, `split_drop`, `tab_actions`, `tab_sessions`, `half_header`, `focus`, `list_glue`, `mod.rs` (`ensure_list`, `activate_tab`, `list_subs`, `refocus`) | `Tabs`, the lists' subscriptions, `SplitUi` | `active_list`, `shown_lists`, `open_tab`, `activate`, `run_tab(TabCmd)`, `toggle_split`, `focus_half` | `tabs::Tabs`, `list::FileList` |
| `Navigator` | Root | `navigation`, `address`, `address_go`, `nav_bar`, `chrome`'s `nav` part | the navigation bar state, typed-path completion, history menus | `go`, `go_up`, `history_jump`, `begin_address_edit`, `paste_and_go` | `Workspace` (through `WinCx`), `nav::NavBar` |
| `Transfers` | Root | `file_ops`, `clipboard`, `undo`, `op_cards`, `ops_view`, `ops_commands`, `transfer_to`, `archive`, `trash`, `dnd`, `remote_clip` | `FileOpsState` split into `UndoStack`, `OpCards`, `OpsDialog`, `StatusMessage` | `paste`, `delete`, `undo`, `redo`, `extract`, `compress`, `transfer_to` | `ops::Operations` global, active list |
| `CompareSession` | `Actions` | `compare`, `compare_bar`, `compare_result_bar`, `compare_files`, `compare_work` | `CompareState` | `toggle`, `copy_differences`, `bar`, `result_bar` | `Workspace` (the two halves) |
| `SearchUi` | `Actions` | `find_box`, `filter_field`, `chips` | `find::FindUi` | `focus_search`, `focus_filter`, `chips_bar` | active list |
| `NavPane` | `SidePanes` | `sidebar`, `sidebar_menu`, `side_rename`, `side_drag`, `side_row_menu`, `side_empty`, `side_marks`, `volumes`, `items` (row targets) | `sidebar::Sidebar`, pane focus, scroll, rename, width | `pane`, `key`, `row_target`, `rename_row`, `zoom` | `Navigator`, `Transfers` (via requests) |
| `Frame` | `Bars` | `title_bar`, `frame`, `tab_bar`, `tab_drag`, `overlay`, `chrome` (window state) | window geometry, caption hover, overlay, the UI font (today `Root::font`) | `title_bar`, `resize_edges`, `full_screen` | `Workspace` (tabs to draw) |
| `Menus` | `Bars` | `menu_bar`, `toolbar`, `tool_cycle`, `context_menu`, `menu_extras`, `side_row_menu` builders | the open popup, `MenuBarState`, `ToolMenu` | `open(entries, at)`, `menu_bar_key`, `command_bar` | `commands` registry |
| `Palette` | `Bars` | `palette` | `PaletteUi` | `toggle`, `close`, `action` | `Workspace`, registry |
| `DialogHost` | Root | `dialog/mod.rs`, `dialog/open.rs` (only the hosting) | the modal stack | `show`, `close`, `is_modal`, `backdrop_click` | – (the opening functions move to their feature's part) |
| `Terminals` | `SidePanes` | `terminal`, `terminal_actions` | shell sessions per tab area | `open_shell`, `toggle_shell`, `run(cmd)` | `Workspace` |
| `ShelfPart` | `SidePanes` | `shelf/` | `ShelfUi` | `flyout`, `add_selection`, `transfer` | `Transfers` |
| `PreviewPart` | `SidePanes` | `preview` | `Previews` | `sync`, `covers_pane`, `run(cmd)` | active list |
| `StatusBar` | `Bars` | `layout` (status), `update_status`, `store_notice` | – | `status_bar` | active list, `Transfers` |
| `ItemActions` | `Actions` | `external`, `folder_open_with`, `tagging`, `saved_searches`, `sync`, `remote_edit`, `remote_connect` | open-with prefetch, custom commands | `open_with`, `run_as_admin`, `terminal_at`, `toggle_tag`, `edit_saved_search` | active list, `DialogHost` |
| `WindowLink` | Root | `window_ops`, `outside`, `tab_drag_out`, `chrome` (session publish) | the window's session id, carried tabs | `close`, `detach_tabs`, `merge_into`, `publish_session` | `windows`, `runner` |

How a command reaches its owner: the command table gets an `owner` column (`Owner` enum: one variant per leaf part
plus `List` for the active list's commands and `View` for the active view's). `Root::run_command` checks the overlay
and the enabled state, then routes with one `match owner` to the aggregate, which routes to the part's
`CommandTarget`:

```rust
pub(crate) trait CommandTarget {
    /// Runs `cmd`; only called for commands whose owner is this part.
    fn run(&mut self, cmd: Cmd, wcx: &mut WinCx<'_>);
    /// Enabled and checked state; `None`: not decided here (the default rules apply).
    fn state(&self, cmd: Cmd, wcx: &WinRead<'_>) -> Option<CmdState>;
}
```

`WinCx` carries `&mut Window`, `&mut Context<Root>`, read access to the `Workspace` (active list, tabs) and a
`Vec<WindowRequest>` (`Navigate`, `OpenTab`, `ShowDialog`, `FocusList`, `Notify`, …). One helper, `Root::with_part(at,
|part, wcx| …)`, makes every call into a part and runs the queued requests afterwards, in order: the same discipline as
`FileList::with_view` for the views. `at` is the part's accessor (`fn(&mut Root) -> (&mut P, WinRead<'_>)`, splitting
the borrow between the part and what it may read), so commands, keys, list events and worker results all take the same
path. There is no central message enum and no `Root::deliver`: a part starts a worker with `worker::run`, and its `done`
closure gets the window back and calls `root.with_part(Root::transfers, move |t, wcx| t.receive_paste(result, wcx))`;
the result's type stays private to the part that asked for it. Today a `Root` method changes its parts directly in the
middle of its work; when a change becomes a request it happens after the part returns, and every such change of order is
listed in this document's M8 notes. Parts that already render as their own cached view (the bars in `app/parts.rs`) keep
that. The 245-row table gets one new value per row; the `command_state` chain of eight `*_command_enabled` calls and the
68-arm `run_command` match go away.

Why not GPUI actions with key contexts: the registry already feeds menus, palette, tooltips and user-defined
shortcuts with one keymap and the typed `Key` (A9); GPUI actions would add a second keymap and a second dispatch
whose target depends on the focus tree, while filemar's commands target the pane with the keyboard focus or the
navigation pane's row explicitly. Key contexts would duplicate the existing "plain key never fires while typing"
rule.

Why parts are plain structs, not entities: a part as an entity would need its own subscriptions and would make every
cross-part call an event; the cached bar views already give per-bar invalidation. Parts that render on their own
surface and run their own animations (palette, dialogs, menus) are or stay entities already.

#### The file list

`FileList` stays the GPUI entity of one tab's list (render, the `Async` pump, `ListEvent`s, focus) and becomes a
composition within R6 (12 fields, 30 methods in one file):

```rust
pub(crate) struct FileList {
    core: ListCore,               // Content, Shown, Selection, Viewport
    browsing: Browsing,
    grouping: Grouping,
    finding: Finding,
    annotations: Annotations,     // ItemFacts, Marks, PlaceItems, VirtualItems, TagMasks, Summaries, FolderColors
    interaction: Interaction,
    rename: Option<RenameEditor>,
    look: LookState,              // the tab's look and saved folder views (exists)
    views: ViewStates,
    pump: Pump,                   // `async_rx` and the pump task
}
```

Every annotation part owns the stamp its data was made for (`IndexStamp`, the settings version or the network
generation) and answers "outdated?" itself; `Annotations` routes a change (new content, new shown order, new
settings, a worker's batch) to the parts it concerns and has no state of its own. The parts are cut by responsibility
and by what invalidates them, not by size.

| part | owns (today's fields) | interface (examples) | today's files |
|---|---|---|---|
| `ListCore` (exists, fields private) | place, mode, and the parts below | through `ViewCx`/`ListInfo` | `core.rs` |
| ↳ `Content` | `listing`, `names`, `content_version`, `index_epoch`, `load_generation`, `icon_generation` | `index_stamp`, `accepts`, `resolve`, `set_listing` | `content.rs` |
| ↳ `Shown` | `view` (shown order), `sort`, `show_hidden`, `view_version`, and from `FileList` `order` (all items, sorted) | `order`, `resort`, `view_stamp` | `core.rs`, `built.rs`, `mod.rs` |
| ↳ `Selection` (exists) + `DeepSelection` | `sel`, `deep` | as today, private fields | `selection.rs`, `deep.rs` |
| ↳ `Viewport` | `layout`, `origin`, `body`, `scroll`, `drop_row`, `drag_tick`, `inactive`, `keyboard_focus`, and from `FileList` `buf` (the cell-formatting scratch string) | `row_at`, `grid_hit`, `scroll_to`, `drag_scroll` | `layout.rs`, `scroll.rs`, `grid.rs` |
| `Browsing` | `loader`, `reloading`, `stale`, `error`, `message`, `cache`, `unloaded`, `removed`, `reselect`, `shown_at`, `disk` | `navigate`, `refresh`, `receive_listing`, `stash`, `unload`, `status` | `nav.rs`, `receive.rs`, `budget.rs`, `loader.rs`, `show.rs` |
| `Grouping` | `group_by`, `groups`, `type_groups`, `group_rows`, `grouped`, `folders` | `sync`, `rows`, `paint_heads` | `groups.rs` |
| `Finding` | `find`, `find_timer`, `saved_scope`, `search` (results) | `set_text`, `submit`, `start_search`, `receive_search`, `in_saved_search` | `filtering.rs`, `search.rs`, `search_live.rs`, `saved_view.rs` |
| `Annotations` ↳ `ItemFacts` | `sized` (folder sizes), `media`; invalidated by new content (index stamp) | `folder_size`, `media_info`, `receive_sizes` | `folder_sizes.rs`, `media.rs` |
| ↳ `Marks` | `cut`, `compare` (compare marks), `compared` (the compare view's results); invalidated by the clipboard, a compare run, new content | `is_cut`, `compare_mark`, `compared_state` | `drag.rs` (cut), `compare.rs`, `compare_view.rs` |
| ↳ `PlaceItems` | `labels` (This PC labels), `locations`, `net`, `cloud`, `unreachable`; invalidated by the place and the network generation | `label`, `location_of`, `cloud_state`, `is_unreachable` | `show.rs` (labels), `unreachable.rs`, the network and cloud parts of `mod.rs` |
| ↳ `VirtualItems` | `trash` (trash entries), `tagged` (tagged paths); the items of virtual folders, invalidated with the listing | `trash_entry`, `tagged_path` | `trash.rs`, `tag_view.rs` |
| ↳ `TagMasks` | `tags`; invalidated by new content and the tag index | `tag_mask`, `tags_outdated` | `tags.rs` |
| ↳ `Summaries` | `summaries` (selection and folder summaries); invalidated by the selection and new content | `selection_summary` | `summary.rs` |
| ↳ `FolderColors` | `colors`; invalidated by the settings version and new content | `color_of`, `colors_outdated` | `colors.rs` |
| `Interaction` | `type_ahead`, `file_drag`, `drop_folder`, pointer state | `key_down`, `mouse_down`, `drop_target` | `keys.rs`, `pointer.rs`, `ops_api.rs` |
| `RenameEditor` | `rename`, `rename_after_reselect` (the inline rename field and its pending start) | `begin`, `commit`, `cancel`, `key`, `paint` | `rename.rs` |
| `ViewStates` (exists, fields private) | the eight view states, and from `FileList` `left` (the views left since the last paint) | `with_view`, `read_view` | `view_states.rs`, `view.rs`, `view_cx.rs` |

The views: each view state becomes a composition in its own module with leaf files, built from shared parts in
`list::view_parts`: `ScanSlot<T>` (scan job, model, refresh count, stale flag; today's `ScanJob<T>` plus the four
fields every view repeats), `Glide` camera, `Picks` (picked, cursor, anchor, repick), `Hover` (hovered, tip),
`HitMap` (area, scroll, hits), `DropState` (drop, press). What remains per view is its painter, its input mapping
and the scene model from filemar-scenes. Example `Plat` (49 fields today): `Level` session (`level`, `part`,
`built`, `folder`, `came_from`, `start_at`, `seed`, `cave`, `house`), `PlayerControl` (`body`, `held`, `pressed`,
`run`, `last`, `auto`, `pending_use`, `pose`, `typed`), `PlatCamera` (`cam`, `cam_at`, `transition`), `Backpack`
(`backpack`, `discarding`, `thumbs`, `thumbs_for`, `stacks`, `fanned`), `PlatHud` (`hud`, `toast`, `overlay`,
`visited`, `rang`), `PlatCanvas` (`canvas`, `image`, `area`, `px`, `draws`, `house_draws`, `theme`, `theme_for`),
`ScanSlot` (`scan`, `live`, `groups`, `groups_for`).

Views keep calling into the list only through `ViewCx` (read `ListInfo`, write `ListRequest`s), as today.

#### Services and feature UIs

Same treatment, one object per responsibility: `Tabs` (64 methods) → `Tabs`, the coordinator of the operations that
change several parts, over `TabStrip` (the order, the active tab and `TabGroups`), `SplitViews`, `ClosedTabs` and
`TabBar` (layout, animation and drag; was `BarState` with 17 public fields), M6 notes (f);
`Operations` → `Operations` (queue facade) with `TaskList`, `OpHistory`, `Progress`; `ops::Task` (29 fields) →
`Task` with `TaskProgress`, `TaskConflicts`; `TextInput` (44 methods) → `TextInput` with `EditBuffer`
(`text_history` exists), `Selection`, `Scroll`; `SettingsDialog` (33 fields) → one object per page (pages exist as
files already) and a `PageHost`; `Properties`, `SavedSearchDialog`, `BatchRename` → model + view; `TermSession` →
session + `TermView`; `Icons` → cache + worker pool; `Shared` → see B.5.

### B.5 One mechanism per concern

| concern | the one mechanism | checked by |
|---|---|---|
| background work | `worker::run`/`run_in`/`run_app`/`spawn`/`start`, streams through an owned channel and pump; long-lived service threads through `worker::service(name, f)` | R10 (thread spawns only in `worker.rs`, the platform adapters and the core pools; the app's exit watchdog in `trace`) |
| errors | `io::Error` with translated text; typed enums per area whose `Display` uses `t()`; one per-path `OpError` | review |
| cancellation | `Control` and `Cancelled` | review |
| commands and keys | registry `Cmd` → owner → `CommandTarget`; keys as `keys::Key` | R11 (`Key::of`), review |
| settings | read: `Shared::get(cx).settings()`; write: `Shared::change_settings(cx, |s| …)` (or `change_settings_if`), which applies, bumps the version and writes once per burst on the saver thread; the session through `Shared::change_session`; `Shared`'s fields private | R11 (`update_global::<Shared` only in `shared.rs`) |
| logging | `trace` (start/exit/timing) and `trace::log` next to it, the app's one console write; the platform's `common::diagnostic` forwards to the `DiagnosticSink` the app installs (`trace::PlatformLog`); no `eprintln!` elsewhere | clippy `print_stderr` |
| i18n | message ids with `t`/`tf!`/`tn!`/`tr_mark!` from filemar-i18n's runtime | the i18n check |
| platform access | `filemar_platform::current()` (app only), ports passed to core | review |

### B.6 Platform and remote

- platform (as built in M4), layers bottom up: `types`, `window`, `dnd`, `pty`, `preview_host` (the ports' value
  types); `common` (cfg-free, what both adapters share: `capture`, `unsupported`, `report`/`on_failure`,
  `diagnostic` (forwarded to the `DiagnosticSink` the app installs, `log_to`; the console before that), `temp_dir` with its `TempRules` port, `trash`, `trash_folder`,
  `thumbnail` with its decode gate, `image_util`, `virtual_folders`, `cloud_clients`, `programs`); `areas` (the app's
  OS ports: `Platform`, the area traits, `WindowChrome`; their default methods may use `common`); `linux` and
  `windows` (one `Native` adapter each, implementing the `areas` traits, fs's ports and `TempRules`); `socket_serve`
  and `temp`, then `instance` and `peers` (cfg-free services over the adapter's local socket and temporary folder);
  `lib.rs` is the facade (`current()`, `ui_thread()`, `place_rules()`, the re-exports), which no module uses. The
  value types sit below `common` and not inside `areas`, because `common` produces them and `areas`' defaults call
  `common`. The 25 statics (OS registration flags, caches, the COM and buffer thread-locals, the temporary folder,
  the decode gate) are on the allow list with their reasons; threads start only in the adapters, `temp_dir` (one
  sweep per process) and `socket_serve`.
- remote: `lib.rs` facade (`hub()`, `Hub`, `Login`, `Problem`, `problem`, `AgentSocket`, `AgentStream`); layers
  bottom up: `agent` (the port and the async pipe over it), `common` (`Env`, error helpers), `login`, `ftp_list`,
  `runtime` (the tokio runtime); `ftp`, `sftp_auth`; `sftp`; `pool` (the `Hub` implementing `RemoteHub`, with its
  idle reaper thread). The two statics (`HUB`, `RUNTIME`) are allowed.

---

## C. Rules (checkable)

| id | rule | number | how it is checked |
|---|---|---|---|
| R1 | Crate edges only as in B.1; module edges only downward by layer (B.2 orders for fs/core, B.4 layers for the app) or to a listed same-layer edge or to the module's own children | – | arch check: `crate-edge`, `edge` |
| R2 | No cycle between top-level modules of a crate, nor between the direct children of one module | 0 cycles | arch check: `cycle` |
| R3 | An inherent `impl T` only in the file that defines `T` | 0 | arch check `impl-outside`; clippy `multiple_inherent_impl` |
| R4 | An object (struct with an inherent `&mut self` method) has only private fields; a record (all fields non-private) has no `&mut self` methods; no struct mixes private and non-private fields | 0 | arch check `open-object`; clippy `partial_pub_fields` |
| R5 | An object's private fields are reachable only from its own file: a file that defines an object with private fields declares no child modules (facade `mod.rs` files define no objects); an object without private fields is an R4 finding instead | 0 | arch check `object-with-children` |
| R6 | Size: fields per struct ≤ 12; inherent methods per type ≤ 30; lines per file ≤ 600 (aim 400; > 400 is reported, not failed) | 12 / 30 / 600 | arch check `type-fields`, `type-methods`, `file-lines` |
| R7 | Visibility: the app crate uses no bare `pub`; library crates declare `pub mod` only for facades (top-level contexts) and `pub` items only where re-exported from a facade | – | rustc `unreachable_pub`; arch check `pub-mod` |
| R8 | Statics (`static`, `thread_local!`) only from the allow list, each with a reason | today's 78, no new | arch check `static` |
| R9 | Uses of an object's non-private field outside its context (its module's subtree; for a type in a leaf file, the subtree of the leaf's parent) | 0 | arch check `open-field-use`, counted per type (falls to 0 with R4) |
| R10 | Threads are started only in `worker.rs`, the platform adapters, the remote runtime and the core pools | – | arch check `thread` |
| R11 | Settings are written only through `Shared::change_settings` (`update_global::<Shared` only in `shared.rs`) | – | arch check `settings-write` |
| R12 | Every `#[allow]` says why | – | clippy `allow_attributes_without_reason` |
| R13 | No `eprintln!` outside `trace` | – | clippy `print_stderr` |

Exceptions (each with a reason; the check reads them from its rules file):
- `core::settings::Settings` fields (68): persisted record, the TOML format is frozen. Same for `Session`,
  `TabState`, `WindowSession`, `FpsKeys`, `PlatKeys` and the theme color records (`ScapeColors` 36, `MetroColors`,
  `SkyColors`, `LibraryColors`): records, not objects. The saved records keep their setters (R4 `open-object`) and
  their fields are read anywhere (R9 `open-field-use`).
- `print_stderr`: the command-line tools report on stderr (`filemar-i18n`'s binary); `filemar-arch` prints to
  stdout.
- Generated or table data (`commands::table::COMMANDS`) is not limited by R6.
- `WindowChrome`, `Platform` and the area traits stay in the platform crate (B.1).
- `#[path]` only in build scripts (filemar-i18n's `build.rs` includes its own gettext model, B.2).

## D. Enforcement

### The architecture check

A new workspace crate `crates/filemar-arch` (binary `filemar-arch`, `publish = false`, not a default member), run
before each commit next to clippy and the i18n check. Its only dependencies are `syn` 2 (features `full`, `visit`)
and `proc-macro2` (feature `span-locations`, for line numbers), both already in `Cargo.lock` through the proc-macro
crates, so the lock gains no crate:

```sh
cargo run -p filemar-arch -- check        # fails on any violation that is not in the baseline, or above its count
cargo run -p filemar-arch -- baseline     # rewrites the baseline after violations were removed (never raises a count)
cargo run -p filemar-arch -- baseline --accept "<reason>"   # takes re-keyed findings; refuses if any kind's total rises
cargo run -p filemar-arch -- report       # the measurements of part A (types, spread, edges, statics)
```

How it works:
- `syn::parse_file` on every `.rs` file of the checked crates (`crates/*/src`, not `3rdparty/`), and a `syn::visit`
  pass that collects the facts: `mod`, `struct`/`enum`/`union` with field visibilities, `impl` (generics, `for`, the
  self type's last segment), `fn` in impls with the receiver, `static`, `thread_local!`, `use` trees, `crate::`,
  `super::`, `self::` and `filemar_*::` paths, field accesses, thread spawns, `update_global::<Shared`. Macro bodies
  are not expanded; `thread_local!` is read from its token stream. Both sides of a `cfg` are read. Module paths come
  from file paths; `#[path]` outside build scripts fails the check. Type resolution and field attribution follow
  A.0. Files stay under 400 lines each (facts, model, rules, checks, baseline, report).
- Rules file `crates/filemar-arch/rules.txt`: the limits, the crate edges, the layers per crate and allowed
  same-layer edges, the allowed statics and thread files with reasons, the exceptions with reasons, and the clean
  areas.
- Baseline file `crates/filemar-arch/baseline.txt`: one line per violation key with a count
  (`impl-outside  filemar::app::Root  crates/filemar/src/app/tab_bar.rs  9`). `check` fails on a key that is not in the
  baseline or whose count went up, and lists file and line. A count that went down is reported, so the baseline is
  lowered in the same commit.
- Clean areas: `clean filemar::list::selection` lines in the rules file. A violation inside a clean area fails even if
  the baseline has it, and a baseline line inside a clean area is an error. A migrated area is added here, so it
  stays clean.
- Starting state (M0, 1,179 baseline lines, total weight 7,288): `impl-outside` 248 lines (1,564 items),
  `open-field-use` 354 (900), `mixed-fields` 86, `static` 81, `open-object` 67, `pub-mod` 61 (core's nested `pub mod`s),
  `cycle` 54 levels (344 nodes), `thread` 52 files (71 starts), `edge` 47 (336 uses), `object-with-children` 40,
  `settings-write` 36 files (62), `type-fields` 33, `type-methods` 18, `crate-edge` 2 (`filemar-remote` → `filemar-core`
  and → `filemar-platform`; both go in M3/M4). A cycle is counted per level of the module tree with the level's own
  items as the node `self`, so a parent and a child that use each other are a cycle (A.5 counted the same way); the key
  is the level, the count the nodes in cycles, so a shrinking cycle lowers it and a new one raises it.
- What the check reads: every file reached through `mod` declarations from each target's root (`lib.rs`, `main.rs`;
  `filemar-i18n`'s binary is `filemar_i18n_bin`), not build scripts and not `3rdparty/`. A run takes about 0.6 s.

### Baseline accept log

`baseline --accept "<reason>"` takes findings whose keys changed (a type moved, a rule keys its findings differently,
new layers whose findings are fixed in the same commit). It refuses when the total count of any kind would rise, so it
never lets a finding through, and it appends a row here itself; the commit cell says `pending` until the hash is filled
in with the next update of this document. The first three uses came before the guard; `343eac60` raised `edge`, which
the guard now refuses. Those four uses, all planned to go in M3b:
- `terminal` → `copy_path` (1, `terminal::shell` names `PathStyle`) and `terminal` → `custom_commands` (1,
  `ShellInfo` splits its arguments with `split_args`): `terminal::shell` is launch configuration, not emulator, and
  moves into `launch` (as `ShellInfo`), where both are same-band uses.
- `terminal` → `launch` (2, `terminal::host` decodes the host and path of an OSC 7 folder report with
  `launch::percent_decode`): the emulator gets its own `%xx` decoder beside its OSC 7 parser. filemar-term depends
  only on filemar-i18n, and a 15-line pure function is no reason for an edge to fs or core.

| date | reason | totals that changed (count before → after, lines before → after) | commit |
|---|---|---|---|
| 2026-11-28 | M1f: core's modules get layers in the rules file (a rules change); the four new uses: `terminal` → `copy_path` 1, `terminal` → `custom_commands` 1, `terminal` → `launch` 2 (all go in M3b, above) | edge 336 → 340 (lines 47 → 50) | `343eac60` |
| 2026-11-28 | M1g: `open-field-use` counted per type instead of per type and file | cycle 327 → 312 (lines 53 → 46); object-with-children 362 → 361 (lines 33 → 32); open-field-use 900 → 900 (lines 354 → 35) | `296ac0ea` |
| 2026-11-28 | M1g: type findings keyed `crate::Name` (467 lines re-keyed), `open-field-use` within the type's context | cycle 312 → 302 (lines 46 → 43); object-with-children 361 → 355 (lines 32 → 31); open-field-use 900 → 209 (lines 35 → 22) | `f34406f4` |
| 2026-11-28 | M3a: the gettext catalog model moved from the i18n library into its binary (Catalog re-keyed) | static 80 → 78 (lines 80 → 78) | `c75b8729` |
| 2026-11-28 | M3c: the file system modules moved from core into filemar-fs; the same statics and thread places under the new crate's paths | crate-edge 2 → 1 (lines 2 → 1) | `0423de26` |
| 2026-11-28 | app/settings_notice.rs renamed to app/store_notice.rs (the cards of all stored files) | mixed-fields 388 → 387 (lines 70 → 70); open-object 277 → 276 (lines 46 → 46); settings-write 62 → 61 (lines 36 → 35) | `f2903c2b` |
| 2026-11-28 | M3d: the scene models moved from core into filemar-scenes; the same static under the new crate's path | keys only | `5f1303c7` |
| 2026-11-28 | M3f: fs's modules grouped into contexts moved datetime's, scan's and count's files, re-keying their static and thread findings | keys only | `84ff97c4` |
| 2026-11-28 | M4b: the platform's shared modules moved into common, re-keying the statics of failure, temp and thumbnail and temp's thread place | cycle 277 → 267 (lines 36 → 35) | `7c7aca05` |
| 2026-11-28 | M5-0c: the shelf's view moved into shelf_view and the session save into the runner's Process implementation | cycle 228 → 215 (lines 31 → 29); edge 182 → 0 (lines 19 → 0); settings-write 61 → 60 (lines 35 → 35) | `afc27aa0` |
| 2026-11-28 | M5-0e: commands became a facade over cmd, table and keymap; its statics moved with Command into table | cycle 208 → 201 (lines 29 → 26); object-with-children 338 → 337 (lines 26 → 25) | `19971134` |
| 2026-11-28 | M6f: the tab id counter NEXT_ID moved with Tab from tabs/mod.rs into tabs/tab.rs (same static, new key) | cycle 196 → 192 (lines 25 → 24); impl-outside 1464 → 1419 (lines 230 → 225); mixed-fields 250 → 214 (lines 60 → 57); object-with-children 321 → 299 (lines 23 → 21); open-field-use 136 → 54 (lines 10 → 6); open-object 229 → 186 (lines 41 → 37); type-fields 635 → 601 (lines 26 → 24); type-methods 1755 → 1691 (lines 16 → 15) | `7eb44013` |
| 2026-11-29 | M7b: nav.rs and budget.rs moved into list/browsing and receive_listing into browsing/read.rs, re-keying FileList's impls there | cycle 136 → 135 (lines 12 → 12); impl-outside 1361 → 1357 (lines 211 → 212); mixed-fields 78 → 77 (lines 31 → 30); object-with-children 248 → 247 (lines 13 → 13); type-fields 420 → 407 (lines 14 → 14); type-methods 1572 → 1568 (lines 12 → 12) | `f78db882` |
| 2026-11-29 | M7c: groups.rs moved into list/grouping, re-keying FileList's impl there | impl-outside 1357 → 1352 (lines 212 → 212); type-fields 407 → 402 (lines 14 → 14); type-methods 1568 → 1563 (lines 12 → 12) | `359e037f` |
| 2026-11-29 | M7d: the search box's files moved into list/finding, re-keying FileList's impls there | cycle 135 → 133 (lines 12 → 12); impl-outside 1352 → 1349 (lines 212 → 212); mixed-fields 77 → 62 (lines 30 → 28); object-with-children 247 → 243 (lines 13 → 13); type-fields 402 → 398 (lines 14 → 14); type-methods 1563 → 1560 (lines 12 → 12) | `c51390c1` |
| 2026-11-29 | M7e1: folder_sizes.rs and media.rs moved into list/annotations, re-keying FileList's impls there | cycle 133 → 132 (lines 12 → 12); impl-outside 1349 → 1342 (lines 212 → 212); object-with-children 243 → 242 (lines 13 → 13); type-fields 398 → 397 (lines 14 → 14); type-methods 1560 → 1553 (lines 12 → 12) | `d29fd247` |

### Lints

- Workspace `[workspace.lints]` with `lints.workspace = true` in every crate: rust `unreachable_pub = "warn"`; clippy
  `multiple_inherent_impl`, `partial_pub_fields`, `allow_attributes_without_reason`, `print_stderr` at `warn`.
- Clippy stays warning-free, so where a lint would fire on unmigrated code, that module gets a module-level
  `#![allow(clippy::multiple_inherent_impl, reason = "migrated in M7")]`; the migration step removes it.
  `unreachable_pub` is applied to the whole app crate at once in M5 (machine-applicable `pub` → `pub(crate)`), and to
  each library crate in its step.

## E. Migration plan

Order: leaves up. Each step is one or more commits; each commit builds, keeps behavior, passes fmt, clippy, the i18n
check and the architecture check, and lowers the baseline. Bugs found get their own commit; product decisions are
noted here, not built. The platform crate gets the Windows cross-check whenever it changes. Performance: hot paths
(sort, filter, paint, watcher batches) keep their data layout; parts are fields, not boxes; accessors are inlined.

| step | substeps (one commit each unless noted) | size | risk | leaves the baseline |
|---|---|---|---|---|
| M0 | `filemar-arch` crate on `syn` (facts, model, rules, checks, baseline, report); rules file; baseline; workspace lints with module allows; CLAUDE.md command list gets the check | M (~1.2k lines) | low | – |
| M1 | core cycles (plus the rename of core's `places` context to `navigation`): (a) `ViewMode`, `Column`, `IconSizes` to `settings::kinds` leaf used by `folder_view`/`zoom`, which take values instead of `Settings`; (b) `Files`, `FileIdentity`, `remove_entry` from `file_ops` to `vfs`; (c) `UndoEntry` built in `undo` from `OpOutcome` (no `file_ops→undo`); (d) `vfs::resolve` up into `file_ops` (`Sides`); (e) `RemotePath` into a `remote::url` leaf below `place`; archive names by extension into `place`; `NEEDS_HOST` into `remote`; (f) core's layers in the rules file (`edge` checked for core; `undo`, `job`, `tags` counted as application model, `folder_colors` as fs until the review of M1 moved it back; the `terminal` → `launch` edges stay for M3b); (g) the parent–child cycles inside core's modules: each `mod.rs` that defines items its children use becomes a facade over a leaf; (h) `places` with `history` and `sidebar` becomes the `navigation` context (`shelf` stays its own context, `stack` is a listing rule) | S–M | low | core `cycle`, `edge` |
| M2 | core objects: (a) `Term` → `Term`, `Screen`, `Grid`, `Parser`, `Modes`; (b) `Engine` → `Planner`, `Copier`, `Remover`, `ConflictAsk`; (c) `scape::Scene` (6 files), `Room`, `Row`, `ArchiveIndex`, `CursorShape` impls into their files; (d) core open objects (25) → private fields with methods (`Skyline`, `Player`, `Body`, `Camera`, `History`, `CompareResult`, …); (e) objects with children (15) into leaf files, facade `mod.rs`; `launch::Lookup` becomes the `LaunchLookup` port; (f) `pub mod` only for facades, `unreachable_pub` on core | L | medium (Term, Engine: a comparison harness each) | core: all kinds |
| M3 | crate splits, each mechanical with path renames and a string-literal comparison: (a) i18n runtime into filemar-i18n, the catalogs `git mv`'d to `crates/filemar-i18n/i18n/`, the tool's, scripts' and CLAUDE.md's paths updated, extractor and tool only in the binary target; (b) `terminal::shell` into `launch` (ends `terminal` → `copy_path`, `custom_commands`), the emulator's own `%xx` decoder for OSC 7 (ends `terminal` → `launch`), then filemar-term; (c) `cloud::server` addresses into `remote`, then filemar-fs with its ports; (d) filemar-scenes with its preferences records and `RootEntries`; core's `Settings`/`Session` embed the records; (e) ports: each port of B.1 checked against the crate and module that define it, what is not with its callers moves there; (f) fs's modules grouped into the contexts of B.2 (one mechanical commit: the move and every crate's import paths, string-literal comparison, fs's context layers in the rules file) | L (mechanical) | low–medium (build scripts, the catalogs' embedding) | `crate-edge` |
| M4 | platform: `common/`, no adapter → facade edge, `pub` minimal, statics with reasons; remote: same, and its edge to platform goes (the SSH agent comes in as remote's `AgentSocket` port, which the app wires to `network().ssh_agent()`) | S–M | low (Windows cross-check) | platform, remote |
| M5 | (0) first the app's module cycles (R2): the back edges of A.5 at the top level, then inside `app::app`, `app::ops`, `app::tabs` (the `app::list` cycle ends with M7); app base: (a) `pub` → `pub(crate)` crate-wide, `unreachable_pub` on; (b) back edges of L0/L1 (`anim→shared`, `theme→widgets`, `widgets→shared/commands`, `commands→widgets`, `notice→windows`); (c) `Shared` private fields, `settings()`/`change_settings()` (62 write sites, 177 reads); (d) direct thread spawns through `worker` (35 files); (e) `eprintln!` through `trace` | M (wide, mechanical) | low–medium | app L0–L1, `settings-write`, `thread` |
| M6 | services and feature UIs, one per commit: `ops` (`Operations`, `Task`), `icons`, `tabs` (`Tabs`, `TabBar`, `ClosedTabs`, `TabGroups`), `terminal`, `widgets::TextInput`, `widgets::PopupMenu`, `dialogs` (`Properties`, `SavedSearchDialog`, `BatchRename`), `prefs` (`SettingsDialog` and its pages), `preview`, `shelf`, `sidebar`, `nav`, `jobs`, `sync`, `update`, back edges of L2/L3 (`icons→app`, `drop→app`, `ops→list`, `compared→list`, `tabs→windows`, `watch→app`, …) | L | medium | app L2–L3 |
| M7 | the list: (h0) timing harness `filemar-timing` (below); (a0) the list's GPUI-free model (`Selection`, the shown order's rebuild, grouping input) into fs `listing::shown`, so the harness measures it; (a) `ListCore` → `Content`, `Shown`, `Viewport`, private fields (349 outside uses); (b) `Browsing`; (c) `Grouping`; (d) `Finding`; (e) `Annotations` with `ItemFacts`, `Marks`, `PlaceItems`, `VirtualItems`, `TagMasks`, `Summaries`, `FolderColors` (one commit per part); (f) `RenameEditor`; (g) `Interaction`; (h) `view_parts` (`ScanSlot`, `Glide`, `Picks`, `Hover`, `HitMap`, `DropState`); (i–p) one view per commit: library, calendar, space, metro, timeline, fps, scape, plat; (q) `FileList` facade, the `list` submodule cycle gone; (r) `compared::REGISTRY` and `remote_files`' `COPIES` revisited: with the list's parts holding a context, each becomes a GPUI global or stays an allowed static with its reason | XL | high: the hot paths (paint, sort, filter, watcher) and the indices' stamps; timing harness before and after each substep, a comparison harness for (a0), (a), (b), (c), (d) | `filemar::list` |
| M8 | the window: (a) `owner` column, `CommandTarget`, `WinCx`, `WindowRequest`, `Root::with_part`; then one part per commit, smallest first: `StatusBar`, `PreviewPart`, `ShelfPart`, `Palette`, `SearchUi`, `CompareSession`, `Terminals`, `ItemActions`, `DialogHost`, `Menus`, `Frame`, `NavPane`, `Navigator`, `Transfers`, `WindowLink`, `Workspace`; (y) the aggregates `Bars`, `SidePanes`, `Actions`; (z) `Root` composition, render, routing only | XL | high: command enablement, focus, menus | `filemar::app`, `windows`, `runner` |
| M9 | this document final; CLAUDE.md's structure sections replaced by a summary of B and C; one test plan section per area, ordered by risk | S | – | – |

M0 notes: the lints' allows sit in the top-level module files of the app (`migrated in M5`…`M8` by the module's step;
`print_stderr` everywhere `M5`) and at the crate roots of core (`M2`), platform and remote (`M4`); the Windows
cross-check of the platform crate is clean. Turning `dead_code` and `unused_imports` allows into reasons removed three
unused constants of `theme::metrics` and three unused re-exports of `list`; the other 15 allows got reasons. The four
core thread places (`archive::write_tar`, `file_ops::count`, `file_ops::job`, `search::content`) and platform's
`socket_serve`, `temp` and remote's `pool` stay in the baseline until their step decides whether they are pools
(allowed) or go through a worker.

M1 notes: core has no cycle between its top-level modules, and its layers are in the rules file. Facades over leaves
now: `launch`, `listing` (with `natural`, the name order and the key that must agree with it), `metro`, `place`
(`parsed`, `rules`), `saved_search`, `search` (`snippet` moved to `scan`), `timeline`, `undo` (`entry`, `stack`),
`update` (`release`), `vfs` (`entry`; the `Vfs` interface lives with `LocalFs`, which it names). Cycles left inside
core, each inside an object M2 reshapes: `archive` (`ArchiveIndex` and its cache, `tar` ↔ `extract`, `compress` ↔
`write_tar`; M2c), `compare_files` (`CompareResult`'s comparison methods use `collect` and `read`; M2d), `file_ops`
and `file_ops::engine` (`Engine`; M2b), `settings` (`Settings`' impl in `store`; M2c), `terminal` (`grid` ↔ `marks`;
M2a). The check changed on the way: R5 counts only objects with private fields; type findings are keyed
`crate::Name` when the name is unique in its crate (so moving a type keeps its line), `open-field-use` per type and
within the type's context (a leaf's parent); `baseline --accept` takes findings a rules or check change re-keys
(since the review after M1 it refuses a rising total and logs each use in part D).

M2 notes: (a) `Term` is the interface over `vtparse` and three parts it owns: `Screen` (primary and alternate `Grid`,
`Modes`, scroll region, tab stops, stamps), `Writer` (cursor, saved cursors, character sets, printing) and `Host` (title,
folder, replies); an `Emulator` borrows the three for one `feed` and dispatches the sequences. `Row`, `Grid` and `Marks`
have private fields, `reflow` works on rows only, the cell attribute flags are `Cell::BOLD` … instead of the nested
`attrs` module. `Term`'s `bell` flag (set by BEL, read nowhere) is gone. Found on the way: RIS (`ESC c`) also forgets
this computer's host names, so after `reset` a shell's folder report naming the host is ignored (fixed in its own
commit, `ec83bf6a`). (b) `file_ops` and `file_ops::engine` are facades: the request and outcome types are in `op`,
`run` in `run`, the generic count in `file_ops::totals` (which ended the `scan` ↔ `engine` cycle). `Engine`
(`transfer.rs`) coordinates one copy or move source by source and owns its parts: `ConflictAsk` (the handler and the
"for all" answer), `Planner` (the target folder's identity cache: into itself, the source's own folder) and `Copier`
(copying, and the record of what a move copied); `Pair` answers the stateless path questions (in the way, free name,
same item), `Cx` carries what every part reads. The plan's `Remover` is a function (`remove::remove_copied`): it has no
state of its own. Found on the way, in the progress display, each fixed in its own commit: a link moved by rename or
skipped in a conflict was booked with its target text's length as bytes, which the count gives a link on this
computer none of, so the bar passed its total (`9baa50fc`); a top-level source refused as a root or as a folder into
itself was not settled in the count, so the bar ended at 0 of its items (`c06d0e03`). Left as it is: the count thread
can read a source after the transfer has moved it away and count it as nothing, so a move's items can end above the
total; that is the parallel count's design (the first byte is copied at once), not a booking error.
(c) Each inherent impl is in its type's file. `Scene`'s foreign impls went to the types their files own:
`Hinterland::place` (behind), `Found::find` (found, now with private fields), `Step::take` (steps, its helpers
functions over `&Scene`), `route::leg`/`route::route` and `fsn::build` (functions; the FSN layout writes the scene's
geometry like the default layout). `Room::build` is `Style::lay_out`. `archive` is a facade over leaves (`path`,
`entry`, `index`, `write` for extraction's writing, `walk` for compression's source walk, `cache::open_cached` instead
of `ArchiveIndex::open_cached`), which ended its sibling cycles `extract` ↔ `tar` and `compress` ↔ `write_tar`.
`Settings` and all its methods are in `settings::record` (the rules' exceptions name that path now), `store` keeps
`ImportError`. (d) Objects got private fields with getters and, where a builder or a worker writes them, crate-internal
adders that keep their invariants (`Scene::add_road` computes the link and member ranges, `Room::add_door` marks the
door cell, `Tree::node_mut` changes values but not the name arena); `Camera` became a pose value (`turned`, `moved`).
Results read everywhere are records without setters: `OpOutcome` (errors through `OpError::at`), `ExtractResult`,
`CompareResult`, `FileItem` (its name offsets one crate-visible `NameText`, still 56 bytes, asserted at compile time),
the scan `Node` (12 fields, names one `NameSpan`, its flags `Node::LINK` …). Saved records with setters are exceptions
like `Settings`: `CloudSettings`, `Remembered`, `SectionLayout`; `History` and `RecentFolders` got private fields (the
serde format is the same). (e) Every core object that had child modules was moved into a leaf on the way (M2a–d);
`launch::Lookup` is the `LaunchLookup` port, which the app implements (`SystemLookup`). (f) Every nested `pub mod`
of core is private; each context's facade re-exports what other code uses, and other code names `context::Item`.
Names that would be unclear at the context level are re-exported under a longer one (`calendar::day_start`,
`scape::read_hinterland`, `scape::build_fsn`, `plat::BELL_SIZE`, `plat::check_reach`, `listing::apply_changes`,
`terminal::find_shell`, `update::verify_signature`, `timeline::floor_to_unit`, `space::IcicleFrame`, …). `cloud`,
`remote`, `space` and `tags` became facades over a leaf (`model`, `port`, `tree`, `tag`), since their children used
items of `mod.rs`. Core's lints are on (`unreachable_pub`, `multiple_inherent_impl`, `partial_pub_fields`,
`print_stderr`): the dead code they found is gone (`fps::ray::cast`, `listing::group::group`); clippy counts
`pub(crate)` beside `pub` as mixed, so 13 records got only `pub` fields (`NameText` and `NameSpan` are public types
with private fields); `store::load` kept its two `eprintln!` with an allow (core has no log; the app's `trace` is
above it) until the cleanup before M3. Left in core for M3/M4: the `terminal` → `launch`/`copy_path`/`custom_commands` edges (M3b), the remote
crate's edge to core (M4), the statics and thread places.

Before M3 (three cleanups, each its own commit): (1) nothing created `UndoEntry::Attributes`, and undo entries are
never saved (the `UndoStack` lives in memory only; neither it nor `UndoEntry` is serialized), so the variant, the
`Attributes` port with `AttrChange`/`AttrState`, `Platform::attributes` and both platform implementations are gone;
`undo::undo` takes the `TagStore` directly instead of a `Stores` pair, and Windows' `SETTABLE` moved into `files.rs`,
its only user. (2) The four `edge` uses `343eac60` accepted are listed in the accept log (part D) with the M3b
change that ends each. (3) `store::load` returns the value with its `Report` (the former `load_reporting`), and so do
`Session::load` and `MachineCache::load`; the app writes what was left out through `trace::load_report` (session,
machine cache, tag index, restart handoff), so core has no `eprintln!` and no `print_stderr` allow left.

M3 notes: (a) filemar-i18n's library is the runtime only (`runtime`: `Language`, `t`, `tn`, `fill`, `set_language`,
`language`, the macros `tf!`, `tn!`, `tr_mark!`; `plural`: `PluralRule`); every crate names it directly
(`filemar_i18n::t`, `filemar_i18n::tf!`, …), core has no `i18n` module and the platform crate no `tr_mark!` of its
own. The catalogs are in `crates/filemar-i18n/i18n/`, and the crate's `build.rs` (core has none now) checks and embeds
them. The gettext model (`src/gettext/`: `po`, `checks`) is declared by the tool binary and included by `build.rs`
through `#[path]`, with the plural rules; `gettext::problems` takes the `Plural-Forms` parser as a parameter, so the
gettext model never names the root it is included from (that was a root ↔ child cycle in both targets). The extractor
and the repository work (`src/tool/`) are binary-only; the extractor reads the runtime's sources but not `src/tool`
and `src/gettext`. The runtime's two statics are on the allow list. String literals of all crates before and after:
only the rewritten paths differ, no message id. A release build embeds the catalogs (German texts in the binary). The
tool now builds with the catalogs' check: a broken catalog stops `cargo run -p filemar-i18n` with the same problem
list `check` gives.
(b) `terminal::shell` is `launch::shell` (`ShellInfo`, `ShellFamily`, `CustomShell`, `cd_command`, `find_shell`,
`with_custom_shells`; the platform's shell area and the app name `launch` now); `launch` got a layer of its own between
`custom_commands` and `address`, since it now uses `custom_commands`. The emulator decodes the `%xx` of an OSC 7
report itself (`host::percent_decode`, a copy of `launch`'s, which is private again). With that, core's `terminal`
used nothing of core, and it is the crate filemar-term (its `mod.rs` the crate root, the children unchanged); it
takes `vtparse`, `unicode-width` and `unicode-normalization` along, which core no longer needs. Core does not
depend on filemar-term (session's `TerminalState` is a record of its own); the app does. String literals before and
after the crate move: identical.

Before M3c (two checks): (1) the translation workflow with the catalog check in the tool's build: a new id used in
code (also a plural one), then `update`, builds and adds it to `filemar.pot` and every `.po` with empty texts; `check`
names it as having no English text. The build checks only the catalogs (syntax, header, plural forms, placeholders),
never whether an id has a text, so the tool is not blocked by the problem it reports; nothing changed. (2) Unreadable
stores (settings, session, machine cache, tag index, restart handoff) all go through `store::load`: a file that cannot
be read, or values that cannot, give the defaults, and the file as it was is copied next to it with the extension
`.bad` (`settings.bad`) before anything is saved. For settings the user already sees a card naming the copy (or
saying that none could be made and the next save replaces the file), and an unreadable settings file is not saved at
start. The trace log named neither the copy nor any settings problem; `trace::load_report` now names the copy and is
called for settings too. Decided after M3c (2026-11-28): the session and the tag index get a card like the settings
(naming the `.bad` copy, or saying that none could be made); the machine cache (the UI font, looked up again) stays
in the trace log only. The cards are `shared::StoreNotice`s (one per store, each closed on its own, in
`app/store_notice.rs`); the tag index is read on its own thread and hands its report to the UI thread through a
oneshot channel (`shared::watch_tag_index`).
(c) `Scheme` and `ServerAddress` (with their parse errors) are `remote::address`; `cloud::server` keeps only
`RememberedServer`, the saved record. With that, `remote` used nothing above it, and the file system modules are the
crate filemar-fs, unchanged inside (`git mv`, `crate::` paths stay): `control`, `datetime`, `naming`, `paths`,
`place`, `media`, `stack`, `hash`, `listing`, `dir_reader`, `compare`, `disk_usage`, `folder_sizes`, `search`,
`vfs`, `remote`, `saved_search`, `file_ops`, `archive`, `compare_files`, `job_queue`, `rename`, and `ids` (the base
layer: rename's temporary names use it; core and the app take window, group and pair ids from it). The ports came
along: `DirReader`, `Files`, `Trash`, `PlaceRules`, `RemoteFs`, `RemoteHub`, `RemoteWriter` (and `Vfs`,
`ConflictHandler`); core keeps `TagStore`, `LaunchLookup`, `Favorites`, and `RootEntries` until M3d. fs takes the
archive, hash and file time crates, `regex`, `memchr` and `imagesize` along; core keeps `zip`, `flate2` and `sha2`
for the update package, `chrono` and `rayon` for the scenes. Six items core's remaining modules use became `pub`
(`day_start`, `local_day_start`, `sha256_file`, `FILES_PER_FOLDER`, `compare_files::unlink`, `file_ops::move_as`).
filemar-remote depends on fs instead of core (its `crate-edge` to core is gone); the platform crate on both. The
rules file has fs's layers (the former core bands 0 and 10–16, unchanged); the statics and thread places were
re-keyed by `baseline --accept`. String literals of all crates before and after: identical; the catalogs did not
change. Grouping fs's 23 modules into the contexts of B.2 (`path`, `listing`, `server`, `transfer`, `compare`,
`search`, `usage`), which changes every import path of fs's API, was left open here and is M3f (decided after M3c).
After (c): the notice cards for the session and the tag index (`f2903c2b`): `shared::StoreNotice` (store, title,
text) replaces `SettingsNotice`, one card per store in every window, each closed on its own (`app/store_notice.rs`,
renamed from `settings_notice.rs`; the rename re-keyed its `impl-outside` finding). `Shared`'s notices are private and
changed through `Shared::show_store_notice`/`close_store_notice`, so the card no longer writes `Shared` itself
(`settings-write` 62 → 61). The texts are one sentence for what happened per store and one shared sentence for the
copy (`app.store_file_kept`, `app.store_file_not_kept`), so a partly read file without a copy no longer says "kept as"
with an empty name.
(d) The eight scene contexts (`calendar`, `fps`, `library`, `metro`, `plat`, `scape`, `space`, `timeline`) are the
crate filemar-scenes, unchanged inside (`git mv`, `crate::` paths stay), with their saved preference records
(`FpsSettings`, `FpsKeys`, `PlatSettings`, `PlatKeys`, `Remembered`, `DateKind`, `TimeUnit`) and the `RootEntries` port.
They used nothing of core, only fs (`control`, `datetime`, `dir_reader`, `disk_usage`, `listing`, `paths`), so no item
changed its visibility. core depends on filemar-scenes (`Settings`, `Session` and `folder_view` name the records;
the saved formats are the same); `chrono` and `rayon` moved along, core no longer needs them. The app names
`filemar_scenes::…` in 107 files; the platform and remote crates do not use the scenes. The rules file has
filemar-scenes' two layers (the former core bands 30 and 31), the saved records' exceptions under the new paths, and
`baseline --accept` re-keyed `scape::scan::POOL`. String literals of all crates before and after: identical; the
catalogs did not change.
(e) The ports checked against their callers (B.1's table, each trait's definition and every `dyn`/`impl` use): every
port is defined in the crate that calls it, so nothing moved. core's own ports are `LaunchLookup` (`launch::resolve`,
implemented by the app's `SystemLookup`) and `TagStore` (`undo::revert`, implemented by the platform); fs's are
`DirReader`, `Files`, `Trash`, `PlaceRules`, `ConflictHandler`, `RemoteFs`, `RemoteWriter`, `RemoteHub`; scenes'
is `RootEntries`. core's `undo::revert` also calls fs's `Files`, which the table now names. core, fs and scenes do
not depend on the platform crate; remote does, only for the SSH agent (`agent.rs`), which M4 replaces by the
`AgentSocket` port. The platform crate's area traits are called only by the app and stay its API. No planned core
context `system` is left in this document or the rules file. Three allowed crate edges were no longer used and left
the rules file and B.1: core → term (since M3b), scenes → i18n and term → i18n (neither shows a text). The
platform → core edge stays: the platform implements `TagStore` and uses core's `launch`, `cloud`, `machine`, `store`
and `update` values in the area traits.
(f) fs's 23 modules are 12 contexts, each a facade over private children: `path` (`paths`, `naming`, `place`),
`listing` (with `datetime`, `dir_reader`, `stack`), `usage` (`disk_usage`, `folder_sizes`, `hash`, `media`), `server`
(the former `remote`), `transfer` (`file_ops`, `job_queue`), `compare` (with `compare_files` as `files`), `search`
(with `saved_search` as `saved`); `ids`, `control`, `vfs`, `archive`, `rename` stayed. The children are unchanged
inside but for their `crate::` paths. Names that would be unclear or clash at the context level are re-exported
under a longer one: `date_format`, `set_date_format`, `unix_now`, `date_pattern_valid`, `DATE_PATTERN_EXAMPLE`,
`stack_key`, `stack_leaders` (listing); `scan_usage`, `folder_sizes`, `read_media` (usage); `plan_queue`,
`queue_drives` (transfer); `compare_files`, `current_presence`, `CompareFile`, `CompareGroup`, `CompareSearch`,
`CompareHash` (compare; `compare_files::compare` clashed with the folder `compare`); `run_saved_search`, `SavedHit`,
`saved_by_name`, `saved_by_id`, `upsert_saved`, `saved_name_taken`, `suggest_saved_name` (search). The rules file
has fs's context layers instead of its module layers; `baseline --accept` re-keyed the static `datetime::CURRENT`,
`scan::LOCAL` and the thread place `count.rs` (683 findings before and after). Every crate's imports were rewritten
by a throwaway script over the `use` trees and the paths in code (237 files), then the comments naming the old
modules by hand; the Windows cross-check of the platform crate is clean. String literals of all crates before and
after: identical; the catalogs did not change.

M4 notes: (a) filemar-remote no longer depends on the platform crate. The SSH agent comes in through remote's
`AgentSocket` port (`connect() -> Box<dyn AgentStream>`, `AgentStream` = `Read + Write + Send`); the app implements it
as `shared::SystemAgent` over `network().ssh_agent()` (Linux `SSH_AUTH_SOCK`, Windows `\\.\pipe\openssh-ssh-agent`,
unchanged) and hands it to `Hub::use_agent` in `Shared::new`, before anything connects; logins before that, or with no
agent running, go on with the key files and the password as before. `Env` lost its `agent` flag (only the removed
tests turned it off) and is crate-internal like `Hub::new`. `Problem`, `problem` and `Login` are `login`, `Env` and
the error helpers `common`, so no module uses the crate root (that was the 5-node cycle); the pool's idle reaper is an
allowed thread place (closing an SSH connection waits for the server, so it stays off the runtime).
(b) The platform crate's layout of B.6. The adapters name what they use where it is defined (`crate::types::…`,
`crate::areas::…`, `crate::common::…`) instead of the root's re-exports. The temporary folder's system part
(`create_private`, `process_runs`, `is_own_folder`) is `common::temp_dir::TempRules`, implemented by each adapter's
`temp_folder::NativeTemp`; the app keeps `filemar_platform::temp::{dir, subfolder, remove}`. Each adapter's
`dir_reader::PLACE_RULES` replaces its calls of the facade's `place_rules()` and gives `Capabilities` its
`slash_share_lists`. App paths that changed: `failure::on_failure`, `image_util::decode`, `thumbnail::{is_image_ext,
image_thumbnail}` are `on_failure`, `decode_image`, `is_image_ext`, `image_thumbnail` at the root (three files).
(c) The adapters' inner cycles went by moving the shared helpers into leaves: Linux `read` (`read_regular`, used by
icons, desktop entries and folder programs), `spawn` (`spawn_detached`, shell ↔ terminal), `thumb_cache` (the cache's
names and `Thumb::MTime`, thumbnails ↔ thumbnailers), `clipboard::formats` (the file list formats the Wayland and X11
sides decode); Windows `hdrop` (the `CF_HDROP` and global memory helpers, clipboard ↔ drag & drop) and `dnd::effect`
(the drop effect conversions the drag source uses).
(d) The four lints are on in both crates (their `migrated in M4` allows are gone): `pub` is minimal (clippy's
`pub(crate)` fixes, applied on both targets), `AppInfo::exec` and `DesktopEntry::exec` became `pub` like their
records' other fields, and the twelve `eprintln!`s (watchers that did not start, the failure handler's fallback) go
through `common::diagnostic`, the one expected console write, with the same texts. platform and remote are clean
areas; neither has a baseline line left. Windows files changed beyond moved paths and visibility: `dir_reader.rs` and
`mod.rs` (the place rules constant), `temp_folder.rs` and `dnd/virtual_files.rs` (the temporary folder's port),
`clipboard.rs` and `dnd/mod.rs` with the new `hdrop.rs` and `dnd/effect.rs` (helpers moved out; `dnd/data.rs`,
`dnd/source.rs` and `dnd/wrap.rs` only import them from there), `netwatch.rs`, `drive_watch.rs` and
`areas_programs.rs` (console output through `diagnostic`); the Windows cross-check is clean after each substep. Test
plan: section 29.

M5 notes: the baseline went from 647 lines (weight 5,921) to 510 (5,366): `edge` 336 → 0, `cycle` 253 → 201,
`settings-write` 61 → 0, `thread` 66 → 5 (all outside the app), and `Shared`'s `type-fields`, `mixed-fields` and
`open-object` lines are gone. The app's modules without findings are clean areas in the rules file (`format`,
`glyphs`, `persist`, `worker`, `shared`, `network`, `places`, `watch`, `launch`, `shelf`, `windows`).
(0) The app's top-level cycle of 35 modules is gone and every app module uses only lower layers or listed same-layer
edges (B.4 as built). Changes against the plan: the window registry (`Windows`, `WindowInfo` with a type-erased
`AnyWindowHandle`, `TabBundle`, `GroupInfo`, `GroupCmd`, `PeerWindow`) is the L2 service `window_list` with the
`Process` port; `windows` (L5) keeps opening windows, the session's windows and the window side of the lower
services' callbacks, `runner::link::ThisProcess` implements `Process`. The shelf is split into its items (`shelf`,
L2) and its view (`shelf_view`, L3, reaching its window through `ShelfWindow`). `widgets` keeps using `commands`
(it matches keys as `commands::key::Key`, the one key mechanism) as an allowed same-layer edge instead of getting
shortcut texts as parameters; `commands` no longer uses `widgets` (menu folding is `widgets::menu_fold`). Moved
down: `list::format` is the L0 module `format` (with `folder_title`), `Repaint` and `repaint_waker` are `worker`'s,
`materialize`, `start_folder` and `disconnect` are `remote_files`'s, `takes_items` is `archive`'s,
`current_volumes` and `update_settings` are `shared`'s, `fixed_use` is `commands::keymap`'s, the build number is the
about page's. Order of effects that changed: a quit asked from the tray or after the last window (operations
running) opens the question in a deferred call that reads the running count then instead of when asked (same
frame); the lower services' callbacks run inside the same update as before. Inner cycles: `app` 26 → 21 (the 20
children left are `Root`'s parts and the files with `impl Root` that use them; they end with M8), `ops` 7 → 5
(`Operations`' impls in `history`, `queue`, `visible`; M6), `tabs` 4 unchanged (`Tabs`' impl in `session`, the bar
state knowing `Tabs`; M6), `list` (M7); among the base modules `commands` (a facade over `cmd`, `table`, `keymap`;
`Command::shortcut_label` is `keymap::shortcut_label`, `Cmd::acts_on_items` is `Command::acts_on_items`), `anim`
(the looping indicator joined `anim.rs`) and `theme::palettes` (the table is associated constants) have none left;
`widgets` (`TextInput`'s files) and `widgets::menu` (`PopupMenu`'s view) end with their objects in M6.
(a) Every item and field of the app crate is `pub(crate)` (`cargo fix` with `unreachable_pub`, the fields and items
the lint did not flag by a script), and `unreachable_pub` is on for the app.
(c) `Shared`'s fields are private: `settings()`, `session()`, `settings_version()`, `locations()`, `config_dir()`,
`update()`, `network()`, `tag_index()`, `is_separate()`, `system_language()`. The 61 `update_global::<Shared` sites
outside `shared.rs` and the 44 calls of the settings window's `update_settings` were checked one by one: settings
writes became `Shared::change_settings` (or `change_settings_if` where the old code saved only after a real change),
session writes `Shared::change_session`. Writers that fire often: the navigation pane's and the preview's zoom
(Ctrl+wheel, Ctrl+Plus/Minus) wrote the file once per step; the column, shelf and metro board drags write once at
the end; the settings window's sliders commit on release and its typed fields wait 300 ms; the window geometry and
tab changes go through the session's 1.5 s schedule. How saving works now: `change_settings` changes the settings,
applies what follows from them (language and dates, shortcuts, sync pair folders, update checks) and bumps the
version on the UI thread, then schedules one save 500 ms later; changes until then join it; the save hands one
clone to the `save-settings` thread, which writes only the newest state it has; the exit writes what is pending.
Restart as administrator and installing an update wrote the session on the UI thread before starting the new
process; the session (and for an update the program swap) is now written on a worker, and the new process starts
when it is done. `Shared::session_dirty` and `Shared::tray` were written but never read: gone. Left on the UI
thread: the machine cache's first write before the event loop runs.
(d) The app's 61 thread starts go through `worker`: `start` (the handle back; for threads whose failure the caller
handles or ignores, as before), `spawn` (a failure is told), `service` for the long-lived ones (`save-settings`,
`save-session`, `tag-index`, `watch`, `network-monitor`, `update-check`, `peer-requests`, `preview`, `remote-edits`,
`tags`, `media-info`, the icon and thumbnail workers, a shell's `terminal`, `terminal-read`, `terminal-write`).
Every name stayed; no thread had its own stack size or priority, so all keep the defaults. Different from before:
three threads had no name and now have one (`rsync-output`, `rsync-errors`, `open-file`), and where they panicked
when the thread could not start, an rsync run now fails with the reason and the palette's file opening tells the
user. The exit watchdog stays in `trace` (an allowed thread place: `trace` is below `worker`).
(e) `trace::log` is the app's one console write (also into the `FILEMAR_TRACE` log); the app's eight `eprintln!`s go
through it with the same texts, and the platform's `common::diagnostic` forwards to the `DiagnosticSink`
(`filemar_platform::log_to`) that `main` installs right after `trace::init` (`trace::PlatformLog`); before that it
writes to the console. The sink is held in the platform's existing failure static, so no static was added. Left
open: the base modules' statics (UI-thread state and render caches such as `anim::SOFTWARE`, `theme::UI_FONT`,
`widgets::focus::REVEAL`) stay in the baseline; by the rules they would become GPUI globals, which no step plans
yet. Test plan: section 30.

M6 notes:
(a) `keys` (L0) holds `Key`, `Modifiers` and `KeyboardShortcut`; the shortcut notation of the settings file is
`KeyboardShortcut::notation` and `KeyboardShortcut::parse` (were `commands::keymap::format` and `parse`); the
translated labels stay in `commands::keymap`. Menu folding (`submenu`, `fold`) is the L2 module `command_menu`, since
it joins the registry and the menu widget; inside `app` it would have joined `Root`'s cycle. The rules file has no
same-layer edge in L1 any more.
(b) The base modules' 21 statics are on the rules file's allow list, each with its thread: the UI-thread-only caches
read in paint code without a context (`anim::SOFTWARE`, `PROBED`, `START`, `theme::UI_FONT`, `theme::mono::FAMILY`,
`theme::palettes::SYSTEM_ACCENT`, the command table's `TRASH_NAME` and `UNAVAILABLE`), the UI thread's thread-locals
(`anim::PENDING`, `allocator::LAST_ACTIVITY`, `RELEASE_PENDING`, `widgets::focus::REVEAL`, `widgets::wheel_zoom::REST`),
the constant command tables (`COMMANDS`, `ALIASES`, `MISSING`, `INDEX`), the global allocator, and the two that other
threads use by design, set once at the start: `trace::TRACE` (written by every thread that logs) and `notice::SENDER`
(used by every worker that tells the user something). Checked one by one: every write happens on the UI thread
(`SYSTEM_ACCENT` in the accent worker's `done`, which runs there; `START` and `FAMILY` initialized by paint code),
so none needed another design. The theme color records had a private `dark` and metro's a private `lines`; both
carried an invariant (`dark` had to match the palette every other field came from, `lines[2]` had to be `ink`), so
they were not made public: the records hold what `dark` decided instead, computed in `new` (the file and book colors
by class, the timeline's segment colors, star strength, streak color, flash peak and window halo, the landscape's age
lightness), and metro's `line` computes a line's color from the constants. The records are plain now; `allocator`, `anim`, `commands`, `command_menu`, `keys`, `notice`,
`theme` and `trace` are clean areas, of the base modules only `widgets` is left (`TextInput`, `PopupMenu`, `Pen`).
(c) The platform's failure static, which also holds the log sink since M5e, is `failure::FAILURE_AND_LOG` (type
`Outlets`, a doc comment on each field), so its name says both.
(d) `ops`: `Operations` (the global: start, queue, poll, card actions; 29 methods, 7 fields, in `operations.rs`)
routes to `TaskList` (the operations in order with the counts, the overall bar and status line, and which window
shows which card; the old `visible.rs` logic), `OpHistory` (the jobs view's records) and `Handover` (undo entries,
refused messages, moved items and changed folders for the windows: `ops.handover()`, `ops.handover_mut()`). `Task`
(29 fields → 11) owns `TaskProgress` (counters, snapshot, rate, bar, start and end), `TaskConflicts` (requests, the
pending conflict with its comparison), `TaskCard` (window, wanted since, shown once, error list open) and an `Ended`
record (outcome and error texts); its texts are the `TaskText` record. `Waiting` and `PendingConflict` have private
fields. `mod.rs` is a facade (re-exports and the free functions `init`, `start`, `start_transfer`, `start_job`,
`expire`); the poll task's `Wake` and interval are `ops::poll`, so the children no longer use their parent's items and
the inner cycle of 5 is gone. The progress bars' two UI-thread statics are on the allow list; `ops` is a clean area.
Order of effects that changed: the poll task's receiver comes from `Operations::new` instead of an `update_global`
right after `set_global`, so the start sends one global notification less (before any operation exists); a task's
"took long, show the card" check runs before its poll instead of after it (only a task that ends in that poll
differs, and its end sets the wanted card anew, so the result is the same). Test plan: section 31.
(e) `icons`: `Icons` (the global: lookups, type names, the lists and windows to notify; 7 fields) routes to `Images`
(the slots by key with the pixel budgets, eviction and the evicted images the windows still hold) and `Pool` (the icon
and thumbnail queues with their threads, the live folder generations, the results); the keys' kinds and hashing are the
leaf `icons::key`; `mod.rs` is a facade. No order of effects changed. `icons` is a clean area.
(f) `tabs`, design (2026-11-28). The rule: an operation belongs to the smallest owner that holds every part it
changes; reading another part is passed in, not owned. An owner over 30 methods is split by use case (a use case is a
type that works through its owner's methods), not by moving a workflow to whichever part holds some of its data. All
objects are in leaf files with private fields; `mod.rs` is a facade.
- `Tab` (`tab.rs`): one tab's folder (`Place`), history, terminals, saved rest, its id, and – written only inside
  `tabs` – its group and pin, which are the strip's order data. What the tab shows once it was shown (the list or the
  jobs view, a compare result it holds, the item to select) is `TabContent` (`content.rs`), so `Tab` stays under the
  field limit. The split fields leave `Tab` (below).
- `Group` (`group.rs`) stays a record (id, name, color, collapsed, the place it last stood at): its invariants (an
  empty group is never collapsed, the place is the one recorded at the last normalize) are kept by `TabGroups`
  (`groups.rs`), the object that holds the groups and hands out only shared references. `TabGroups`: find, order of
  insertion, push a new group in the next free color, rename, recolor, collapse flag, record places, remove, keep.
- `TabStrip` (`strip.rs`): the order of the tabs, the active tab and the groups (`TabGroups`; group membership is
  part of the order), the new-tab position setting and its own changed flag. Reading (tabs, active tab, position,
  group of a tab, a group's span and members, pinned count), access to a tab for its own state (history,
  terminals, content), and the order operations: activate, open, insert, remove, move, take out, pin, set the
  group of tabs, normalize (pinned first, members together, split views side by side and in one group, the groups'
  places recorded). Operations that need to know which tabs form a split view take `&SplitViews` as a read-only
  argument; they never change it.
- `Grouping` (`grouping.rs`): the group use cases over `&mut TabStrip` and `&SplitViews` (new group, new empty group,
  add to a group, remove from a group, open in a group, ungroup, keep only some groups, collapse, reorder, move a group,
  a group made by a drop), because `TabStrip` with them would have about 45 methods. `GroupPlaces` (`places.rs`), a
  read-only view over the same two, answers where groups stand (the slot of a group without tabs, a chip's slot, the
  groups in bar order, what a group moves past, the group list for other windows).
- `SplitViews` (`split.rs`): which tabs form a split view and the width share of each; by tab id, so moving tabs
  never breaks it. It answers which half a tab is in, its partner, the active tab's partner. It is a part of its own
  until the workspace (M8) takes it over. The `split` and `split_ratio` fields of `Tab` move here; after the strip
  dropped or pinned a tab, `SplitViews::prune` ends the pairs that lost a half.
- `ClosedTabs` (`closed.rs`): the closed tabs (at most 25) with their place and group; `push`, `reopen` (hands back
  the latest), `can_reopen`.
- `TabBar` (`bar.rs`): layout and animation (the slots by key, the computed frame: items, units, chip widths, the
  ghost), scrolling, pointer state (hovered, frozen width, spring-loaded tab, suppressed click) and the drag state
  (`Pending`, `Drag` with private fields, incoming tabs from another window). It reads the strip and the split views
  for its layout. A finished drag in the bar becomes a `DropRequest` (tabs `ids` to slot `to`, or onto tab `t` for a
  new group, the group a single tab lands in, the split half dragged alone) which `Tabs` runs; the bar itself never
  changes the order.
- `Tabs` (`window_tabs.rs`): the coordinator of one window's tabs, holding `TabStrip`, `SplitViews`, `ClosedTabs`,
  `TabBar`, the tab-level changed flag (terminals, navigation) and the close confirmation setting. Its methods are
  exactly the operations that change more than one part: open (the strip, the split views' prune), close and close
  many (strip, split views, closed tabs), reopen (closed tabs, strip), pin (strip, prune), split and pair (strip and
  split views), separate, the split ratio, running a drop request (strip, split views), taking and inserting a bundle
  (strip, split views, groups), plus access to the parts and `take_changed` (any part changed).
- `session.rs`: conversion functions between the saved records (`TabState`, `TabGroup`, `TabBundle`) and the objects:
  a tab's state (its split ratio from `SplitViews`), states of a run of tabs with the split flags, tabs and split
  links from states, a bundle from `&Tabs`. No methods that reach into every part.
- `menu.rs` keeps `TabCmd` and `apply`, the dispatcher that calls the right owner for each command.
Changes in behavior: none intended. The ratio belongs to a pair instead of its left tab, so a pair whose halves swap
sides keeps its ratio; a tab outside a split view is saved with the default ratio instead of one left over from an
earlier pair (the value is not read).
As built (`tabs`, M6f): the design above, with three leaf modules that end the module cycles inside `tabs` (it had
one of 4 modules, the first build three of 8): `order` (where a tab stands, the pinned count and a group's span over a
slice of tabs; `TabStrip` answers through them), `geometry` (the bar's `Strip`, `Kind`, `Item` and the drop `Unit`,
shared by `bar_layout`, `motion` and `drag`) and `records` (a tab's `TabState` and back; `session` keeps only the
bundle of a whole `Tabs`). `SplitViews` and `GroupPlaces` read the order as `&[Tab]` (with the groups and the active
index where they need them) instead of `&TabStrip`, so neither depends on the strip; "the active tab's other half" is
`Tabs::other_half` (the coordinator owns both parts it reads; until M8 moves it to the workspace). Sizes: `Tabs` 30
methods, 6 fields; `TabBar` 28 and 11; `Tab` 27 and 8; `TabStrip` 27 and 5; no file over 400 lines. The bar's
layout is a `BarFrame` record (items, units, chip widths, ghost, strip, tab width, the tab dropped onto), read through
`TabBar::frame`; the tab bar's elements borrow its items instead of taking and returning the buffer. The tab id
counter `NEXT_ID` first moved with `Tab` into `tabs/tab.rs` as a baseline finding; afterwards (`7637c4ad`) tabs take
their ids from fs's `ids` context (`ids::next_number`, a `u64` from the same process-wide counter as `ids::new_id`,
never 0), which keeps them unique across the windows of the process, so the static is gone and `tabs` is a clean
area. Order of effects that changed: renaming or recoloring a group that does not exist marks the tabs changed (one
more session save, nothing else); the "pointer over the bar" flag, which was written and never read, is gone.
Test plan: section 31.
(g) `terminal`, design (2026-11-28). `TermSession` (13 fields, 33 methods in two files) is split into the shell
process, the view state and the entity that joins them; the module cycle (`io` ↔ `mod` ↔ `view`) ends because each
part is a leaf file and `mod.rs` a facade.
- `io` (leaf): the shell's threads as now (`Ctl`, `IoShared`, `lock`, `start`, `fail`) and `Wake`, which moves here so
  `io` no longer uses its parent.
- `Shell` (`shell.rs`, no GPUI): the shell id and its resolved `ShellInfo`, the start folder, the emulator, the I/O
  state, the channel to the threads and the wake. Start once (`ensure_started`), write, resize, follow a folder
  (`cd`), restart (ends the shell, a new emulator; it starts again when next shown), end on drop; reads: started,
  exited, title, shell name and id, folder, modes, the locked emulator. `home_folder` and the emulator's
  construction move here.
- `TermView` (`view.rs`, no GPUI context): what the view shows of the emulator and how pointer and keys move it:
  scroll back, selection, the pointer gesture (`Gesture`: select by cell, word or line, drag anchor, the button held
  for mouse reporting, the last reported cell, the wheel's fraction), the grid's origin, cell size and the size last
  sent to the shell, the input method's composed text, and the rows' paint cache. Its methods take the emulator and
  return the bytes for the shell, so they need no session: typed input (follow the output, end the selection), page
  through the history, press, drag, release, hover, wheel, selected text, clear, the cell under a point.
- `input` (leaf): GPUI keys and buttons to terminal input: `reserved` (the window's shortcuts) and `key_action` (copy,
  paste, page, bytes, text that arrives through the input handler, or nothing), modifiers and buttons.
- `TermSession` (`session.rs`): the entity: id, `Shell`, `TermView`, focus handle, the title and exit state last
  reported, the output pump. Its methods are the GPUI handlers (keys, mouse, wheel, the drag tracker), copy and
  paste through the clipboard, restart and clear history (shell and view), and access to the parts (`shell`,
  `shell_mut`, `view`, `view_mut`, `focus_handle`, `id`). `Render` and `TerminalElement` (prepaint, paint, the frame)
  are `element.rs`, the rows' shaping `rows.rs`, the input handler `ime.rs` (trait impls).
- `parked.rs`: the `Parked` global with `park`, `unpark`, `end_parked`.
- `TabTerminals` (`tab.rs`): private fields; methods for what the window reads and does: the sessions, the active
  index and activating one, below or beside, hidden, shell tab, the ratio and the divider drag (start, move – the
  ratio arithmetic from `app/terminal.rs` moves here –, end, dragging, the bounds cell the canvas fills), plus add,
  remove, remove exited, save, park, restore as now.
- Session ids come from fs's `ids::next_number` like tab ids (never 0, which a saved `live` uses for "no parked
  shell"); the static `NEXT_ID` goes. The module's lint allow goes; `terminal` becomes a clean area.
Changes in behavior: none intended. The shell is ended when the session's `Shell` is dropped instead of first thing
in the session's drop (the same `Kill` message; nothing observes the order). Root's shell commands
(`app/terminal.rs`, `app/terminal_actions.rs`) stay for M8's `Terminals` part; they only switch to the methods.
Comparison harness: a throwaway program in two worktrees (before and after) with GPUI's test context (its
`test-support` feature only there), a test window and a session whose shell channel the harness reads: the same
generated emulator content (history, wide characters, the mouse, alternate screen and bracketed paste modes) and
event sequences (keys with modifiers, presses with click counts, drags, releases, hovers, wheels in lines and
pixels, copy, paste, input method text, clear, restart, follow) into both; per step the bytes and messages for the
shell, the view state, the clipboard and the session's reads; also the tab terminals' operations. Outputs compared
byte for byte.
As built (`terminal`, M6g): the design above. `TermView`'s methods take the GPUI event and the locked emulator and
say what happened (`Press`, `Drag`, the bytes for the shell); `input::key_action` says what a key does
(`KeyAction`); the session's handlers write the bytes and notify. `element.rs` holds `Render` and `TerminalElement`,
`rows.rs` the rows' cache (`RowCaches`: the rows with what they were shaped for; `RowCache` read through `bgs` and
`texts`), `parked.rs` the parked sessions. `IoShared`'s flags are private (`ended`, `failed`), and the terminal's
`Colors` is a plain record (every field computed in `new`, like the theme's color records in (b)). The divider's drag
stored the ratio and the pointer at its start and never read them: `TabTerminals` keeps a `dragging` flag, and the
ratio arithmetic is `TabTerminals::drag_to`. Sizes: `TermSession` 6 fields, 22 methods; `TermView` 8 and 24; `Shell`
7 and 15; `TabTerminals` 8 and 22; no file over 300 lines. Order of effects that changed: an event locks the emulator
once instead of once per read, so the reader thread can no longer change the grid between two reads of one event;
the shell is ended when `Shell` drops (as designed). `terminal` is a clean area. Test plan: section 31.
After (g): fs's `ids::COUNTER` is on the rules file's allow list (a process-wide atomic id source with no state
beyond the next number, needed by worker code such as rename's temporary names and by the tab and terminal ids), so
its baseline finding is gone.
Lock scope (after (g)): the UI thread held the emulator's lock while it built a frame, text shaping included (before
(g) as well), so the shell's reader thread waited for the shaping. A frame now copies only the rows that changed since
the last frame out of the locked emulator (`RowCaches::copy_changed`; `Row::clone_from` keeps each copy's
allocation), with the selected columns and the cursor's cell, and shapes after the lock is released
(`RowCaches::shape_copied`); the input handlers lock only to read. Measured in a release build with a throwaway
harness: a real shell in a PTY, 160 × 45 cells, the frame built with the real text system at 60 Hz or back to back
(the worst case); median of 3 runs on the Linux machine; "wait": the reader's total wait for the lock, and its longest:

| case | before (g) `dd968dc5^` | after (g) `dd968dc5` | shorter lock |
|---|---|---|---|
| `cat` 200 MB, 60 Hz | 4.17 s, wait 465 ms (max 7.3) | 4.15 s, wait 459 ms (max 6.8) | 3.74 s, wait 2.6 ms (max 0.04) |
| `yes \| head -n 20000000`, 60 Hz | 6.01 s, wait 78 ms | 5.97 s, wait 73 ms | 6.01 s, wait 21 ms |
| `cat` 20 MB, frames back to back | 4.96 s, wait 4,450 ms | 4.64 s, wait 4,167 ms | 0.36 s, wait 0.7 ms |
| `yes \| head -n 2000000`, back to back | 0.66 s, wait 106 ms | 0.66 s, wait 117 ms | 0.60 s, wait 5 ms |

(g) itself did not change the throughput; the `yes` runs are bound by the PTY. A frame of the `cat` run takes 2.5 ms
instead of 2.0 ms: the UI thread now waits for the reader's current feed (at most one 64 KB read) instead of the other
way round. The M6g comparison harness, run again with the real text system on `dd968dc5` and on the change: 4,837
frames and every other output identical (83 MB).
The lock change `08b46f32` does not build on its own: it took the text field's four files to new paths without the
module change; `7feda893` moves them back. A `git bisect` over M6 skips it (`git bisect skip`).
(h) `widgets::TextInput`, design (2026-11-28). `TextInput` (17 fields, 15 of them open to `widgets`; 44 methods in
two files, 6 of them in `text_area.rs`) is split into the text model, the state painting leaves behind, the
multi-line state and the entity that joins them; the module cycle (`text_area` ↔ `text_element` ↔ `text_input`) ends
because `widgets::text_input` becomes a directory of leaf files with a facade `mod.rs` (it re-exports `TextInput`,
`InputEvent` and `FieldOptions`, all that other modules use).
- `history.rs` (was `text_history.rs`, unchanged): `History`, `Snapshot`, `Edit`.
- `Selection` (`selection.rs`, no GPUI): the selected byte range and which end the caret is at; the caret, collapse to
  an offset, extend to an offset (turning around when it passes the anchor), set a range.
- `EditBuffer` (`buffer.rs`, no GPUI): the text, its `Selection`, the input method's marked range and the `History`.
  Reads (text, selection, caret, marked range, `char_floor`, grapheme and word boundaries, UTF-16 conversions) and
  the changes, each saying what it changed so the entity emits and notifies: set the text (clears the history),
  select a clamped range, move or extend the caret (ends the history step), `edit` (one undo step) and `replace` (no
  step, for a composition that was a step since it began), delete towards an offset, undo and redo, and the input
  method's marked replace.
- `lines.rs` (leaf, no GPUI): the line arithmetic of a multi-line field (`line_at`, `row_of`, `line_range`).
- `Area` (`area.rs`): a multi-line field's rows, scroll handle, the goal column of Up / Down and what was last
  scrolled into view, private; the moves by lines, the offset under the pointer and the bounds of a range for the
  input method are its methods, taking the `EditBuffer` and `Painted` they read and the window they measure with.
- `Painted` (`painted.rs`): what the last paint left for the pointer and the input method – the shaped line, the
  field's bounds, the horizontal scroll and whether the field had the focus – with the index under a point and the
  bounds of a range of a one-line field.
- `FieldOptions` (`options.rs`): a plain record (forward keys, masked, owner pastes) that owners set through
  `TextInput::options_mut` instead of writing the entity's fields.
- `keys.rs` (no GPUI context): `key_action` says what a key does in a field (`KeyAction`: move or extend the caret,
  delete, select all, copy, cut, paste, undo or redo, a new line, lines up or down, an event for the owner, or
  nothing), like the terminal's `input::key_action`; the entity applies it.
- `TextInput` (`input.rs`): the entity: focus, placeholder, `EditBuffer`, `Painted`, `Option<Area>`, `FieldOptions`,
  the name being renamed (F2 cycling) and the pointer's selecting flag. Its methods are the owners' API (create,
  placeholder, multi-line, text, set text, select, set name, next name part, select all, selection, insert pasted,
  focus, rows, options) and the GPUI handlers (keys, mouse, clipboard), and every buffer change goes through one
  method that emits `Changed` and notifies when the buffer says the text changed.
- `element.rs` (`TextElement` and `Render`), `area_element.rs` (`AreaElement`), `ime.rs` (`EntityInputHandler`):
  trait impls reading through the parts' methods.
Changes in behavior: none intended.
Comparison harness: a throwaway program in a worktree (before and after) with GPUI's test context, a real text system
and a test window: fields of each kind (one line, masked, forwarding keys, owner pastes, multi-line with 1–6 rows,
F2 name cycling) get random steps – keys with modifiers (every key the field or its area handles, others that bubble),
typed text and input method compositions through the input handler (with UTF-16 ranges, emoji, combining marks and
CJK), presses with click counts, drags and releases at points inside and outside, clipboard contents, `set_text`,
`select`, `set_name`, `next_name_part`, `insert_pasted`, focus changes and frames (prepaint and paint at random
widths); after each step the text, selection and direction, marked range, horizontal scroll, the area's goal,
reveal and scroll offset, the history (undo and redo stacks), the events emitted, the clipboard and what the input
handler answers. Outputs compared byte for byte.
As built (`widgets::TextInput`, M6h): the design above. `TextInput` has 8 fields and 28 methods, `EditBuffer` 4 and
26, `Area` 4 and 10, `Painted` 4 and 9, `Selection` 2 and 8; no file over 310 lines. The elements and the input
handler read through `TextInput::parts` (a `FieldParts` record of shared references) and change the parts through
`parts_mut` (the buffer, `Painted`, the area); the module re-exports only `TextInput` and `InputEvent`, since owners
reach `FieldOptions` through `options_mut` without naming it (number field, palette, address bar, search and filter
fields, the server dialog's password). What a key, the pointer and the input handler do is unchanged, including the
order of emitting and redrawing. `widgets` has no module cycle any more; it is not a clean area yet (`PopupMenu`,
`Pen`). Test plan: section 31.
(i) `widgets::PopupMenu`, design (2026-11-28). The menu (12 fields, 15 methods, one of them in `view.rs`) stays one
object: its fields are one state machine (highlight, open submenu, the pointer, the hover delay, choose on
release). Its findings are structural – `mod.rs` holds the object and child modules, `view.rs` adds a method, and
`mod` ↔ `view` form a cycle – so the step moves code, it does not split state.
- `popup.rs` (leaf over `entry`): `MenuEvent` and `PopupMenu` with private fields, as now, plus the handlers the rows
  call: `hover`, `choose`, `open_sub` (made visible to the module), `pointer_over` (the pointer entered or left the
  menu), `press` (a press inside ends choose on release), `release` (the press that opened the menu was released over
  an item: it chooses once), `press_outside` (dismissed unless a submenu is open), and one read accessor `look`
  returning a `MenuLook` record (entries, focus, highlighted entry, open submenu, widths, scroll handle) for the view.
- `view.rs`: `Render` (a trait impl) and the rows; the method `entry` becomes a free function over `MenuLook`. The
  rows' listeners call the handlers above instead of writing the fields.
- `entry.rs` unchanged; `mod.rs` a facade re-exporting `MenuEntry`, `prune`, `MenuEvent`, `PopupMenu`, `overlay`.
Changes in behavior: none intended.
Comparison harness: a throwaway program in a worktree (before and after) with GPUI's test context, a real text system
and a test window showing the menu through `overlay`: generated menus (items enabled or not, checks, partial,
dots, notes, bold, indent, current, headers with and without a color, separators, submenus up to three deep, middle
actions, tooltips), opened plain, as a menu of the menu bar, or to choose on release, with a size limit or none;
random steps through the window's real event dispatch: keys (Up, Down, Home, End, Page Up / Down, Enter, Space,
Left, Right, Esc, Tab, others), pointer moves, presses, releases, clicks and middle clicks at points inside and
outside the menus, time advanced past or short of the hover delay, frames; after each step the events each menu
emitted, the actions that ran, the highlighted entry, the chain of open submenus, which menu has the focus, the
pointer-inside and choose-on-release flags. Outputs compared byte for byte.
As built (`widgets::PopupMenu`, M6i): the design above; `PopupMenu` has 12 fields and 19 methods, `popup.rs` 301
lines, `view.rs` 208, `mod.rs` 18. The rows are built by the free function `row_of` over `MenuLook`. Order of effects:
unchanged (the handlers do what the listeners did, in the same order). `widgets::menu` has no module cycle any more;
of `widgets` only `Pen` (an open object with three public fields) is left in the baseline. Test plan: section 31.
After (i): `widgets::Pen` is a painting tool that holds the window it paints into, so it is an object with private
fields, not a record; the icons that changed the stroke width by writing `width` call `set_width` (center and color
were only read inside). `widgets` has no findings and is a clean area, like every base module now.
(j) `dialogs`, design (2026-11-28). Findings: the module cycle of 6 (`mod` ↔ `properties` over `pump` and
`DialogEvent`, `disk_usage` ↔ `treemap` over `MapLayout`, `props_details` ↔ `props_view` over `row`), the cycle of 2
inside `properties` (`mode` adds methods to `Properties`), and four open objects: `Properties` (14 fields, `Page` 13
of them mixed), `SavedSearchDialog` (22 fields, all open to `dialogs`), `BatchRename` (14 fields, `options` and
`running` open to the crate) and `TabSessions` (`deleted` open, used only in its own file). Each dialog keeps its
entity, its event and what its owners call; the state moves into small objects in leaf files, the views read through
accessors and change state through handlers, as `PopupMenu` (i).
- `dialogs/mod.rs` a facade; `DialogEvent` (the answer of dialogs that only close) and `pump` (a worker channel with
  the foreground task applying its messages) go into the leaf `dialogs/base.rs`, re-exported by the facade (prefs and
  `app/dialog` use them). `MapLayout` (the treemap's layout of the last frame, a plain record) moves into
  `treemap.rs`, so `disk_usage → treemap` is the only edge. `TabSessions::deleted` becomes private.
- `properties/` (a directory; `mod.rs` a facade re-exporting `Properties`):
  - `msg.rs`: `Msg`, `PageMsg` (the workers' messages); `read.rs`: the workers (`read_all`, `read_page`, the server
    page, `stat`, `remote_fs`) as free functions.
  - `Items` (`items.rs`): the paths, whether they are drives, and what the first worker read about them all (metas,
    totals, the drives' space); private, with the reads the views and the pager use (`meta`, `paged`, `len`, `path`)
    and `apply` for the first worker's messages.
  - `PageHash` (`hash.rs`): the hash state (`Hash`: idle, running with its progress and cancel switch, done, failed)
    and the run counter; `start` (cancels a run still going, returns the new run's number and switch), `progress`
    and `finish` (take only the newest run's messages), `cancel`, reads.
  - `ModeChange` (`mode.rs`): unchanged, a leaf now (its `Properties` methods move to the page and the dialog).
  - `Page` (`page.rs`): one item's page – its index, `PageFacts` (a plain record of what was read: type name,
    details, link target, contents, space, tags), the permission error, `ModeChange`, `PageHash`, the compare field
    and the page's cancel switch; private. `apply` takes a `PageMsg`; `toggle_mode` and `mode_answered` return the
    bits to send next; reads for the views; `Drop` cancels as now.
  - `Properties` (`dialog.rs`): the entity – `Items`, `Option<Page>`, generation, cancel switch, the pump's sender and
    task, focus, selection, hash algorithm, the drop-down slot (10 fields); `new`, `apply`, `show`, `step`,
    `page_is_file`, the hash handlers, `toggle_mode` (sends through the worker `send_mode`), `compare_field`, and
    reads for the view (`items`, `page`, `selection`, `hash_algorithm`, `menus_mut` for the drop-down).
  - `rows.rs` (leaf): `row` and the shared value rows (`space_rows`, `dates`, `size_text`, `tag_line`); `facts.rs`:
    the summary's and an item's facts with the size rows, free functions over `&Properties`; `details.rs` (was
    `props_details.rs`): unchanged but for `row` from `rows`; `view.rs` (was `props_view.rs`): `Render`, the footer
    and the hash row as free functions.
- `saved_search/` (`mod.rs` a facade re-exporting `SavedSearchDialog`, `SavedSearchEvent`):
  - `Inputs` (`inputs.rs`): a plain record of the ten field entities (folder, name, the criteria, the sizes, the
    count, the two dates), built by `Inputs::new` with the dialog's subscriptions; `Choices` (`choices.rs`): a plain
    record of the chosen values (size units, subfolders, hidden, kind, date mode, period) made from a `SavedSearch`;
    `DateMode` goes with it.
  - `FolderCheck` (`folder_check.rs`): the folder text last looked up and what was found there (`FolderState`);
    private, with `begin` (false when the text was looked up already), `found` (only for the text still current) and
    `missing`.
  - `SavedSearchDialog` (`dialog.rs`): id, editing, the other searches, `Inputs`, `Choices`, `FolderCheck`, the
    drop-down slot (7 fields); `new`, `suggested_name`, `check_folder`, `search`, `name_problem`, `problem`, `save`,
    `browse`, `choose` (a closure changing `Choices`, then notify), and the reads for the view.
  - `view.rs` (was `saved_search_view.rs`): `Render`, the unit menus and date controls as free functions.
- `batch_rename/` (`mod.rs` a facade re-exporting `BatchRename`, `RenameOutcome`):
  - `RenamePlan` (`plan.rs`): the folder, the sources, the existing name keys, the options, the options last
    computed and the previews; private; `change` (a closure on the options, then the preview again when they
    differ), the reads (`options`, `previews`, `changes`, `problems`, `count`, `folder`) and `pairs` for the worker.
  - `Inputs` (`inputs.rs`): a plain record of the five field entities (find, replace, pattern, start, digits).
  - `BatchRename` (`dialog.rs`): `RenamePlan`, running, `Inputs`, focus, subscriptions (5 fields); `new`, `start`,
    `change`, `running`, and the reads for the view; `app/dialog/open.rs` asks `running()` instead of the field.
  - `view.rs` (was `rename_view.rs`): `Render`, the fields, the preview table and the footer as free functions.
Changes in behavior: none intended; every handler does what it did, in the same order (the page's message handling
moves into `Page::apply` unchanged). No comparison harness: the plan names none for the dialogs, whose logic only
moves; checked by reading each moved handler against the old one. The module's lint allow goes; `dialogs` becomes a
clean area. Test plan: section 31.
As built (`dialogs`, M6j): the design above, with three differences. The two `Inputs` records are built in their
dialog's `new` (an `Inputs::new` taking the dialog's context would have made `inputs` and `dialog` use each other);
`Items` takes the first worker's three messages through `set_metas`, `set_total` and `set_total_space` instead of one
`apply`; `PageHash` cancels a running hash in its own `Drop`, which runs right after `Page`'s (the same order as
before). `BatchRename::start` no longer computes the preview first: the options change only through
`RenamePlan::change`, which computes it, so that call never did anything. Sizes: `Properties` 10 fields and 19
methods, `Page` 7 and 14, `Items` 5 and 13, `SavedSearchDialog` 7 and 15, `BatchRename` 5 and 7, `RenamePlan` 6 and
10; no file over 270 lines. Order of effects: unchanged. `dialogs` has no findings and is a clean area. Test plan:
section 31.

(k) `prefs`, design (2026-11-28). Findings: the module cycle of 16 (every page module takes `&mut SettingsDialog`
and writes its fields, `mod.rs` holds the dialog and the pages' state types), `SettingsDialog` with 33 fields and
children, its methods in `rows.rs` (1) and `view.rs` (6), and `Rows` (13 fields, 5 open to the crate). The dialog
keeps its entity, event and what the window calls; the state moves into objects below it, the pages become free
functions over the dialog's accessors, as in (j).
- Leaves: `page.rs` (`Page`, the section headings' ids); `hosts.rs` (the five ports the window implements –
  `GroupHost` with `WindowInfo`, `TagHost`, `SavedSearchHost`, `SyncHost`, `UpdateHost` with `UpdateState` and
  `UpdatePhase` – and `Hosts`, a plain record of the five); `msg.rs` (`Msg` with the workers' answers
  `BackupDone`, `FavoritesDone`, and `Pump`, the sender with its foreground task); `typed.rs` (`TypedEdits`: changes
  typed into fields waiting for the pause, and the pause's task). Other modules reach them through the facade
  (`crate::prefs::GroupHost` instead of `crate::prefs::groups::GroupHost`).
- `parts/` (no edge to the dialog; `mod.rs` holds `Parts`, a plain record of the pages' state, 12 fields): the
  objects with private fields that were in the page files – `Editor` (shortcut recording: start, capture a key, reset,
  take over, the conflict and the refusal), `CustomPage`, `FolderAppsPage`, `CustomShellsPage`, `Backup`,
  `FavoritesPage` (with the favorites' remove, restore and add), `TagsPage`, `GroupsPage`, the saved search removed
  last, `OsSwitch` (was `autostart.rs`, its two read fields private) in `OsSwitches`, and `Fields` (a plain record of
  the fields made when first shown: rsync program, date pattern, update sources, the two sliders). Where a part made
  text fields with subscriptions on the dialog, the page module makes them and hands them to the part; a part's
  methods take `&mut App`, never the dialog's context (`Backup`'s file dialogs and workers, `TagsPage::commit`
  returning whether to redraw).
- `SettingsDialog` (`dialog.rs`, 12 fields: page, anchor, search, focus, page list focus, drop-down slot, scroll,
  `Parts`, `Hosts`, `Pump`, `TypedEdits`, subscriptions): `new`, the host setters, `apply`, `show_page`,
  `scroll_to_section`, `captures_keys`, `flush_typed`, `change_typed` (was `rows::update_settings_typed`), the
  forgetting after an import, and reads for the pages (`parts`, `parts_mut`, `hosts`, `sender`, the handles);
  `SettingsEvent` goes with it.
- `rows.rs`: `Rows` with private fields (the anchor heading and where it landed in one private record), read through
  `p`, `shown`, `menus`, set through `set_anchor` and `take_anchor_ix`.
- The page modules stay where they are (`pages.rs`, `files.rs`, `shortcuts.rs`, `custom.rs`, …) and use the dialog,
  `Rows` and the parts; `view.rs` keeps `Render` and turns its six methods into free functions (keys, the page list,
  the footer, the page column). `mod.rs` a facade.
Changes in behavior: none intended; every handler does what it did, in the same order (where a part's method
notified at its end, the caller notifies right after it). The module's lint allow goes; `prefs` becomes a clean
area. Comparison harness: a throwaway program in a worktree (before and after) with GPUI's test context, a real text
system and a test window holding the dialog over a scratch config folder (fake hosts that keep a model of windows,
groups and update state and log their calls; HOME and the XDG folders in the scratch folder, so the OS switches
write there; the button that opens the settings folder left out): every page in turn and searches, random steps
through the window's real event dispatch – clicks on the controls of the frame (found by element id, the same on
both sides), presses, drags and releases on the sliders, typed text and keys into the focused field, Tab, Esc, time
short of and past the typing pause, page list keys, shortcut recording with keys, answers to the file dialogs of
export and import (into the scratch folder), worker answers awaited; after each step the settings TOML, the painted
texts and the interactive elements with their bounds, the focused element, the hosts' calls. Outputs compared byte
for byte; GPUI's copy in the worktree gets a throwaway test-support hook that records painted texts and element
bounds (both sides alike).

As built (`prefs`, M6k): the design above, with two differences. `GroupCmd` keeps coming from `window_list`, where
it is defined (the runner names it there, the hosts module re-exports it for the groups page); `Parts::fields` is
reset as a whole after an import (one `Default` instead of four assignments). Sizes: `SettingsDialog` 12 fields and
24 methods, `Rows` 12 and 25, `Parts` 12 (a record), the parts at most 9 methods (`Editor`, `Backup`,
`OsSwitch`); no file over 345 lines. Order of effects: unchanged, except that where a part's method ended with
`cx.notify()` (`Backup::export`, `Backup::import`) the listener notifies right after the call, and
`TagsPage::commit` returns whether to redraw instead of notifying. `prefs` has no findings and is a clean area.
Test plan: section 31.
Comparison harness: built as designed (a throwaway GPUI hook records painted texts and the bounds of interactive
elements; GPUI's entity ids are left out of the element ids and the date example's clock is fixed, both sides
alike). Two runs of the code before the change gave identical outputs (40 cases, 4,604 steps, 18 MB); the run of
300 cases before against after was stopped at the user's request before it finished, so there is no before/after
result. The harness redraws every frame, so it could not have seen a missing `cx.notify()` anyway. Finished after
M6r (2026-11-28) with the notify mode added, the release page button's launcher calls caught by stand-ins for
`xdg-open` and `gio` (a click opened the browser on the desktop), and the result in the comparison table below:
accepted as successful by the user.

(l) `preview`, design (2026-11-28). Findings: the module cycle of 7 (`mod.rs` holds `Preview`, `Content`,
`TextView` and `HasPreview`, and the children use them: `render` adds `Preview::body`, `image_view` reaches the
owner's preview through `HasPreview` and matches `Content`, `native` writes `native_state`, `pane` writes `zoom` and
matches `content`), `Preview` with two open fields and nine children, `ImageView` with three open fields. The
preview keeps its behavior and its owners' API (`PreviewPane`, `QuickLook`); the code moves so that the model is a
leaf for the views.
- `render.rs` (leaf over `doc`): `TextView` with private fields (`new`, `caption`, and its drawing, which measures
  the lines again when the zoom changed), `message` and `spinner`.
- `image_view.rs` (leaf): `ImageView` with private fields, read through `image`, `size`, `original` and given up
  through `into_image` (the retired images); `element` takes the owner's accessor
  `fn(&mut V) -> Option<&mut ImageView>` instead of `HasPreview`, so it knows nothing of the preview.
- `model.rs` (over `load`, `render`, `image_view`): `Preview` with private fields, `Content`, `HasPreview`; `body`
  (was in `render.rs`) is its method; `set_zoom`, `set_native_state`, `zoomable` (not an image or a native preview)
  and `shows_native` replace the writes and matches of the owners and of `native`; `image_mut` is the image view's
  accessor.
- `native.rs`, `pane.rs`, `quick_look.rs` over `model`; `mod.rs` a facade re-exporting `PreviewPane`, `QuickLook`,
  `QuickLookEvent`.
Changes in behavior: none intended; every handler and the drawing do what they did, in the same order. No comparison
harness (the plan names none for `preview`; the code only moves): checked by reading each moved function against the
old one. The module's lint allow goes; `preview` becomes a clean area. Test plan: section 31.

As built (`preview`, M6l): the design above, and one more leaf: `loaded.rs` takes `Loaded`, `Syntax` and `build`
out of `load.rs`, since `load` and `formats` used each other through them (a cycle of 2 that the cycle of 7 hid).
Sizes: `Preview` 12 fields and 18 methods, `TextView` 4 and 2, `ImageView` 6 and 8; `model.rs` 294 lines. Order of
effects: unchanged. `preview` has no findings and is a clean area. Test plan: section 31.

(m) `shelf_view`, design (2026-11-28). Findings: `ShelfView` with two open fields (`mode`, which the window's shelf
code writes, and `window`) and a method in `footer.rs`, `Rows` with an open `shown`.
- `window.rs` (leaf): `Mode` and the port `ShelfWindow`, out of `view.rs`.
- `footer.rs` (leaf over `window`): `footer` a free function taking the view's `ShelfWindow` (its buttons run the
  commands through it, as `ShelfView::command` did), with `FOOTER_LINE`, `FOOTER_GAP` and `folder_name`, which the
  view uses too.
- `ShelfView` (`view.rs`): private fields, `mode` and `set_mode` for `app/shelf`.
- `Rows` (`motion.rs`): `shown` private, read through `row`, `is_empty`; `Row` and `Group` stay plain records.
Changes in behavior: none intended. No comparison harness (the code only moves). The module's lint allow goes;
`shelf_view` becomes a clean area. Test plan: section 31.

As built (`shelf_view`, M6m): the design above; the footer's buttons run their command through the view's
`ShelfWindow` (what `ShelfView::command` forwarded to), the view's two `impl` blocks are one. `ShelfView` 6 fields.
Order of effects: unchanged. `shelf_view` has no findings and is a clean area. Test plan: section 31.

(n) `sidebar`, design (2026-11-28). Findings: the module cycle of 4 (`mod.rs` holds `Sidebar`, `Row` and the row
builders; `tree` adds `Sidebar::push_tree`, `cloud` and `servers` use `Row`, `plain_row` and `Sources` from it),
`Sidebar` with seven open fields used by the window (`app/chrome.rs`, `app/sidebar.rs`, the drags and menus) and
children, `Tree` with two open counters, `Row` with 14 fields.
- `row.rs` (leaf): `Row`, `RowAction`, `Entry`, `SideAction`, `Sources`, `plain_row` and the row keys. `Row` stays a
  plain record; its reachability goes into `RowState` (grayed out, unreachable, network connection and share), so it
  has 12 fields.
- `tree.rs` (over `row`): `Tree` with private counters (`version`, `expanded_version`), and `push_rows` (was
  `Sidebar::push_tree`, which read only the tree).
- `cloud.rs`, `servers.rs` over `row`.
- `Sidebar` (`pane.rs`, with the builders of the sections' rows): private fields; the window reads through
  `entries`, `is_collapsed`, `focus`, `tree`, `resizing`, and changes through `set_focus`, `tree_mut`, `set_resizing`,
  `take_resizing`, `begin_waiting` / `end_waiting` (the locations being read) and `folders_to_watch` (the expanded
  folders when they changed since the watcher last got them).
- `mod.rs` a facade (`Sidebar`, `Row`, `RowAction`, `Entry`, `SideAction`, `Section`, `Sources`, `CloudTag`).
Changes in behavior: none intended. No comparison harness (the code moves; the window's uses become calls). The
module's lint allow goes; `sidebar` becomes a clean area. Test plan: section 31.

As built (`sidebar`, M6n): the design above, and `CloudTag` with `PairState` moved from `cloud.rs` into `row.rs`
(the row holds it, so `row` and `cloud` used each other). `Sidebar` 8 fields and 22 methods, `Row` 12 fields; no file
over 315 lines. The window's uses of the pane's fields (`app/chrome.rs`, `app/sidebar.rs`, `app/focus.rs`,
`app/side_drag.rs`, `app/side_row_menu.rs`, `app/tab_drag.rs`) are calls now, in the same order; the watcher check
(`folders_to_watch`) and the locations' wait (`begin_waiting`) do what the inline code did. `sidebar` has no
findings and is a clean area. Test plan: section 31.

(o) `nav`, design (2026-11-28). Findings: the module cycle of 2 (`complete` uses `expand` from `mod.rs`, which holds
`Edit` with a `complete::Completion`), `NavBar` with five open fields that the window writes in 28 places
(`app/address.rs`, `app/address_go.rs`, `app/chrome.rs`, `app/nav_bar.rs`, the search and filter fields), `Crumbs`
and `Picker` with one open field each.
- `typed.rs` takes `expand` (a typed path made a path), so `complete` uses a sibling leaf.
- `bar.rs`: `NavBar` with private fields, `NavAction`, `Edit` and `Note` (plain records), `address_text`, `tooltip`.
  The window reads through `edit`, `editing`, `crumbs`, `picker`, and changes through `edit_mut`, `start_edit`,
  `end_edit`, `crumbs_mut`, `picker_mut`, and for back / forward held down `start_hold`, `hold_fired`, `end_hold`,
  `take_held`.
- `Crumbs::list` and `Picker::open` private, read through `list` and `open`, `Picker::set_open` to change it.
- `mod.rs` a facade.
Changes in behavior: none intended. No comparison harness (the window's uses become calls in the same order). The
module's lint allow goes; `nav` becomes a clean area. Test plan: section 31.

As built (`nav`, M6o): the design above; `NavBar` 5 fields and 15 methods. The window's 28 uses are calls in the
same order (`start_hold` clears the held flag before it keeps the new task, as the inline code did). `nav` has no
findings and is a clean area; `91eaac9d` marked it clean while `Completion` still had five open fields (the check
failed on it, unseen behind a pipe), fixed by the next commit: private fields read through `items` and `selected`.
Test plan: section 31.

(p) `jobs`, design (2026-11-28). Finding: the module cycle of 2: a row's press writes `JobsView`'s private `selected`
and focus from `row.rs`, which reaches the view through `RowCtx::view`. The row context carries a `select` callback
instead (made by the view: select the job, take the focus, redraw, as the press did), and `JobsView::press` does it;
`row.rs` no longer names the view. Changes in behavior: none intended. `jobs` becomes a clean area. Test plan:
section 31.

As built (`jobs`, M6p): the design above, and `JobsView` moved from `mod.rs` into `view.rs` (an object beside its
child module, which the clean mark showed); `mod.rs` a facade. Order of effects: unchanged. `jobs` has no findings
and is a clean area. Test plan: section 31.

(q) `sync`, design (2026-11-28). Findings: three statics, two of them mutable state written by worker threads
(`STATE`: the rsync program found, the lookup running, the pairs running; `VERSION`: bumped on each change) and the
sender of finished runs (`DONE`). They become one GPUI global, `Syncs`: an `Arc` of the state and the counter
(`SyncState`, a `Mutex` and an atomic) and the sender; the threads that write – the rsync lookup and each pair's run –
get a clone of the `Arc` (and the sender) when they start, as they got the statics before. `init(cx)` makes the
global (with the task that keeps finished runs in the session) the first time and starts the lookup; `rsync`,
`version`, `is_running` and `start` take the context (`version` and `is_running` read 0 and false before the
global exists, which is what the statics said then). The navigation pane gets the pairs' version and running pairs
through its `Sources` (it builds its rows without a context). Changes in behavior: none intended (the lookup, the
runs and the session's last runs as before; the task that keeps finished runs starts with the first `rsync` call
that makes the global, which waits on its channel as before). `sync` becomes a clean area. Test plan: section 31.

As built (`sync`, M6q): the design above, with one difference: `rsync` reads the global with `&App` (the command
state asks it without a mutable context), so before `init` – which the first window runs when it opens, before
anything asks – it answers `None` without starting a lookup, where the static started one; `init` and `start` make
the global. The navigation pane's `Sources` carries the running pairs and `sync_version`. `sync` has no findings
and is a clean area. Test plan: section 31.

(r) `update`, design (2026-11-28). Findings: the module cycle of 2 (`download` uses `Inner` and `Phase` from
`mod.rs`, which calls `download::run`), `State` with two open fields of four (the window reads `phase` and
`checked_at` through the guard `Updater::state` hands out), and the static `check::IN_FLIGHT` (the sources whose
probe has not returned, written by the probe threads).
- `state.rs` (leaf): `Phase` and `State` with private fields: `phase` and `checked_at` to read; `set_phase`,
  `checked` (a check's end: its time and result), `start_download` (the next id and a new `Control`, the phase
  `Downloading`), `cancel_download`, `progress` (only the current download's bytes) and `finish_download` (only the
  current download ends; says whether it was).
- `inner.rs` (over `state`): `Inner` and `Config`, and the probes in flight (`InFlight`, an `Arc` of the list, held
  by `Inner`; the updater is one per process, so it is what the static was), which `check::run` takes and each probe
  thread keeps a clone of to remove its source.
- `updater.rs`: `Updater` and the checking loop; `download.rs` and `check.rs` over `inner` and `state`; `mod.rs` a
  facade (`Updater`, `Waker`, `Phase`).
Changes in behavior: none intended. `update` becomes a clean area. Test plan: section 31.

As built (`update`, M6r): the design above; `Inner` got private fields too (it would have been half open), with
`installation`, `config`, `trigger`, `wait`, `set_waker`, `files` and `in_flight`; the windows read the state's
`phase()` and `checked_at()`. A finished download computes its phase before it takes the lock (nothing else
happens in between). Order of effects: unchanged. `update` has no findings and is a clean area. Test plan: section
31.

(s) The L2 services' statics, `drop` and `runner`, design (2026-11-28). A static stays (on the allow list with its
reason) where threads started without a context must reach it; the others become state that the UI thread owns or
that is handed to the threads it starts. One commit each:
- (s1) `runner`: the module cycle of 6 (the children use `Runner`, `Inbound` and the queries in `mod.rs`; `exit` and
  `tray` call each other). `peers.rs` becomes a leaf: `Peers::start` takes a sender of `PeerEvent`s (a closure)
  instead of the `Inbox`. `state.rs` (over `peers`): `Runner` with private fields and the methods the children use,
  `Inbound`, `Inbox`, and the queries `windows_changed`, `refresh_peers`, `hidden_sessions`, `peer_windows`.
  `tray.rs` over `state`; its menu's events (new window, exit) go to the dispatch in `mod.rs`, so `tray` no longer
  calls `exit` and `outside`. `outside` over `tray`, `exit` over `tray`, `outside` and `state`, with
  `last_window_gone`; `peer_answers` over `peers`, `state` and `exit`; `link` (the `Process` port) and `mod.rs`
  (`start`, the dispatch, a facade) on top. The module's lint allow goes.
- (s2) `runner::exit::INSTALLING` (only the UI thread reads and writes it): a field of `Runner` (`installing`,
  `set_installing`).
- (s3) `drop`: `HOVER` (a thread_local of the UI thread: the target found while painting and the one the badge
  shows) becomes the GPUI global `DropHover`; every place that reads or writes it has a context (the frame's start
  in the window's render, the drag-over handlers, the drag's start, the badge's render). `Drag`'s four open fields
  become private with reads (`paths`, `dirs`, `prepared`, `from_shelf`). The module's lint allow goes.
- (s4) `compared::REGISTRY` (registered and read on the UI thread, read by the list's loader on its worker): the
  GPUI global `Compared` (no lock). The loader no longer looks the result up: `Loader::start` takes it for a compare
  view, looked up by the list on the UI thread when it starts the read (the read ahead of the session's folders
  reads local folders only and passes none).
- (s5) `remote_files` (`WATCHED` and `POLLER`: the opened copies of server files and their checking thread;
  `ORPHANS`: the sender of saved changes whose list is gone): one `EditedCopies` object (an `Arc` of the watched
  copies and the orphans' sender; its thread starts with the first watched copy), held by the GPUI global made by
  `start`. `Notify` becomes `EditWatch`, which carries the list's callback and a clone of the `Arc`; the windows make
  it on the UI thread as they made the callback, and `open_path` on the worker registers the copy through it.
- (s6) Statics that stay, on the allow list: `archive::REAL_FOLDERS` (the real folders named like archives, written
  by every folder reader thread and read by path parsing on every thread, also by paint code without a context) and
  `tag_index::WORKERS` (the tag index thread's address, used by the folder loaders, the metro and landscape scans
  started from view code without a context, and the tag rewrite worker, like `filemar_remote`'s `HUB`).
Changes in behavior: none intended. The compare view's result is looked up when its read starts instead of a moment
later on the worker (the registry changes only on the UI thread, so it holds the same results then). `runner`,
`drop`, `archive`, `compared`, `remote_files` and `tag_index` become clean areas. Test plan: section 31.

As built (M6s): (s1) as designed; `Peers` got private fields too (`windows`, `set_windows`, `hover`, `set_hover`,
`is_giving`, `gave`), so the module's lint allow went; the runner's modules are private but `link`. (s2) and (s3) as
designed (`Drag`'s reads are `paths`, `prepared`, `is_from_shelf`). Two differences from the design, both for the
same reason – the list reaches them from code without a context, and `ListCore` cannot take another field before
M7: (s4) `compared::REGISTRY` stays a static on the allow list (`FileList::start_loading` and the tab records,
which have no context, read it besides the loader's worker); (s5) the three statics of `remote_files` became one
`Copies` object (the watched copies, the orphans' sender, the checking thread started once) behind one allowed
static `COPIES`, set by `start`, since the list's open (`ListCore::open_files`, also called by views) opens server
copies without a context. Order of effects: unchanged. `runner`, `drop`, `remote_files`, `archive`, `compared` and
`tag_index` have no findings and are clean areas. Test plan: section 31.

M7 (a) `ListCore`, design (2026-11-29). Findings: `ListCore` has 27 fields (24 open) and 42 methods (10 of them in
`content.rs`, one in `built.rs`); about 900 uses of its open fields in `list` (`listing` 251, `sel` 220, `pointer`
104, `scroll` 67, `palette` 40, `keyboard_focus` 35, `sort` 31, …), 39 of them writes. Built as:
- `content.rs`: `Content` with private fields (`listing`, `names`, `content_version`, `index_epoch`,
  `load_generation`, `icon_generation`): reads `listing`, `shared` (the `Arc` for a worker), `names`, `version`,
  `load_generation`; changes only through `listing_mut` (bumps the version), `set_listing`/`take_listing` (bump the
  epoch for other names), `apply_changes` (the watcher's batch over the listing and its name index together),
  `reset_names`, `new_load`; the stamps as today (`index_stamp`, `accepts`, `item_ref`, `resolve`, `named_ref`,
  `resolve_named`, `same_load`, `name_key`, `listing_stamp`, `icon_generation`).
- `shown.rs` (new): `Shown` with private fields (`view`, and from `FileList` `order`, the items sorted; `sort`,
  `show_hidden`, `view_version`): `view`, `view_mut` (bumps the version), `order`, `order_mut`, `sort`/`set_sort`,
  `show_hidden`/`set_show_hidden`, `version`.
- `viewport.rs` (new, the grid part of `core.rs`): `Viewport` with private fields (`layout`, `origin`, `body`,
  `scroll`, `drop_row`, `drag_tick`, `inactive`, `keyboard_focus`): reads and setters, and `to_content`,
  `grid_row_at`, `grid_hit`, `grid_origin`, `row_anchor`, `drag_scroll`. `FileList`'s cell-formatting scratch `buf`
  stays a field of `FileList`, not of `Viewport`: the painters write it while an item borrowed from the listing is
  alive, which a field inside `ListCore` would forbid.
- `core.rs`: `ListCore` with private fields (place, mode, `content`, `shown`, `sel`, `deep`, `viewport`, `pointer`
  until (g), the workers' link, focus, palette; 12 at most) and at most 30 methods: the place and mode as today, one
  read and one change accessor per part, `parts` (every part at once as a borrowed record with open fields, for the
  calls that read one part while changing another, today's `view_and_sel`), `view_stamp`, `cursor_anchor`,
  `has_selection`, `open_files`. The workers' channel (`async_tx`, `wake`) becomes `WorkerLink` (`sender`,
  `remote_edit_notify`). The place predicates (`is_remote`, `in_trash`, …) leave `ListCore`: callers ask
  `place().kind()`; `FileList`'s own predicates stay.
Changes in behavior: none intended; no data layout changes (the same vectors, now one level deeper), accessors are
inlined. Order of effects: unchanged. `built.rs` and `content.rs` no longer extend `ListCore`. The list's comparison
harness (notify mode) runs before and after, the timing harness paired and against h0. Test plan: section 32 (new,
the list).

As built (M7a, `70cf1066`): the design above, with the parts in a folder `list/core/` (`mod.rs` a facade over
`list_core.rs`, `content.rs`, `shown.rs`, `viewport.rs`), so `list` keeps its count of child modules and the cycle
does not grow (`Viewport` uses `scroll`, which is in it); `list/content.rs` keeps `FileList`'s own operations on its
items (`take_listing`, `listing_handle`, …). `ListCore` has 11 fields and 30 methods; `Parts` holds the items, the
shown order and the selection (the other parts were never needed together with them). The scratch `buf` stays in
`FileList` (above). A slip of the mechanical rewrite caught by clippy before the commit: `drop_row().take()` took
from a copy and would never have cleared the drop row (`Viewport::take_drop_row`); no other `take`, `replace` or
field assignment on a copied read remained. Order of effects: unchanged. Findings gone: `ListCore`'s six (fields,
methods, open, mixed, the impls in `built.rs` and `content.rs`), one module of the `list` cycle, one field of
`FileList`.

M7 (b) `Browsing`, design (2026-11-29). Findings: `FileList` has 48 fields and 339 methods; the browsing state is 11
of its fields (`loader`, `reloading`, `stale`, `error`, `message`, `cache`, `unloaded`, `removed`, `reselect`,
`shown_at`, `disk`) with about 110 uses in 17 files, most of them in `nav.rs`, `receive.rs` and `budget.rs`. The
operations that use them (`show_folder`, `stash`, `refresh`, `folder_changed`, `apply_changes`, `start_loading`, the
end of a read, `unload`) change the content, the shown order, the selection, the views, the search and the
annotations as well, so they are `FileList`'s coordinating methods until (q) gives the parts their context; what
(b) makes private is the state and its rules. Built as:
- A folder `list/browsing/` (`mod.rs` a facade), like `list/core/`: `browsing.rs` the object `Browsing` with ten
  private fields (the eleven above but `removed`) and at most 30 methods: reads (`is_reading`, `is_reloading`,
  `is_stale`, `is_unloaded`, `error`, `message`, `disk`, `shown_at`, `cached` for the budget); the read (`start` takes
  a loader and whether the items stay on screen, clearing the error and message; `poll`; `loader_mut` for the held
  paths, trash entries and compare result; `finish` with the read's result, answering whether the order is sorted
  again; `clear` when search hits replace the items; `fail` when a saved search is gone; `leave` on navigation: no
  read, no reselection, not stale, not unloaded); `set_message`, `set_disk`; `mark_stale`, `take_stale`; the cache of
  recently shown folders (`keep` with its limit of eight, `take_cached` by path, `drop_cached` for the budget); the
  budget's unloading (`unload` with the scroll position and the selected names, which also marks the list stale;
  `take_unloaded` gives the scroll position back and selects the names again unless another reselection waits);
  `reselect`, `take_reselect`; `mark_shown` (the last paint). The records `Snapshot` and `Unloaded` move there,
  private to the folder.
- `nav.rs` and `budget.rs` move into the folder (git mv), `receive_listing` from `receive.rs` into a new
  `browsing/read.rs`; `receive.rs` keeps the dispatch of every worker's result. `loader.rs` stays where it is:
  `prefetch` starts loaders too, and inside the folder it would pull `prefetch` into the `list` cycle (`nav` takes
  its reads). `budget` is re-exported, so `main.rs` keeps its path.
- `removed` goes to `Content` instead (a deviation from B.4's table): it counts the items the watcher's batches
  marked removed in the listing's arena, which `Content::apply_changes` applies, and goes back to zero with the name
  index (`reset_names`); `Content::wastes_arena` says when a full read should compact the arena. `FileList::reset_names`,
  `is_unloaded`, `forget_unloaded` and `drop_cached` go (their callers use the parts).
- `ListInfo` takes `&Browsing` instead of the error, the message, the free space and the reading flag (three fields
  and three constructor arguments fewer); `chrome_stamp`, the status text and the other readers use the accessors.
Changes in behavior: none intended; no data layout changes. Order of effects: each group of field writes of one
operation becomes one call (`start`, `finish`, `clear`, `fail`, `leave`, `unload`, `take_unloaded`), which moves some
writes across code that does not read those fields (each checked: `take_listing`, `reset_names`, the shown order,
the selection, the compare result, the folder sizes' cancel, the archive check and the folder watch at a read's end).
A loader is still dropped, which cancels its read, at the same point. Expected findings: `FileList` 48 → 38 fields
and four methods fewer, `ListInfo` three fields fewer, one module fewer in the `list` cycle; the impls in `nav.rs` and
`budget.rs` re-keyed under the new paths (`baseline --accept`). The list's comparison harness (notify mode) runs
before and after with the `noreceive` variant, the timing harness paired and against h0. Test plan: section 32.

As built (M7b, `f78db882`): the design above; the state's file is `browsing/state.rs` (a `browsing/browsing.rs`
would be a module named like its parent). `Browsing` has 10 fields and 29 methods; `keep` and `take_cached` are
visible only inside `browsing` (the snapshot is private to it). A one-line helper in `read.rs` gives the running
re-read that holds the paths, trash entries and compare result until its listing comes. Order of effects: as
designed, each moved write checked against the code it now crosses (none of it reads the moved fields); a loader is
dropped at the same points. Findings gone: `FileList` 48 → 38 fields, 339 → 335 methods, one module of its
`object-with-children` count; `ListInfo` 19 → 16 fields; `Snapshot`'s mixed fields; one module of the `list` cycle
(44 → 43); `FileList`'s impls 22 → 18 in the browsing files and `receive.rs`, re-keyed under the new paths
(`baseline --accept`, logged in part D).

M7 (c) `Grouping`, design (2026-11-29). Findings: "Group by" is six fields of `FileList` (`group_by`, `groups`,
`type_groups`, `group_rows`, `grouped`, `folders`) and seven of its methods in `groups.rs` (`wants_groups`,
`sync_groups`, `apply_groups`, `type_groups_stale`, `sync_type_groups`, `group_rows`, `paint_group_heads`); outside
it `group_by` is read in `look.rs` (the look, written there too), `tags.rs` and `stamp.rs`, `group_rows` in
`details.rs` (the stripes start again in each group), `folders` in eight places, of which only one groups: the rest
sort (`resort`, a read's end, the folder cache's snapshot, the watcher's batch, the search's merge). Built as:
- A folder `list/grouping/` (`mod.rs` a facade), like `list/browsing/`, so the `list` cycle keeps its count:
  `state.rs` the object `Grouping` with private fields (`by`, `heads`, `rows`, `types` the type ranks with their
  stamp, `grouped`) and its methods: `by`/`set_by`; `outdated(mode)` (the view changed to or from details);
  `start(mode)` clears the heads and says whether to group (details and a `by`); `group(listing, view, folders,
  today, masks, stamp)` groups the shown order, taking the type ranks only when made for this index stamp, and keeps
  the heads and their first rows; `rows` (for the layout), `group_start(row)` (the first row of a row's group, for the
  stripes); `types_stale(stamp, extensions, names_received)` and `sync_types(listing, stamp, icons)` (the extensions'
  ranks by type name, answering whether to group again); `paint_heads(painter, frame, width, palette, label)`, the
  head's text from a closure. `groups.rs` moves into the folder (git mv) and keeps `FileList`'s coordinating
  `apply_groups` (the tag masks or the duplicate marks, which other parts own, then `Grouping::group` over the shown
  order) and `group_label` (a head's text: a tag's name, a duplicate group's title, an extension's type name).
- `folders` (the folder placement setting) goes to `Shown` beside `sort` and `show_hidden` instead (a deviation from
  B.4's table): it is a sort parameter, and grouping takes it as an argument.
- `sync_groups`, `type_groups_stale` and `sync_type_groups` go: `paint` and `paint_classic` ask `Grouping` and call
  `rebuild_view` when it answers yes (today inside `Icons`' `update_global`, now right after it; `rebuild_view` does
  not reach a global).
Changes in behavior: none intended; no data layout changes (the same vectors one level deeper). Order of effects:
unchanged; the shown order's version is bumped by `view_mut` only while grouping, as today. Expected findings:
`FileList` 38 → 33 fields and 335 → 330 methods, its impls in `groups.rs` re-keyed under `grouping/groups.rs` (7 →
2, `baseline --accept`). The list's comparison harness (notify mode, `noreceive` variant) before and after, the
timing harness paired and against h0 (the watcher batch only reported). Test plan: section 32.

As built (M7c, `359e037f`): the design above. `Grouping` has 5 fields and 12 methods (one private); `group` takes
the shown order through `Parts`, so `view_mut` is reached only while grouping, as before. `paint_heads` gets the
headers' texts from `FileList::group_label` through a closure. Order of effects: unchanged; the type ranks' new
grouping runs right after `Icons`' `update_global` instead of inside it (nothing in `rebuild_view` reaches a global).
Findings gone: `FileList` 38 → 33 fields, 335 → 330 methods; its impls in the grouping file 7 → 2, re-keyed under
`grouping/groups.rs` (`baseline --accept`, logged in part D); the `list` cycle keeps its count (43).

M7 (d) `Finding`, design (2026-11-29). Findings: the search box and its results are four fields of `FileList`
(`find`, `find_timer`, `search`, `saved_scope`) and 46 of its methods in `filtering.rs` (19), `search.rs` (15),
`search_live.rs` (4) and `saved_view.rs` (8). `FindState` has five open fields (only its delay's start is private),
read by the app's search box, filter field, chips, split header and focus code (`l.find().text`, `.scope`,
`.recursive`, `.quick`); `search::Results` has ten open fields, read in `list_info.rs` (where a hit lies),
`stamp.rs`, `search_live.rs`, `nav.rs` and `filtering.rs`. Outside the four files `search` is only asked whether
results are shown (`nav.rs`, `read.rs`, `budget.rs`, `tags.rs`, `compare.rs`, `drag.rs`, `actions.rs`, `colors.rs`,
`links.rs`), and `find.quick` is read in `tags.rs` and `tag_view.rs`. Built as:
- A folder `list/finding/` (`mod.rs` a facade), like `list/grouping/`. `state.rs` holds the object `Finding` with
  private fields (`find` the box, `timer`, `results`, `saved_scope`) and its methods. The box: `find` (read),
  `request_focus`/`take_focus`, `set_scope` (the subfolders flag follows the scope, the waiting stops), `set_text`
  (answers whether it changed), `set_query` (scope, subfolders and text of a search started in another tab),
  `set_recursive`, `set_quick` (answers whether it changed), `clear` (Esc: text, chips, waiting), `reset`
  (navigation: text, chips and the delay's start; the timer is left running as today), `take_find`/`put_find`
  (leaving a search keeps the box over `show_folder`), `filter_text(fsn)` (the text the compiled filter takes). The
  delay: `delay` (by scope), `wait(timer)` (the delay starts now, the timer is kept), `due` (the delay has passed:
  the waiting ends and it answers yes), `stop_waiting`. A saved search's view: `only_filter` (the scope put aside,
  the box only filters), `restore_scope`. The results: `results`, `results_mut`, `in_search`, `set_results`,
  `take_results`, `same_search(scope, text)` (finished results of that query, which `apply_find` does not search
  again).
- `FindState` stays the box's record, with private fields and the reads `text`, `scope`, `recursive`, `quick`,
  `is_active` and `stamp` (what `chrome_stamp` hashes); the app reads through them (`l.find().scope()`).
- `results.rs`: `Scope` and `Results` from `search.rs`, with private fields and the rules on them: `new`; the reads
  `scope`, `query`, `root`, `saved`, `is_running`, `elapsed`, `location` (the text beside the hit count),
  `folder_of(i)` (the hit's folder relative to the root), `match_of(i)` and `stamp`; `set_saved`, `stop`;
  `receive(append)` takes the worker's messages and hands each batch's listing to a closure that appends it to the
  content and resizes the selection, per batch as today; `copy_hit(from)` gives a renamed hit's new index its folder
  and line; `touched(changed)` says per hit folder whether a file operation touched it, `in_touched` reads it per
  hit; `dir_named(rel)` and `in_dir` find the cut folder among the hits' folders.
- `filtering.rs`, `search.rs`, `search_live.rs`, `saved_view.rs` and `search_worker.rs` move into the folder (git mv)
  and keep `FileList`'s coordinating methods, which also change the content, the shown order, the selection, the
  browsing state, the views and the folder watch. `reset_find`, `only_filter_find` and `restore_find_scope` go (their
  callers use `Finding`). The module `search` becomes private: outside the list only `Scope` is used, through the
  list's re-export.
- `ListInfo` takes `&Finding` instead of the results and the box (one field and one constructor argument fewer).
Changes in behavior: none intended; no data layout changes. Order of effects: unchanged; a search's timer is stored
after its delay's start as before, and the selection is still resized after each batch of hits. Expected findings:
`FileList` 33 → 30 fields and 330 → 327 methods; the mixed fields of `FindState` (5) and `Results` (10) go; `ListInfo`
16 → 15 fields; `FileList`'s impls in the four files 46 → 43, re-keyed under `finding/` (`baseline --accept`); the
`list` cycle counts the folder as one module (43 → about 39). The list's comparison harness (notify mode, `noreceive`
variant) before and after, the timing harness paired and against h0 (the watcher batch only reported). Test plan:
section 32.

As built (M7d, `c51390c1`): the design above. `Finding` has 4 fields and 26 methods, `FindState` 6 fields and 7
methods, `Results` 12 fields and 19 methods; the cut folder among the hits' folders is `cut_dir(cut)` (it takes the
cut mark and does the whole lookup) instead of `dir_named(rel)`. `Results::new` is visible only inside `finding`
(the worker's message type stays private there). The app's six readers of the box (`chips.rs`, `filter_field.rs`,
`find_box.rs`, `focus.rs`, `half_header.rs`, `saved_searches.rs`) call the reads. `chrome_stamp` hashes the same
values in the same order (`FindState::stamp`, `Results::stamp`). Order of effects: unchanged. Findings gone:
`FileList` 33 → 30 fields, 330 → 327 methods, 59 → 55 in its `object-with-children` count; the mixed fields of
`FindState` (5) and `Results` (10); `ListInfo` 16 → 15 fields; `FileList`'s impls in the four files 46 → 43,
re-keyed under `finding/` (`baseline --accept`, logged in part D); the `list` cycle 43 → 41.

M7 (e1) `ItemFacts`, design (2026-11-29). Findings: the facts read per item beside the listing are two fields of
`FileList` (`sized`, the calculated folder sizes with their running calculation; `media`, the dimensions and durations
read for the painted rows with their worker) and eleven of its methods in `folder_sizes.rs` (7) and `media.rs` (4).
Outside the two files the folder sizes are read through `ListInfo` (`folder_size_known`, `sized_count`: the details
view's Size column, its auto width, the landscape's scene), carried over at a read's end (`browsing/read.rs`) and
stopped at an unload (`browsing/budget.rs`); the media facts are read by the details view's cells. Built as:
- A folder `list/annotations/` (`mod.rs` a facade), like `list/finding/`. `state.rs` holds the aggregate
  `Annotations`, at first with one part, and the routes of the changes that concern its parts: `facts`/`facts_mut`;
  `replaced(old, content)` (a read replaced the items: the calculated folder sizes go over to the same names, answering
  whether there were any); `unload` (the memory budget dropped the items: the calculation stops). Each later part of
  (e) joins it as a field and joins the routes that concern it (the compare marks the unload, for example).
- `facts.rs`: `ItemFacts` with private fields (`sizes`: the load the sizes belong to, the folders whose size is known,
  the running calculation's `Control`; `media`: the index stamp the facts were read for, the facts, the items asked
  for, the worker's channel) and its methods: for the folder sizes `size_known(load, item)`, `sized_count`,
  `start_sizes(control)` (a running calculation stops), `stop_sizes`, `sized(load, item)` (a folder's size arrived; a
  set of another load starts over), `carry(old, content)`; for the media facts `media(now, item)` (only while `now` is
  the stamp they were read for), `ask_media(now)` (another stamp drops the facts and the asked items), `wants_media(item)`
  (not asked for yet: now it is), `send_media(job, sender)` (starts the worker again when it ended, as today),
  `set_media(key, now, listing, read)`. The free function `carry_sizes` and the worker's job type move there too.
- `folder_sizes.rs` and `media.rs` move into the folder (git mv) and keep `FileList`'s coordinating methods:
  `shows_folders`, `calculate_folder_sizes`, `set_folder_size` (a reload's folder found by name, sorted again by size)
  and `request_media` (the painted rows, the details view's columns, the items' paths). `cancel_folder_sizes`,
  `carry_folder_sizes`, `sized_count`, `folder_size_known`, `media_info`, `start_media_worker` and `set_media` go: their
  callers use the parts, and `receive` hands the media facts to `ItemFacts::set_media`.
- `ListInfo` takes `&Annotations` instead of the folder sizes (as many fields as before); `folder_size_known(item)`
  takes the load from its index stamp instead of taking the core, and `media_info(item)` joins it.
Changes in behavior: none intended; no data layout changes. Order of effects: unchanged; the listing's version is
still bumped only when sizes are carried over. Expected findings: `FileList` 30 → 29 fields and 327 → 320 methods;
its impls in the two files 11 → 4, re-keyed under `annotations/` (`baseline --accept`); the `list` cycle counts the
folder as one module. The list's comparison harness (notify mode, `noreceive` variant) gets two steps in its
throwaway source, used on both sides: "Calculate folder sizes" and showing or hiding the Dimensions or Duration
column, and its `.png` files get a PNG header with random dimensions, so the facts are painted. The timing harness
paired and against h0 (the watcher batch only reported). Test plan: section 32.

As built (M7e1, `d29fd247`): the design above, but for one point: `media_info` did not join `ListInfo` (its method
count would have risen over the baseline); the details view's cells read the media facts from the part
(`annotations.facts().media(index stamp, item)`). `Annotations` has 1 field and 4 methods, `ItemFacts` 2 fields and 11
methods (the folder sizes and the media facts each a private record in `facts.rs`); the auto width's largest size reads
the part once instead of building a `ListInfo` per item. Order of effects: unchanged (a folder's size is recorded after
its listing entry is set instead of before; nothing reads the record in between). Findings gone: `FileList` 30 → 29
fields, 327 → 320 methods, 55 → 54 in its `object-with-children` count; its impls in the two files 11 → 4, re-keyed
under `annotations/` (`baseline --accept`, logged in part D); the `list` cycle 41 → 40.

M7 (e2) `Marks`, design (2026-11-29). Findings: the marks on the items are three fields of `FileList`, each invalidated
by something else: `cut` (the clipboard's cut items in the shown folder, rebuilt when the cut set, the index stamp or
the item count changes; filled in `drag.rs` and, among search hits, in `finding/search_live.rs`), `compare` (the
compare marks of "Compare the two lists" with the listing they were made from, the byte comparison's progress, the
compare chips and the totals before they hid items; set by a compare run, dropped at an unload) and `compared` (the
result a compare view shows and its checksums with their running computation; set by the compare view's read, taken
into the folder cache on leaving). `FileList` has 18 methods in `compare.rs` and 18 in `compare_view.rs`; `ListInfo`
reads all three (`is_cut`, `fade`, `compare_marks`, `compare_result`, `duplicate_marks`); `stamp.rs` and `summary.rs`
read the marks' version. Built as (a deviation from B.4's table: three parts instead of one `Marks`, since each has
its own invalidation, and one object holding three would only nest them a level deeper):
- `annotations/cut.rs`: `CutMarks` with private fields (`key`: cut version, load, epoch, item count; `items`):
  `is_cut(item)`, `start(key)` (another key empties the set and answers yes: fill it again), `insert(item)`; and
  `FileList`'s `sync_cut` (from `drag.rs`) and `cut_in_results` (from `search_live.rs`), which read the clipboard's
  global, the folder and the search hits.
- `annotations/compare_marks.rs`: `CompareMarks` (today's `compare::Marks`) with private fields and the rules on them:
  `valid(now)` (the marks while `now` is the index stamp they were made for), `mark(now, item)`, `set(marks)` (answers
  whether the chips were filtering; `None` also clears the chips), `show`, `set_show` (answers whether it changed),
  `progress`, `set_progress` (likewise), `filter(now, shown)` (drops what the chips hide from the shown order,
  counting the marks before, and reaches `view_mut` only while the chips filter, as today), `filtered`, `ranks(now)`
  (the sort ranks by item), `version`, `clear` (the unload). `CompareShow` and `FILTER_MARKS` move with it.
- `annotations/compared.rs`: `ComparedView` (today's `compare_view::Compared` and its `Running`) with private fields:
  `result` (the shown result as it stands now), `set(result, shown)` (another result stops the checksums and drops
  them), `checksum_of(item)`, `algorithm`, `progress`, `checksums_by_file` (the values for the text export), `start`
  (a new computation's number, control and counter, its earlier one stopped), `set_checksum(run, i, value)`, `stop`,
  `take` (leaving the folder), `has_files`. The checksum runs' counter `RUNS` stays a static (re-keyed): a counter in
  the part would start again when the part goes into the folder cache, so an old run's value in flight could be taken
  for a new one's.
- `compare.rs` and `compare_view.rs` move into the folder (git mv) and keep `FileList`'s coordinating methods (they
  sort, rebuild the shown order, select, notify, start the checksums' worker, read the place). `compare_ranks`,
  `apply_compare_filter`, `compare_filtered_counts`, `marks`, `compare_mark`, `set_compared`, `checksum_of`,
  `set_checksum`, `take_compared` and `stop_checksums` go: `rebuild_view` and the sort ask `CompareMarks`, the painters
  `mark(now, item)`, the read and the navigation `ComparedView`, `receive` hands a checksum to the part. The app's few
  reads (`compare_show`, `compare_progress`, `checksum_progress`, `is_comparing`) stay `FileList`'s.
- `Annotations` gets the three parts with a read and a change accessor each; `unload` also clears the compare marks
  (today a separate write after the items are dropped; nothing in between reads them). `ListInfo` reads the three
  through `&Annotations`: three fields fewer.
Changes in behavior: none intended; no data layout changes. Order of effects: unchanged but for the unload's clearing
of the marks, moved before the items are dropped (checked: `take_listing`, the shown order, the selection and the
name index do not read them). Expected findings: `FileList` 29 → 26 fields and 320 → about 309 methods; `ListInfo` 15
→ 12 fields; its impls in `compare.rs`, `compare_view.rs`, `drag.rs` and `search_live.rs` re-keyed under
`annotations/` (`baseline --accept`), the static `RUNS` re-keyed. The list's comparison harness (notify mode) gets, in
its throwaway source on both sides, steps that set random compare marks for the shown listing (as the window's
comparison sets them) and clear them, the chips, the byte comparison's progress, go to the next difference, select
differences, and cut items through the clipboard's global (the compare view stays out: its result needs a job); with
the `noreceive` variant and one that drops the compare chips' filter. The timing harness paired and against h0 (the
watcher batch only reported). Test plan: section 32.

Tags: `done-arch-check` (M0), `done-arch-core-graph` (M1), `done-arch-core` (M2), `done-arch-crates` (M3),
`done-arch-adapters` (M4), `done-arch-app-base` (M5), `done-arch-services` (M6), `done-arch-list` (M7),
`done-arch-window` (M8), `done-arch` (M9).

Out of scope: GPUI/maynard and everything in `3rdparty/`; behavior, UI and texts; persisted formats (settings,
session, stores, the update manifest); new dependencies; performance work beyond holding the targets; the scripts
(only the 600-line rule applies to them); the open product decisions of the earlier review.

Timing harness (M7): a workspace tool crate `crates/filemar-timing` (binary, no dependencies beyond fs, scenes,
mimalloc as the app's allocator and chrono, all in the lock file; no GUI), run as `filemar-timing run` from a release
build inside `scripts/sandbox.sh`. It builds a listing in memory (synthetic names of words and numbers, 20
extensions, 8 % folders, 3 % hidden items, sizes from bytes to gigabytes, dates over ten years around a fixed clock;
the same for every run) at 10k, 100k and 1M items and times each case as the median of repeated runs (at least 7,
more up to half a second of timed work; inputs are made outside the clock): building the listing, its name index,
sorting by each key, a filter keystroke and the filter chips (one pass over the sorted order), a watcher batch of
1,000 changes (a third new, changed, removed items), grouping by type, date and size, the type chip's extensions,
and the views' table builds in filemar-scenes (timeline skyline, library shelf, space tree, spans and treemap,
calendar table, metro tree and map of the list's folders unfolded, landscape scan of an in-memory folder tree behind
the `DirReader` port and the landscape scene). The space icicle is left out: it lays out only the bars in view,
whatever the list's size. (a0) adds the shown order's rebuild and the selection, behind the default feature `shown`,
so the tool's source also builds against the libraries before (a0) (`--no-default-features`) and the timing against
h0 runs with the newer tool source. `--only a,b` runs the cases whose names contain one of the parts. `compare` fails
(exit 1) when a case is more than 5 % slower; `compare --total` (against h0) at 10 %, and 5 % for the target cases
(listing build, shown order, the sorts, filter keystroke, watcher batch); a case under 0.1 ms before (`--floor`) is
reported but never fails. The total run (`target/harness-src/timing/total.sh <h0> <a0> <after>`, not committed): h0's
libraries with the after commit's tool source without `shown`, the `shown` cases from a0's libraries with that source,
against the after commit, ABBA, six rounds.

Measuring (2026-11-28, on the user's Linux laptop, Ryzen 5 7640HS, boost on, `powersave` governor, the desktop in
use): the same binary run three times and three times again differed by up to 42 % in a case and was slower in the
second batch in 36 of 75 values (the machine drifts over minutes), so sides are never run in blocks. Before and after
run alternately, six rounds in ABBA order (`target/harness-src/timing/ab.sh <before> <after>`, not committed), and a
case's change is the median of its six pairs' ratios (`filemar-timing compare`). The same binary against itself this
way: every value within −3.0 % and +4.7 %, none above 5 %. A case above 5 % is measured again alone (`--only`) in six
more paired rounds; the work stops when it stays above 5 %.

Found during M7, not part of the migration (each its own item after M7):
- Watcher batch: 1,000 changes take 12.1 ms at 100k items (`listing::apply_changes` alone, copy and name index outside
  the clock, already at h0), over the target of 5 ms.
- Bug, "Open folders with filemar" (2026-11-29, Linux, Hyprland): `~/.config/mimeapps.list` has
  `inode/directory=filemar.desktop;thunar.desktop;` under `[Default Applications]`, but `xdg-mime query default
  inode/directory` answers `thunar.desktop`. Not a desktop-specific list: `$XDG_CURRENT_DESKTOP` is `Hyprland`, and
  there is no `hyprland-mimeapps.list` nor any other `mimeapps.list` in the config or data folders, so filemar writes
  the file xdg-mime reads first. The cause is the desktop entry: xdg-mime takes the first entry of the line whose
  `Exec` program it finds, by the first word of `Exec` given to `command -v`, quotes included;
  `~/.local/share/applications/filemar.desktop`, written by `scripts/install.sh`, has
  `Exec="/home/dh/.local/bin/filemar" %U`, and `command -v '"/home/dh/.local/bin/filemar"'` fails, so xdg-mime skips
  filemar and answers Thunar (and `xdg-open` on a folder, which asks xdg-mime on a desktop it does not know, opens
  Thunar). `install.sh`'s `exec_arg` always quotes, while the platform's `desktop_entry::exec_arg` (the entry
  `default_fm` writes when none is installed, and autostart's) quotes only a path with reserved characters, as the
  desktop entry specification asks. Fix: `install.sh` quotes only then too (a path with a space stays quoted, which
  xdg-mime cannot read either; noted, not fixable on filemar's side), and the next install rewrites the entry.
- Bug, fixed before (a) in its own commit (2026-11-29, found by the list's comparison harness on both sides of
  (a0)): a press held on a selected item while a search replaced the items (the search box's delay running out)
  kept that item's bare number, and the release selected it in the hits: past their end it panicked in
  `Selection::set`. The A2 audit counted the pending press as safe, since `pointer.items_replaced` followed it by name
  after a reload (`follow_items`) and dropped it on navigation (`show_folder`); but a search's `begin_results` and the
  other emptyings of the items (a read from scratch, an unloaded tab, a saved search that is gone) called neither, and
  nothing tied the number to the listing it was taken from. Fix: the pending press keeps a `NamedRef` (an `ItemRef`
  with its name's hash) and is resolved on release, so a reload still finds it by name and other items let it go;
  the landscape's and the timeline's presses keep an `ItemRef` (their releases were already dropped by a changed
  scene or shown order). Checked against a search replacing the items, the other states kept between pointer or key
  events: the name tooltip kept a bare number that render read before the next paint (now an `ItemRef`); the rename
  in progress and the item to scroll to in the next paint went only with some emptyings (now with every
  `take_listing`); the hovered, pressed and drop rows are only compared while painting; the rubber band's start state
  is cleared by `Selection::reset`; type-ahead keeps text; a drag takes the selection when it starts.

M7 timing (ms, median of 12 runs at h0); each later substep adds a line below the table with its paired comparison's
largest change:

| case | 10k | 100k | 1M | after substep |
|---|---:|---:|---:|---|
| listing build | 0.688 | 7.11 | 71.0 | h0 |
| name index | 0.089 | 1.44 | 28.3 | h0 |
| sort name | 0.587 | 2.01 | 31.4 | h0 |
| sort name descending | 0.584 | 2.06 | 31.0 | h0 |
| sort modified | 0.282 | 1.33 | 16.5 | h0 |
| sort type | 0.547 | 1.89 | 27.4 | h0 |
| sort size | 0.299 | 1.54 | 18.4 | h0 |
| sort created | 0.286 | 1.30 | 16.5 | h0 |
| filter keystroke | 0.105 | 1.79 | 92.0 | h0 |
| filter chips | 0.017 | 0.500 | 13.6 | h0 |
| watcher batch 1,000 | 0.398 | 12.1 | 206 | h0 |
| group type | 0.206 | 2.76 | 56.6 | h0 |
| group modified | 0.222 | 2.88 | 67.9 | h0 |
| group size | 0.214 | 3.33 | 61.9 | h0 |
| type chip extensions | 0.005 | 0.085 | 1.32 | h0 |
| timeline skyline | 0.418 | 4.55 | 72.7 | h0 |
| library shelf | 1.02 | 7.86 | 105 | h0 |
| space tree | 0.298 | 11.8 | 138 | h0 |
| space spans | 0.028 | 0.304 | 11.3 | h0 |
| space treemap | 0.075 | 0.771 | 12.3 | h0 |
| calendar table | 3.53 | 44.6 | 469 | h0 |
| metro tree | 0.029 | 0.349 | 10.5 | h0 |
| metro map | 0.018 | 0.179 | 2.00 | h0 |
| landscape scan | 0.715 | 0.716 | 0.713 | h0 |
| landscape scene | 0.460 | 0.713 | 10.1 | h0 |

(a0) `173e45fc` → `55d27e60`, paired, six rounds: three cases above 5 % (filter chips 10k +16.3 %, watcher batch 100k
+5.5 %, metro tree 1M +18.8 %); measured again alone: metro tree within 2.3 %, but filter chips 10k +24.0 % and 100k
+7.5 %, watcher batch 100k +22.1 %. Neither `Filter` nor `apply_changes` changed. The after commit's libraries with
the before commit's tool source against before: filter chips 100k +2.0 %, 10k +9.8 % (a case of 16 µs), watcher batch
100k +5.6 %; so most of it came from the tool's new cases in the same binary (code layout, the heap before the case),
the rest from code layout in fs. Stopped here for the user's decision.

(a) `69e803ce` → `70cf1066` (fs and scenes unchanged: the two timing binaries are byte for byte the same), paired, six
rounds: select all 1M +14.7 %, select range 1M +12.3 %, select invert 1M +14.2 %, every other case within −1.1 and
+3.3 %; the selection cases alone, six more paired rounds: all within +4.6 % (1M within +0.7 %), so noise of the
same binary. Against h0 (`15a50908`, the shown cases from `55d27e60`): no case over its limit, the largest select
range 1M +5.1 % (limit 10 %), filter chips 10k +16.8 % under the floor; the target cases within −4.0 and +3.2 %.

(b) `d40c4206` → `f78db882` (only the app changed: the two timing binaries are byte for byte the same, as are the
total's binaries and those of (a)'s total), paired, six rounds, with the desktop in use (a browser at 20–40 % CPU):
filter keystroke 100k +9.6 %, space tree 100k +7.5 %, select all 1M +14.3 %, select range 1M +10.8 %, select invert
1M +19.4 %, metro tree 1M +6.8 %; these cases alone, six more paired rounds: all within −8.0 and +2.4 %. Against h0:
filter keystroke 100k +17.4 %, watcher batch 100k +9.1 %, sort modified 1M +7.4 % (filter chips 10k +17.3 % under the
floor); these three alone, six more rounds: filter keystroke 100k +1.3 %, sort modified 1M +2.3 %, but watcher batch
100k +23.5 % (12.1 → 15.3 ms), over the 5 % of a target case. The same pair of binaries passed (a)'s total, and this
case was +22.1 % alone at (a0) already (put down to code layout in fs then), so (b) did not cause it, but the rule
stopped the work here for the user's decision: (b) accepted, the watcher batch out of the total's stop rule for the
rest of M7 (decisions after M7b).

(c) `788559c0` → `359e037f` (only the app changed: the two timing binaries are byte for byte the same), paired, six
rounds: shown order 100k +14.6 %, select all 1M +12.6 %, select range 1M +6.4 %, type chip extensions 1M +5.3 %; these
alone, six more rounds: select and type chip within −3.2 and +1.5 %, but shown order 100k +32.1 % (in the same binary
between 1.8 and 8.2 ms from round to round, two modes, when it runs in one process with the selection cases); shown
order alone, six more rounds: within −2.6 %. Against h0: filter keystroke 100k +8.8 %, group type 100k +16.8 %, shown
order 100k +40.5 %, watcher batch 100k +21.7 % (reported only, decisions after M7b; filter chips 10k +14.7 % under the
floor); these alone, six more rounds: filter keystroke 100k +0.2 %, group type 100k +1.8 %, shown order 100k +1.0 %,
watcher batch 100k −1.0 % (14.0 ms). No case over its limit.

(d) `16b0f859` → `c51390c1` (only the app changed: the two timing binaries are byte for byte the same), paired, six
rounds: no case over 5 % (space spans 10k +5.4 % under the floor), the largest above it sort name descending 1M
+3.2 %. Against h0: filter keystroke 100k +6.4 % (filter chips 10k +17.4 % under the floor; select all 1M +6.9 % and
select invert 1M +6.5 % within 10 %; watcher batch 100k −2.8 %); filter keystroke alone, six more rounds: 100k −6.7 %.
No case over its limit.

(e1) `a1b34c00` → `d29fd247` (only the app changed: the two timing binaries are byte for byte the same), paired, six
rounds: sort name 100k +9.2 %, filter keystroke 100k +15.6 %, watcher batch 100k +10.4 %, select all 1M +7.1 %, select
invert 1M +10.1 %; these alone, six more rounds: all within −1.5 and +2.1 %. Against h0: landscape scene 100k +18.7 %,
watcher batch 100k +23.2 % (reported only, decisions after M7b; filter chips 10k +17.4 % under the floor); the
landscape scene alone, six more rounds: +0.5 %. No case over its limit.

Comparison harnesses (M2 `Term`, `Engine`; M7 (a0)–(d)): before a risky substep, a throwaway program (in the
scratch directory, never committed) is built once against the commit before and once against the commit after the
change (a path dependency on a worktree of each), runs the same inputs and writes its outputs to a file; the two files
are compared byte for byte: for `Term`, recorded
escape sequence streams (shell sessions, `vim`, `htop`, resize and alternate screen) and the resulting grids,
cursors and modes; for `Engine`, transfers over generated trees in temp folders (copy, move, delete, conflicts with
each answer, cancel at fixed checkpoints) and the resulting trees, outcomes and undo entries; for the list model,
listings with random edits, sorts, filters and selections and the resulting shown order, groups and selection. Any
difference stops the substep. The result (inputs, cases, "identical" or the difference) is noted here:

| substep | inputs | cases | result |
|---|---|---:|---|
| M2a `Term` | 5 recorded streams (`ls` with colors and combining marks, `nvim`, `less`, `top`, `bash` with OSC 0/7 and cursor queries), each at 3 sizes and scrollbacks, fed in random chunks with resizes; 400 generated streams (text, wide and combining characters, emoji sequences, C0, ESC, CSI with random parameters, SGR, all modes, OSC) with resizes | 2,478 dumps of rows, stamps, cursor, modes, title, folder, replies, `text` and `word_at` (119 MB) | identical; a one-character change in backspace made it differ |
| M2b `Engine` | 30 generated trees (files of 0 B to 300 KB, folders three deep, links to files and folders, dangling links, FIFOs, read-only files) with a target holding part of them again (copies, changed files, hard links); copy and move on one file system and across two (`/dev/shm` ↔ scratch), each with replace, skip and keep both for all, alternating answers, cancel by answer, cancel after the 1st and 3rd file copy; copy and move into the own folder, a folder into itself by path and through a link, delete, trash; undo and redo of every outcome through `undo::undo` | 1,020 operations, 820 conflicts asked, 1,320 undo/redo steps: outcomes, conflicts, trees (content hash, mode, mtime, link targets), progress phase | identical; inverting "for all" made it differ. The progress numbers are not compared: in the current code the count thread races with the transfer, so two runs of the same build differ there |
| M6g `terminal` | 300 sessions at random sizes (20–119 × 5–44) over generated output (text with wide, combining and emoji characters, SGR colors and attributes, the mouse modes 1000/1002/1003/1006, alternate screen, bracketed paste, cursor keys, cursor shape and visibility, titles, OSC 7 folders, cursor and device queries), 70 % with a resolved shell of each family; 400 random steps each: keys with modifiers, presses with click counts, drags, releases, hovers, wheels in lines and pixels, copy, paste, input method text, more output, clear, restart, follow; 200 tab terminal sequences of 150 steps (add, remove, remove exited, activate, hide, below, shell tab, the divider drag, save, park and restore) | 120,000 session steps (39,623 writes, 666 `cd` commands, 4,821 frames: row texts, widths, backgrounds, selection, cursor) and 30,000 tab terminal steps (83 MB) | identical; a page of one line less, a box drawing range one block shorter and a divider half a pixel off each made it differ. Root's divider and activate code was copied verbatim into the before side, since it lived in `app/` |
| M6h `TextInput` | 400 fields (one line, masked, forwarding keys, owner pastes, multi-line with 1–6 rows; 60–460 px wide) in a test window with the real text system; 250 random steps each through the window's event dispatch: keys with modifiers, typed text (emoji, combining marks, CJK, line breaks), input method compositions, commits and unmark, presses with 1–3 clicks, drags, releases, clipboard contents, `set_text`, `select`, `set_name`, `next_name_part`, `insert_pasted`, `select_all`, focus and blur, time, width changes, frames | 100,000 steps: text, selection and direction, marked range, horizontal scroll, focus, the area's goal, reveal and scroll offset, the undo history, events, clipboard, the input handler's answers (77 MB) | identical; an area that kept its goal column after the caret moved made it differ |
| M6i `PopupMenu` | 500 generated menus (items enabled or not, checks, partial, dots, bold, tooltips, indent, current, shortcuts, middle actions, headers with and without color, notes, separators, submenus up to three deep), opened plain, as menu bar menus, to choose on release, with and without a size limit, at random places; 200 random steps each through the window's event dispatch: keys, pointer moves, clicks, presses, releases and middle clicks (70 % on the menu), time short of and past the hover delay, frames, new menus | 100,000 steps: the owner's events, the actions and middle actions that ran, per menu in the open chain the highlight, focus, pointer inside, choose on release, open submenu, pending hover, sizes and scroll offset (20 MB) | identical; a release that chose without ending choose-on-release made it differ |
| M6k `prefs` | 300 cases (every page and searches, seeded settings, fake hosts), 60–180 random steps each through the window's event dispatch: clicks on the frame's controls, presses, drags and releases, wheel, typed text and keys, time around the typing pause, page changes, sections, outside settings changes, update states, window sizes, answers to the export and import file dialogs | after each step the settings TOML, painted texts, interactive elements with bounds and focus, hosts' calls, events; 35,558 steps, 170 MB per mode | accepted as successful by the user (2026-11-28); not run to a clean end. Observed: before (`8f9f8fc6`) against after (`7c94f57c`) over all 300 cases in both modes (redraw every step, and the notify mode) differed only in the About page's build number and commit (masked since) and in one case per mode where a worker's answer (the export's, an OS switch's state) showed one step later on one side, the same frames otherwise, from the harness's short wait for workers (3 × 3 ms with 12 processes running); the rerun with 3 × 25 ms and the sensitivity variants (a moved command's open details, a conflict not dropped, a dropped `cx.notify()`) was stopped at the user's request before its runs |
| M7a0 list model | 2,000 random listings (empty, up to 400 items, a fifth up to 20,000; names, extensions, folders, hidden items), 400 steps each: hidden toggles, filters (text, kind, size, extension chips), the landscape's kept folders, watcher batches of up to 40 changes, sorts by five keys, and every selection operation (only, toggle, range with and without add, all, invert, clear, reset, set, cursor and anchor, rubber band begin, apply with and without toggle, end), each rebuild followed by keeping only the shown items; the code before (`173e45fc`, copied verbatim) and `listing::shown` after in lockstep | 800,000 steps, 120,561 rebuilds: shown order, count, cursor, anchor, version, every item's flag, selected in order, the cursor's row | identical; a cursor kept on the first row after a rebuild that left none made it differ in case 1 |
| M7 notify mode (prefs) | the M6k prefs harness, after (`7c94f57c`) against variants of it, 300 cases each, run in `scripts/sandbox.sh` (both sides under one binary path, since a custom command's default program shows the running binary's path) | 35,558 steps per run and mode | the notify mode catches a missing `cx.notify()`: variant `noanswer` (the settings dialog's message handler no longer notifies after a worker's answer: an OS switch's state, the folder programs, an export or import done) differed in 216 of 300 cases (first in case 1: the folder programs page kept "Looking for programs …"), with a redraw every step it was identical. The first variant tried (a custom command's row toggling its details without `cx.notify()`) stayed identical in both modes: a click on an element with hover or pressed styles makes GPUI refresh the window anyway, so a sensitivity variant must drop a notify nothing else covers. The notify mode run twice: identical |
| M7a0 list (notify mode) | 300 cases (empty folders, up to 440 items, a tenth 1,000–2,500; names with umlauts, CJK, numbers, hidden items, folders with files, sizes up to 3 GB, times over three years around a fixed clock) in a test window of random size with the list alone, 80–220 random steps each through the window's event dispatch and the list's methods: keys (arrows, pages, Home, End with Shift and Ctrl, type-ahead, Ctrl+Space, Esc, Backspace), clicks (left, double, right, middle, with modifiers), presses, moves, releases, wheel, the filter and search text, quick filter chips, sorts, hidden items, every view but first person and platformer, grouping, selection commands and patterns, files changed on disk handed to the list as the watcher would, refresh, resizes, time, zoom, navigation into and out of subfolders, the inactive half; `173e45fc` against `55d27e60`, the after side twice and against variant `noreceive` (the list no longer notifies after taking its workers' results) | 43,610 steps per run: after each step the status text (without the free space), the selection, the shown count, the place, the view, the events and the frame's painted texts and interactive elements when it changed; 40 MB per run | identical before and after, identical twice; the variant differed in all 300 cases (first in case 1). Determinism needed: the folder's own time pinned after each change on disk, first person and platformer left out (their physics run on the real clock), the library's books below the folder printed sorted (hash order), the type names asked for once before the first case (the details view measures its type column again on a real-time retry while any is missing), and each one-off worker waited for where it starts plus a counter of running workers (both only in the throwaway patch). The harness found the pending press's crash on both sides (patched alike for the run, fixed in `d36919f5`) |
| M7b `Browsing` (notify mode) | the M7a0 list harness with the virtual clock, `70cf1066` (the code of `d40c4206`) against `f78db882`, the after side twice and against variant `noreceive` | 43,610 steps per run | identical before and after, identical twice; the variant differed in all 300 cases (first in case 1) |
| M7c `Grouping` (notify mode) | the M7a0 list harness with the virtual clock, `f78db882` (the code of `788559c0`) against `359e037f`, the after side twice and against variant `noreceive` | 43,610 steps per run | identical before and after, identical twice; the variant differed in all 300 cases (first in case 1) |
| M7d `Finding` (notify mode) | the M7a0 list harness with the virtual clock (its clock now also in `finding/`, where the search box's delay moved), `359e037f` against `c51390c1`, the after side twice and against variant `noreceive` | 43,610 steps per run | identical before and after, identical twice; the variant differed in all 300 cases (first in case 1) |
| M7e1 `ItemFacts` (notify mode) | the M7a0 list harness with the virtual clock and, on both sides, two more steps ("Calculate folder sizes"; showing or hiding the Dimensions or Duration column) and a PNG header with random dimensions in its `.png` files; `a1b34c00` (the code of `c51390c1`) against `d29fd247`, the after side twice and against variants `noreceive` and `nosizes` (a folder's size set in the listing but not recorded as known) | 43,920 steps per run (462 folder size and 422 column steps) | identical before and after, identical twice; `noreceive` differed in all 300 cases, `nosizes` in 44 (first in case 6) |
| M7a `ListCore` (notify mode) | the M7a0 list harness with the virtual clock, `69e803ce` against `70cf1066`, the after side twice and against variant `noreceive` | 43,610 steps per run | identical before and after, identical twice; the variant differed in all 300 cases. The first run without the virtual clock differed in one step of case 80 (an FSN frame one step later), from the clock (above), not from (a) |

Limits of the list's comparison harness (decided 2026-11-29): the waiting for each one-off worker in
`worker::start` and the counter of running workers stay in the throwaway patch, never in the repository. With the
workers serialized that way, the comparison cannot catch bugs that need workers to overlap (two answers racing, a
batch arriving between two others, a result landing while another worker still runs). First person and platformer
are left out only until their substeps: before them the harness patch gets a virtual clock (`anim::now` and the
views' `Instant` reads replaced by the harness's time, advanced by its steps), so both views run deterministically and
are part of their own comparisons. Built for (a) already, for every view: (a)'s first run differed once in the FSN view
(after Backspace the scene was painted in part one step longer), the same binaries alone gave the same output; the
landscape's live animations run on `anim::now`, and in the notify mode the frames they ask for are not drawn, so the
step a frame landed in depended on the machine's load. The harness's clock now stands for `anim::now` and the list's
`Instant` reads on the UI thread (type-ahead, the search box's delay, the band's and a drag's ticks, the columns'
retry), advanced 16 ms per step and by the steps that let time pass; the workers' batch timers stay real.

Risks and how they are contained:
- Hot paths in M7: the timing harness runs before and after each list substep; the plan does not change data layout,
  only ownership. A case more than 5 % slower stops the work and is reported.
- Behavior of `Term`, `Engine` and the list model (M2, M7): a comparison harness per substep (above).
- Command routing in M8: one part per commit; each commit's test plan names the commands it moved.
- Crate splits in M3: the `.po` embedding moves crates; the i18n check and a release build run after it.
- Wide mechanical renames (M3, M5): the string literals of every changed file are compared before and after.
