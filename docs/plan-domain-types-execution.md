# Plan: working through the domain-types findings

Status: **draft**, 2026-12-03. Companion to `docs/plan-domain-types.md` (the *source plan*). Step ids (`D1` … `D38`),
finding ids (`F12`, `A34`, …) and the decisions are the source plan's. This document does not repeat what a step
changes; it fixes the split into commits, their order, and the checks per commit.

---

## 1. Basis

- **Source plan:** 43 steps (D1–D38, D7 split into D7a–D7f, D8 into D8a and D8b), **508 findings**, **557
  references** from steps to findings, because 43 findings are split over several steps (appendix A). Every finding
  has a step.
- **Code:** the snapshot in `review.zip`, 17 crates, 141,936 lines of Rust. The archive has **no `.git`**, so the
  commit it was taken from is unknown.
- **The findings match the snapshot.** Spot checks: `Place { path: Text, kind: PlaceKind }`, `FileItem { ext_id: u16,
  attrs: u32, modified: i64 }` (56-byte assert in place), `OpError { path, message: String }`, `Settings::shortcuts:
  BTreeMap<String, String>`, `type TabId = u64`, `DriveKey(String)`, `WindowId::empty()`, `tree::scan::NONE`,
  `ModeId`'s hand-written `Debug`, `NO_FOLDER_COLOR`.
- **`docs/plan-small-fixes.md` (K1–K10) is independent of this plan** (decision 8) and not started in this snapshot.
  Each of its ten steps changes code that a step here changes too, so that step makes the small fix as well (the
  source plan names them under "Small fixes"; section 5 here names the commit). Whichever plan runs later skips what
  is done.

---

## 2. Corrections and decisions

Written into the source plan on 2026-12-03 (S0.5): its section "Decisions" (1–8) and the step texts. In short:

- Nine findings had no step: F21 → D3, F22 → D12, F38 → D16, F68 → D9 (errors) and D14 (options), C51 → D25,
  C52 and C53 → D7c, U6 → D28, NV5 → D27.
- Types placed where the crate graph allows them: `TagName`, `TagId`, `TagSet`, `TagBit`, `SavedSearchId`,
  `CompareId`/`JobId` in `filemar-fs`; `CommandId` and `ViewId` in core; `DateKind` from the calendar view to fs.
- Order: D8a before D7a; the removals listed in D7a happen in D7f; D24 before D18; D20 before D14; D32 before D35 and
  D37. An earlier step makes a type a later step is about when it needs it (`ByteVerdict` in D9, `DevicePath` in
  D7d).
- Stored forms: saved-search places as `::Search:<id>` (decision 5), typed input in canonical spelling (decision 6),
  runtime ids for records stored without one (decision 7).

---

## 3. Rules for every commit (additions to the source frame)

The source plan's frame holds. In addition:

- **Before each session:** `git status` clean, `git pull`, the branch builds.
- **One commit per sub-step** (`D7e2`, `D9c`, …). Message: `<id>: <what>`, body `Closes: …` and `Partly: …` with the
  finding ids and the small fixes (`K…`) it makes. Ids appear only in commit messages and plans, **never in source
  code or comments**.
- **At most 600 lines of code per file** (comments and docs not counted). A step that grows a file splits the module.
  Largest files today: `app/tab_bar.rs` 551, `drop.rs` 544, `commands/table.rs` 512, `app/sidebar.rs` 512,
  `app/palette.rs` 503 (raw lines).
- **Comments** only for what the code does not say; every new module starts with its `//!` comment (CLAUDE.md).
- **Entry check:** re-read the sub-step's findings and small fixes against the code; what is already done is skipped
  and named in the commit body.
- **Exit checks:** see section 6.

---

## 4. Before the first step (S0)

- **S0.1 Repository.** Work in a clone of the real repository (Codeberg), not in the archive. Confirm that it matches
  the snapshot (the spot checks of section 1); if it is ahead, the entry checks catch what changed.
- **S0.2 Baseline.** Toolchain 1.98.0 with clippy and rustfmt, target `x86_64-pc-windows-gnu`. Record that
  `cargo build --workspace`, `cargo clippy --workspace`, `cargo fmt --check`, `cargo run -p filemar-i18n -- check` and
  `cargo clippy -p filemar-platform --target x86_64-pc-windows-gnu` pass (or how the last one fails).
- **S0.3 Reference files.** Copies of real `settings.toml`, `session.json`, `tags.json`, `machine.toml`, an exported
  settings file and a favorites export, from a used installation and from a fresh one. They contain private paths:
  kept outside the repository.
- **S0.4 Format check.** A scratch crate outside the repository (path dependencies on `filemar-core`), not committed,
  no `#[test]`: it reads a folder with `Settings::load` / `Session::load` (and the tag index, the machine cache) and
  writes it to a second folder. Built once at the commit before a step and once after; the two outputs must be
  byte-identical for every reference folder, except where decisions 5 and 6 change a value on purpose. The
  inter-process messages (peers, forwarded targets, handoff) are checked by starting two instances in the headless
  sway of CLAUDE.md.
- **S0.5 Source plan update.** Written 2026-12-03; the updated `plan-domain-types.md` and this plan are the first
  commit in the repository.

---

## 5. Order and commits

Rows run top to bottom. An annotation in parentheses names the part of a finding a commit takes. The small fixes a
commit makes are named in its "What" column.

### Phase A1 – value types every layer uses

| Commit | What | Findings |
|---|---|---|
| D1a **done** | `Timestamp` in fs, every fs time field; adapters and users adapted | F12, P14, R5 (times) |
| D1b **done** | core times and durations | C37, C42, C19 (`at`) |
| D1c **done** | display, metrics durations, one clock in app and views (no `FileAge` yet) | U2 (dates), U8, LB6, CA3 (dates), TI6, FP8 (clock), PL12 (times), SC5 (times) |
| D2a **done** | `ItemKind` and `Attrs` (FileItem stays 56 bytes), `ATTR_*` private, every raw attribute test | F11, F13 (hard link), R5 (attributes), P3, U2 (attributes), V11, V14 (attributes), PV4, DL13 (attributes), CA4, SP6 (attributes), PL11 (raw bits), SC7 (raw bits) |
| D2b **done** | `ExtId`, `Ext`, `FileClass::of(&Ext)`, `FileType` for the type icon and name | F14, F16, LB3, TI11, PL6 (extension `0`), SP6 (classes), P3 (`FileType`) |
| D2c **done** | `Item { path, kind }`, `ItemKind` instead of `is_dir` | F6, F9, C4, C5, WG10 |
| D3a **done** | two-way enums in fs, term, remote | F8, F20, F21, F29, F47 (bool parameters), T9, R8 |
| D3b **done** | two-way enums in core, stored bools kept | C20, C29 |
| D3c **done** | two-way enums in the app and its widgets | A8 (bool arguments), A20, A44, A56, TB7, TB10, TB15, JB3, PF4, WG6 (directions), WG7 |
| D3d **done** | two-way enums in the views, `Orientation` shared | V9 (axis), V13 (bool parts), MT4, TI4 (stored setting), TI8, PL7 (directions), SC8 (directions), FP11, SP5 |
| D4a **done** | `Rgb`, `PaletteColor`, `Cmd::FolderColor(Option<PaletteColor>)` | C45, A9 |
| D4b **done** | `Rgba` conversions, `Palette::selection_tint`, `Tone` | U7, A67, OP17, TB13, WG13, TI13 (folder color, luminance), PL12 (folder color), V14 (color), FP14 (`rgb`), SC9 (class colors) |
| D5a **done** | id newtypes and the generic generator in fs and core, incl. `SavedSearchId`, `CompareId`/`JobId`, runtime ids | F66, F49, C16, C13 (id), C17 (id), C34 |
| D5b **done** | ids at the platform ports | P4, P17 |
| D5c **done** | ids in the app | A7, A19, A41 (id), A71, A75, TB3, TB4, TB8, TM2, IC1, IC2, SV3, OP2, JB1, RN3 (pids), DL6 (id), PF5 (id) |
| D6a **done** | `Option` and enums instead of sentinels in fs; `TagSet` in fs; K6 (`FolderSize` counts unreadable folders) | F13 (allocated), F18, F19, F23, F57 (bounds), F64 |
| D6b **done** | sentinels in core and platform | C28, C30, P13 |
| D6c **done** | sentinels in the app and views; K6 (Properties shows the minimum size and the unreadable folders) | V12 (core parts), L15, OP11 (sentinels), JB4, TB9, DL12, PL6 (size classes), SC5 (sizes) |

### Phase A2 – places (with the first tag types)

| Commit | What | Findings |
|---|---|---|
| D8a **done** | `TagName` (validated) and `TagId` in fs | C18 (tag names) |
| D7a1 **done** | `ServerPath`, one `ServerAddress`, `ArchivePath`, `PathKey`, `FileName`; K7 (`Secret` in the login types) | F2, F3, F4, F7, F10, F25, R3 (user), R4 (path text) |
| D7a2 **done** | `Place` as a sum type with `Display`/`FromStr` (`::Search:<id>`); text adapter for the later sub-steps | F1, F5 |
| D7b **done** | typed paths in the VFS and the engine; K3 (writers end with `finish` or `abort`), K6 (`LocalFs::list`, `list_paths` callers) | F40, F41, F52 |
| D7c1 **done** | stored and remembered places in core, `FavoriteList`, `ColoredFolder` | C1, C2, C3, C6, C12, C17 (paths), C21, C33, C38 (addresses), C52, C53, A5 |
| D7c2 **done** | one address parser | C7, C8, A34, A53, A76 |
| D7d1 **done** | folder readers take a `LocalPath`; This PC and share lists through ports of their own | P1 |
| D7d2 **done** | web addresses, XDG user folders and window titles typed | P2, P11, U1 |
| D7d3 **done** | drive letters and UNC paths (Windows), typed `Location` fields, `DevicePath` | P6, P7 |
| D7e1 **done** | navigation, tabs, address bar, one `Place::label()` | A40, A42, A45, TB2, TB6 (places), TB14, NV1, NV2, NV3, TL2 |
| D7e2 **done** | the file list and its loader | A33, L1, L2, L3, L8, L9, L19 |
| D7e3 **done** | place table, mount points, sidebar, shelf, drag and drop | A2, A4, SB7 (places), SH2, DR3, DR4 |
| D7e4 **done** | process services and dialogs | SV7, SV8, SY3, DL1, DL2 (places), PV2 (places), DL13 (paths) |
| D7f1 **done** | views navigate by `Place` (`Navigate`, `OpenInNewTab`, `Leaving`, `Found::Place`, `item_place`, `place_at`); fixes files inside an archive opening as folders | V3 (places) |
| D7f2 **done** | items at the view ports: `item_location`, drop targets as `Place`, transfer, trash and open events typed, `ViewHost::place_kind`/`local_path`/`is_archive_name` gone | V3 (items), V4 (place part) |
| D7f3 **done** | **removal of the adapter and of everything D7a lists as removed**, `ItemAt::nowhere`, `Targets::folder` as a place | V12 (`ItemAt`) |

After D7f: smoke run in the headless sway (navigation, address bar, tabs restored from a reference `session.json`,
This PC, trash, a tag, a saved search, an archive, a server folder, drag and drop, split view). Review item 7 is closed.

### Phase A3 – tags

| Commit | What | Findings |
|---|---|---|
| D8b **done** | tags as types everywhere else | F15, F17, C43, C44, L11, A61, A73, DL5, PF9, SV6, SB7 (tags), V4 (tags), MT6 (tags), SC5 (tags), A41 (drops by tag name) |

### Phase A4 – errors

| Commit | What | Findings |
|---|---|---|
| D9a **done** | `OpError { path, cause: OpCause }`, typed archive, rename, compare errors, `Digest`, `RegexError` | F30, F34, F45, F65, F67, F68 (errors) |
| D9b **done** | problems and reports in core and the i18n tool | C18 (problems), C19 (outcome), C31, C48, I6, I12 |
| D9c **done** | `ConnectProblem`, `HostKeyFingerprint`, `ConnectError` (in fs, the hub port is there), `RemoteError`, `PlatformFailure`, `PlatformError`, `DownloadError` (in core); K8 (keys that need a passphrase) | R1, R2, R7, P9, P18, DL2 (host key, error) |
| D9d **done** | `Notice { kind, severity }` for status line, address bar, notice channel | U5, A18, A49, A63, NV6, PF7 |
| D9e **done** | typed worker answers, worded where shown; `ByteVerdict` in fs | L4, L13, OP9, OP15, SY2, RN2, DR5, SV4, SV11, PV2 (answers), NV4, LB2, PL10 |

Review item 6 is closed after D9e.

### Phase A5 – modes, commands, keys, settings

| Commit | What | Findings |
|---|---|---|
| D10 **done** | `ClassicMode`, one `ViewId` in core; K2 (`ModeId::intern` capped at 64) | C24, C25 (sidebar part), C32, V2, V8, L16 |
| D11a **done** | `Key` everywhere a key is bound or shown, `FixedKey` | U4, A14, A26, TM5, PF8 |
| D11b **done** | `CommandId` (core) and `Binding` in `Settings::shortcuts` | C25 (keymap), C26, A13 |
| D11c **done** | the command table: `Scope`, `Submenu`, `MenuSlot`, typed arguments, one tooltip | A8 (indices), A9, A10, A11, A12, A15, A17, A27, TL1, WG5 |
| D11d **done** | view commands as enums, `ViewCmd::{Own, Shared}` made by `view_commands!`, `WindowCmd`, `SubmenuPart` | V1, A16, CA5, MT5 (commands) |
| D12a **done** | settings values typed at the boundary, `DatePattern` | C22, C23, C27, F22, I1, U3, A6 |
| D12b **done** | settings window: `SettingId`, `SettingsSection`, `Choice`, `ListEditor<T>` over today's records | A29, PF1, PF2, PF3, PF5, PF6, PF12 |
| D12c **done** | widgets: `DropdownSlot<K>`, `Selectable<K>`, `Bounded`, `Choice` groups | WG1, WG2, WG11, WG12 |

### Phase A6 – domain areas

| Commit | What | Findings |
|---|---|---|
| D24 **done** | `UnixMode`, `Owner`, FTP listing format | R6 |
| D18a **done** | `NodeId`, `NodeFlags`, node kinds, `Rect` in fs; K6 (disk usage scan counts unreadable folders) | F58, F59, F60, F61, F62 |
| D18b **done** | usage dialog and permissions; K6 (the dialog shows the count) | DL9, DL10 |
| D15a **done** | archive entries, formats, `FileStamp`, media formats in fs; K6 (`archive::walk`) | F24, F26, F27, F31, F63 |
| D15b **done** | the app's archive facade (also `JobSpec::Extract` and the extract dialog carrying `ArchiveFile`s), previews, icons | SV1, SV2, SV9, IC3, PV1, DL11 |
| D16a **done** | compare types in fs, copy-mark table; K10 | F32, F33, F35, F36, F37, F38, F39 |
| D16b **done** | compare cache into fs (on `ByteVerdict`; already keyed by `RelPath` with `PairStamp`/`Times` and `Verdict` values), compare bar | A21, A22, A23, A24, L5 |
| D17a **done** | `SavedSearch` typed; K6 (`search::walk` counts unreadable folders) | F54, F55, F56, F57 (rest) |
| D17b **done** | saved searches by id in the app, `SearchScope`, chips; K6 (the count in the search status) | A39, A54, A55, A74, L6, L7, DL4, FN1, FN2 |
| D13a **done** | `ProgramCall`, `ArgTemplate`, `Placeholder`, `ShellId`, switches | C9, C10, C11, C13, C14, C15 |
| D13b **done** | MIME types and `Exec` lines (Linux), one owner per shared rule; K1 (MIME comment cache) | P10, P12 |
| D13c **done** | the app's launches and shells; settings fields switch to `ProgramCall` | A48, A51, A65, TM1 |
| D20a **done** | update types in core | C39, C40, C41 |
| D20b **done** | updater, rsync program, cloud rows | UP1, UP3, UP4, SY1, SB4 |
| D14a **done** | operations in fs, rename options; K6 (`discard::measure` doc comment) | F28, F42, F43, F44, F46, F47 (rest), F48, F50, F51, F53, F68 (rename options) |
| D14b **done** | undo and jobs in core | C46, C47, C49, C50 |
| D14c **done** | the app's tasks, queue and jobs view | OP1, OP3, OP4, OP5, OP6, OP7, OP8, OP10, OP12, OP13, OP14, OP16, JB2, SV12 |
| D14d **done** | undo wording, dialog answers, update phase | A28, A37, A68, A69, A72 |
| D19a **done** | `TabStrip`, `TabState` parts, `SessionName` | C35, C36, C54 |
| D19b **done** | tabs carry their state; tab icon and highlight | A43, A47, A59, TB1, TB5, TB11, TB12, PF10 |
| D19c **done** | terminal layout, peers, screen geometry | TM3, RN3 (rest), RN4, SV15, SV16 |
| D21a **done** | platform leftovers at the ports; K1 (tray tooltip), K4 (`Stream::finish`) | P5, P8, P15, P16, P19 |
| D21b **done** | the app's side of them | RN1, SV13, A62, SV14, UP2, DL3, PF11, A31, A50, A70 |
| D22 **done** | translation runtime and tool | I2, I3, I4, I5, I7, I8, I9, I10, I11 |
| D23a **done** | terminal emulator; the painter reads `Attrs` and `Width` | T1, T2, T3, T4, T5, T6, T7, T8, T10, T11, TM8 |
| D23b **done** | terminal UI | TM4, TM6, TM7 |

### Phase A7 – the app's window parts

| Commit | What | Findings |
|---|---|---|
| D25a **done** | sidebar rows as `RowKind` (SB3 was already typed) | SB1, SB2, SB3, SB5, SB6, SB8, A58 |
| D25b **done** | shelf items (SH1 was already typed), `ShelfIx` | SH1, SH3, C51 |
| D26a **done** | the list's cache keys and worker jobs as named structs | L10 |
| D26b **done** | one implementation of shortcuts and terminals, `LinkKind` | L14 |
| D26c **done** | look state as `LookMode`, `LookChange` | L17 |
| D26d **done** | typed list events, requests and results | L18 |
| D26e **done** | `ClipRead`, `Prepared`, `DragId` | A35, A36 |
| D26f **done** | `BorderState`, `WinLayout`, `ShellIx`, `ShellMenuOp` | A46, A64 |
| D26g **done** (`docs/plan-columns.md` C8) | the trash's deletion date as a column of its own (Deleted, sortable like every column) beside the item's real modified date, which sorting, grouping and filtering use as everywhere (decided 2026-12-08) | L12 |
| D27a **done** | window parts and menus: `NetworkAction`, the pane row's `volume`, `FavoriteChange`, `PasteInto`, `NewEntry`, `ItemAccess`, `MenuSize`, `FilterOpen`, `SearchState`, the palette's `Entry` with `FolderSource`, `ToolbarItem`, `ToolButton`, `CustomButton`, `ToolIcon`, the picker's `LastRead`. Found done at entry: the network row's two verbs, the pane row's kind, `DeleteMode`, the focus `Step`, `Hidden`, `OpenPicker`, the preview target as an `Item` | A25, A30, A32, A38, A52, A60, A66, TL3, NV5 |
| D27b **done** | dialogs and drag source: `ServerLogin` and the connect dialog's `Filled`, `NeedsLogin` with the server folder, the drag's `Load` (own items with their `DragOrigin`, or another program's paths, whose kinds are not known), the preview's `RequestId`, `PreviewSource`, `TextRead`, `Dimensions` and `Press`, the sessions dialog's `Renaming` and `ReplaceCheck`, `SavedSearchProblem`, `DateInput`, the saved search built once from the input, the sync pair dialog's `DialogMode` and `RunId`, `MapTip`. Found done at entry: `TabSessionId`, the preview target as an `Item`, the typed `SyncFailure` and pair problem, the saved search's `DialogMode` | A57, DL6 (dialog part), DL7, DL8, DR1, DR2, PV3 |
| D28 **done** | icons, runner, widgets, stored files and trace; K5 (watchdog exit code 3). Found done at entry: the thumbnail stamp, the live generations, the places source and version, `Neighbor(Step)`, the home fallback. WG8: UTF-16 offsets are a type of their own, byte offsets stay `usize` (what `str` indexes with) | IC4, WG3, WG4, WG6 (roles), WG8, WG9, A1, A3, SV5, SV10, U6 |

### Part B – the views

| Commit | What | Findings |
|---|---|---|
| D29a **done** | K2 (`ViewSlots::left` with one flag per registry position, the `registry::empty_of` comment); `RenameAt::{Rows, At, Hidden}` (`ViewRename::rename_at`), `FinderHit::{NoRow, Gone, Found}`, the finder's `FinderInk`, `FinderTexts` and `FinderRow`, `TipId` (the view's id and a piece number), the views' origin as a `V2`; `into_itself` takes the host's `PathCase` and `CountRequest` the host's reader, so `filemar-view` no longer asks the platform. Found done at entry: the scroll bars per `Axis` (V9), the icon generation, the running search's stamp and the thumbnail stamp (V12), `DeleteMode`, `ZoomStep`, `Feed`, `Brightness`, a transfer's `TransferMode` (V13), the cloud state and the folder color (V14). Not made here: `art::class_index` goes with its last use (D36, D37); `art::ACCENT_KEY` stays, a color key of the textures' pixel format | V9 (rest), V10, V12 (rest), V14 (rest, without `class_index`), MT5 (tip id) |
| D29b **done** | `RunId` for a scan job's runs, sent with a worker's message as `OfRun<M>` (calendar, space) or a field of it (metro); the views' envelope and `ViewLife::receive` carry no number any more: the views that drop results by the list's load generation (first-person view, platformer, landscape, timeline) or by their own generation (library) send it in their message | V13 (rest) |
| D29c **done** | `ListKind::{Folder, Search { full_text }, Trash, Tagged, Compare { checksums }}` with the columns it adds by `match`, in `ListColumns` beside the two facts that hold for any kind (the cloud folder's status column, the compare column while the two lists are compared); the header's `HeaderGesture::{Idle, Pressed, Moving, Resizing}`, `ShownColumn`, `ColumnWidth` and `Click`; the header names its columns by the `ListKind`, the auto widths are measured for it, and `RowsStyle` has no cloud flag (the status column is painted when it is shown) | V6, V7 |
| D29d **done** | `Row` (a position in the shown order, beside `ItemIx` in `filemar-fs` `listing`; `view[row]` is the one way to the item) and `Rows` (a stretch of rows, iterated in both directions): the layout, the viewport's drop row, the pointer's hovered and pressed row, the groups' first rows (`GroupHead::first_row`, `Layout::Details::groups`), `row_of`, `Selection::select_range` and `ViewQueries::row_at`. The views convert at their edge where their own models count rows (the landscape's `Owner::Row`, the timeline's orders); those go with their steps | V5 |
| D30a **done** | `SubfolderCounts` with `CountRequest` and `Counted` (also the platformer's copy of the scan), `ItemFingerprint` with `Arrivals` (the removed and added items without the renamed ones), `FileAge` with one pair of limits (a day, two years; a time after now counts as recent in every view) | FP13, TI12 (fingerprint), SC6 (fingerprint) |
| D30b **done** | the `explore` module, used by the first-person view and the platformer in place of their copies: `ExploreAction`, `KeyBindings<A>` (stored as before, one key name per action; shown with `Key::label()`), `ActionSet<A>`, `Carried` (with `ItemAccess`), `Plate`/`PlateLine`/`PlateSide`, `Toast`, `Breadcrumbs` (64 folders in both views), `Visited`, `PanelHit<X>`/`PanelHits<X>` with the panel frame, the list style and the carried-files panel, `PixelCanvas`. With it the string key tables, the `u32` held masks and the `usize::MAX` button sentinels of both views are gone (FP4, FP5, FP6, PL4, PL5 in large part). Found done at entry: `rgb`, the `Leave` fallback | PL1 |
| D31 **done** | library: `Shelf::{Own, Sub(SubShelf)}` (the read contents are a `ShelfListing`), `Board::{Own { row }, Sub}`, an end piece only on a subfolder's shelf, `Spot::OWN_PLATE` and `selectable()`; `ShelvedKey`, `RowsKey`, `BoardInView`, `Shown` (the Shift anchor and the press), `SinglePress`, `Cover`, `SubBook`, `TipAt`, `SpotId` (only for the tooltip id; a drag compares the `Spot`); `ViewHost::dir_reader` and `path_case`, the crate no longer depends on the platform. Found done at entry: `path()` returns an `Item`. Run before D29, which it does not need | LB1, LB4, LB5 |
| D32 **done** | calendar: `Day` (today is an `Option<Day>`), `Year`, `DayRange` with its `DaySpan`, `CellPos`, `DayTotals`, `Option<HeatLevel>`, the `RangeKey`, `FlatKey` and `ItemsKey` structs, `Tip` (packed into a number only for the tooltip id), `MonthLabel`; the rest of CA3, which had no step: `FileId`, `FolderId::ROOT`, `Option` instead of `GONE`; `DateKind` moves to `filemar-fs` `listing` with `PerDate<T>` (one value per kind) and `ItemMeta::date`/`Listing::date`; `ViewHost::dir_reader`, the crate no longer depends on the platform. Found done at entry: `picked_paths` returns the items, the file class comes from the typed `Ext` | CA1, CA2, CA3 (rest), CA6, CA7 |
| D33 **done** | space: `Piece::{Node, Tail}` with `Tail { parent, first }` instead of the node `NONE`, `FlatItems` (a flat tree's list item per node, made from the nodes `flat` returns) and `FlatItem`; `Hit` with `HitOn::{Bar, Tile, Arc, Row}` (`Tile`, `SideRow` with `RowPart`); `SpaceLayout::{Icicle, Treemap, Sunburst}` matched exhaustively, a mode of another view paints nothing; `Span` for the window, `Framed`, an optional `Glide`, `Polar`, `RowLook`, the `ColorsKey`, `TilesKey` and `ItemsKey` structs, the tooltip's piece (a number only for the tooltip id), `SelectGesture` for a click; `ViewHost::dir_reader`, the crate no longer depends on the platform. Found done at entry: `usage::Rect` is a struct | SP1, SP2, SP3, SP4 |
| D34 **done** | metro: `StationId` (`StationId::TOP`), `StationRange` for a station's children, `Option` for the parent and the main child, `Map` indexed by station; `Option<LineId>` and the palette's `LineColor::{Flat, Ink}`; the per-kind looks by `match` on `StationKind` (`theme::radius`, `ring`, `LabelPlace::of`); `MapPoint`, `Span`, the `PlanKey` struct, `StationStart`, `YouMove`, `Waypoint::Gone(MapPoint)`, `CountHit`, `Ring` and `StationLook`, `MapTree`, the board's `Resize` and `Pointer`, the map frame's own tip; `MetroPrefs::board_width` as an `Option` (stored as before, 0 for the default), `top_name` as an `Option`, `DropTarget::{Station, TabFolder}`, `TIP_SEPARATOR` in `filemar-view`, `tree::scan_one` for a folder read as the tree's one top; `ViewHost::dir_reader`, the crate no longer depends on the platform. The rest of MT6, which had no step: `Mark::{Out, Leads, Matches}`, an optional `Found`, the `CutKey`, `ColorsKey`, `SetsKey`, `SearchKey` and `ItemsKey` structs, and `FindQuery::{TypeAhead, Filter}` in `filemar-view` with its `matcher` (also the landscape's beams, SC8). Found done at entry: tree nodes are `NodeId`s, the node flags a `NodeFlags` set (MT7) | MT1, MT2, MT3, MT6 (rest), MT7, MT8 |
| D35a **done** | timeline, the time model: `StackClass::{Folder, File(FileClass)}` (`FileClass` is ordered) with the segment colors by exhaustive `match`; the date shown as `AxisDate::{Kind(DateKind), Changed}` (`DateKind` has no changed time) with `DateKind::of_sort`; `When::{NoDate, At}`: the items without any time stand in a "no date" tower before the oldest one (`timeline.no_date`), `AxisTime::of_item` is gone; a date the file system does not record is still the date modified; `UnitSpan`, `Stretch::{NoDate, Unit}` for a label, a hit and the plaque, `LabelRow`; `ItemsKey`, `Anchor`, `AxisLabel`, `PlaqueKey`, `detail::Segment`; `TIP_SEPARATOR` | TI1, TI5, TI7, TI13 (separator) |
| D35b1 **done** | timeline: `Frame::orientation` with `lane()` (the screen `Axis` the time axis runs along), `along_by`, `sky_depth`, `sky_angle` and `age_angle` instead of a bool branched on; `TowerMove::{Along, Across, First, Last}` made by the orientation. Home and End without a keyboard item now go to the oldest and the newest tower (they were swapped) | TI4, TI9 |
| D35b2 **done** | timeline: `Row`, `SkyPos` and `TowerIx` with a `Copy` span type for `Tower::positions` and `Group::towers`, `Skyline` read by position and tower (`class(pos)`, `weight(pos)`, `base(pos)`, `pos_of_row`, `Index<TowerIx>`), `ItemVec<Option<SkyPos>>` in `Order` | TI2, TI3 |
| D35c **done** | timeline: `PressOn`, `SpotKind`, the tooltip ids and key structs, the rest of TI13 | TI10, TI11, TI12, TI13 (rest) |
| D36a **done** | first-person view, zones and looks: `FileClass` is the zone (`Spot::zone`, `Sign::zone`, the zones' order on ties as a table of classes in the layout), `zone_name` and `zone_color` by exhaustive `match`, the sprites as one named constant per class with `Art::sprite(class)`; its uses of `art::class_index` are gone. `SpriteLook { tagged, aimed, hidden, age: FileAge }`; `RoomTheme` with `RoomTheme::of` and `Art::surfaces(theme)`, the held weapon as `Weapon` with `Art::held(weapon)` and `Weapon::number` instead of its index, `CrosshairSize::arm` | FP1, FP7, FP10 |
| D36b **done** | first-person view, the room: `Vec<Cell>` with `Cell::Door(DoorIx)` instead of `u16` cells with two sentinels; `DoorIx` (`Room::door`, `doors()` with their ids, `door_of`), `WingId` with `WingId::HALL` (`Plan` indexed by it, `Plan::holds`, the wings private), `Target::Door(DoorIx)`, `Then::Wing(WingId)`, `Placement::Arrive(DoorIx)`; `Pose` (spawn, `view_of`, `Glide`, `Player::at`, `Door::seen_from` and `come_through`), `Facing` with `normal`, `angle` and `opposite` for a door's side, `CellPos` for door cells and file slots; `Opening::folder`. Not made: `SpotIx` and `SpriteIx`, because `Room::spot_of` gives the spot itself and the renderer the aimed `Target` (its `Aim` is gone); the door a player arrives at is looked up in the built room instead of counted | FP2, FP3, FP9 |
| D36c **done** | first-person view, records: `BuiltFor { view, content, wing }`, `Arrival`, `Walk { glide, then }`, `Beam { fired, then }`, the look's `Drag`, `Spawned` (keyed by the listing's name key instead of a hash of its own), `WeaponTexts`; `Fov` (stored as its degrees; degrees the settings do not offer become the nearest offered ones) and `MouseSpeed` (1 to 10, stored as the number) with `radians()` and `factor()`; the light's reach as `LightBand`s; the shared `TIP_SEPARATOR`; the matches over `Action`, `PanelHit` and the finder's `Source` exhaustive; the crate no longer depends on `filemar-platform`. Found done at entry: `PanelHit` with the view's `OwnHit::Door` (FP4), `KeyBindings<Action>` with `Key` (FP5), `ActionSet<Action>` (FP6), `Task` with `drop_mode`, `TransferMode` in `Pack` and the typed `Drop` command, `FolderVisit`, `Overlay::closed_by` (FP11), `Place` for the level's folder and `Then::Enter`, `Carried`, `Visited`, `Breadcrumbs` (FP12), `Plate`, `Toast`, `ViewId`, `ModeId`, `ClassicMode::Details` (FP14). Not changed: the door of the folder walked out of is found by that folder's name among the parent's items, because the list has no lookup by place | FP4, FP5, FP6, FP11, FP12, FP14 |
| D37a **done** | platformer, what an item shows: `Exhibit::{File(FileClass), Problem(FileProblem), House(HouseKind)}` instead of the picture with an art index and a critter's color (`FileProblem::color`, `Exhibit::height`, `HouseKind::takes_files`, `Stage::house_kind`; the backpack's own `HouseKind` is gone), the sprites by an exhaustive `match` over the class (`Sprites::of`), the overview's marks as `MarkShape::of(class)` and `mark_color(class)`; `art::class_index` is removed from `filemar-view` with this last use. `ObjLook { tagged, at, hidden, stack, age: FileAge }`, the bell's `rung: Option<f32>`, `CharacterFrame` with `Art::frame`, the pose as `Pose { kind: PoseKind, since }`. `ThemeId { family, variant }` made by `ThemeId::pick`, the themes as one table per family, `Theme::of` and `Theme::on(id, ground)`, `Art::tiles(id, ground)`, `Ground::{Surface, Cave}` for the theme and the course | PL2, PL3, PL9 |
| D37b1 **done** | platformer, the level's index spaces: `PartIx` (`of(row)`, `rows`, `prev`, `next`, `number`, `all`) instead of a part number divided and multiplied by hand, `ObjectIx` and `HouseIx` (`Level::object_at`, `house_at`, `object`, `house`, `objects_by_ix`, the bell rung and the reachability problems), the list position of entries, objects, houses, signposts and the overview's marks as `Row` (`Act::WarpPos(Row)`), `EntryKind::{House, File { size, count, fanned }}`, `Span` for the secret areas and the fanned stack, `Takeoff`; `BuiltFor { view, content, part, cleanup }` with `Course::cleanup`, `Anchor`, `SignGroup` and `GroupsFor`; one `Stack { front, first, members }` found by each of its files instead of four parallel maps (`Stacks::stack_of`, `fronted_by`, `Exhibits::gathered`); the `Signer` decides its rule once (`Years` with the date as `DateKind` or the changed time). Found done at entry: `SizeClass` with `pedestal_height`, `Sign::Ext(Option<ExtId>)`, `Sign::Size(SizeGroup)` (PL6); `Sign::NoDate` stays for files without the date or with one before 1970 | PL6, PL8 (index spaces) |
| D37b2 **done** | platformer, modes and records: `TransferMode` in `Act::{PickUp, Drop}` and `Backpack::drop` (`keys::drop_mode`), `LevelEnd::{Start, End}` for `show_part`, the goal's `Arrival::{Select, Use}`, `DiscardFrom::{Backpack, Folder}` with the files' `ItemAccess` in the trash check, `Overlay::closed_by` instead of comparing discriminants; the camera as a `V2` (also the scene's camera and character), `Transition { started, then }`, `Iris { opening, moving }`, `DropIn` with `LANDED`, `Spawned` (keyed by the listing's name key instead of a hash of its own), `Rang`, `Typed`, `ThemeFor`; the painting's canvas as a `SpriteArea`; the signs' and the ways' symbols as named constants, the shared `TIP_SEPARATOR`. Found done at entry: `Facing` for directions and `Events::edge: Option<Facing>`, the typed `Drop` command (its stored names stay `PlatDrop(false)` and `PlatDrop(true)`) (PL7); `Dropped`, `DropRefusal`, `Thrown`, `DiscardRefusal` worded by the HUD, the house with its kind (PL10); `ViewId`, `ModeId`, the folder color as `Rgb::to_pixel`, `Timestamp::now`, `house_lit` and `newest` with `Option<Timestamp>` (PL12) | PL7, PL8, PL10, PL12 |
| D37c **done** | platformer, file system work out of the view: where the folder's links lead (`LinkLeads::{Nowhere, Up, Elsewhere}` by `LinkTargets`), the next folder beside it (`next_folder_beside` with `Hidden`) and `FolderMarker::Repository` are services of `filemar-fs` (`listing`), read on the view's worker with the host's folder reader; the findings are one map of `LinkLeads` by name; the trash's room is asked of the host (`ViewHost::trash_room`), the Downloads folder is compared with the host's `PathCase` and the port's `Location`; the crate no longer depends on `filemar-platform`. Found done at entry: `PanelHit` with the view's `OwnHit` (PL4), `KeyBindings<Action>` with `Key` (PL5), `Attr::Hidden` and `NodeFlag::Denied` instead of raw bits, `Place` for the course's folders, the trash event without a run number. Left as it is: the house of the folder just left is found by that folder's name among the shown items, because the list has no lookup by place; findings stay keyed by name, which holds through a refresh that numbers the items anew | PL4, PL5, PL11 |
| D38a **done** | landscape and FSN, the view decided once: `ScapeMode::{Landscape, Fsn}` made from the list's mode (`of`, and `ruling` for the scene kept while another view shows the list) with the differences as its methods (`limits`, `enters_links`, `has_hinterland`, `shows_states`, `colors_by_age`, `navigates_tree`, `has_info_panel`, `hint`, `overview`, `focus`), carried by the frame, the scene's key, the scan's source and the camera's placing instead of a `bool`; `SceneKey` as a struct with `differs_only_in_prune`; `PlacedFor` (no empty path for "not placed"), the daylight's `Lit`; the scan's reader from `ViewHost::dir_reader`, the crate no longer depends on `filemar-platform` | SC1, SC6 (scene key), SC9 (reader) |
| D38b **done** | landscape and FSN, the scene's index spaces: `BlockId` (`BlockId::ROOT`), `RoadId`, `MemberIx` and `Span`, the scene indexed by them (`scene[block]`, `scene[road]`, `scene[member]`, `member_of`, `road_with`, `group_at`), a `Group` with `platform`, `blocks()`, `boxes()`, `box_at` and `box_of` instead of block arithmetic, `Option<BlockId>` in the stage's node index instead of `NO_BLOCK`; the frame's order as `Seen<PaintEntry>` with `PaintEntry::{Block, Moving(MovingIx::{Sink, Glide})}` instead of block numbers from `LIVE_BASE`, `Seen<T>` for the buffers of blocks, labels, road signs and cones; `Owner::Row(Row)` and `Owner::Behind(Behind::{Parent, Sibling(SiblingIx), File(FileIx)})`, the `Hinterland` as parent, siblings and files (its `BehindKind` and the entry list with the parent at 0 are gone, the shown folder is left out by its name as the file system has it); `DirSource::{Shown, Scanned { tree, node }, Unscanned}` decided once per folder; `LineUnder::{Road, Wire}` for the line under the pointer, `Pick::{Alone, Toggle}`, `DropTarget`, the live changes' `Since<T>`, `Gone`, `Gliding` and `LiveBlock`, `Grown::Node` and `DropHint::Node` with named fields, the glide's `Origin::{Moved, New}`, a `Leg`, the ground's `Lit`, the states' `SyncedFor`. Found done at entry: `KnownSize` (the finding's `FolderSize`), `Option<Timestamp>`, `NodeFlags` and `NodeFlag` from `filemar-fs`, `TagSet`, `NodeId` in `Owner::Node` | SC2, SC3, SC4, SC5, SC6 (records) |
| D38c **done** | landscape and FSN, keys, motion, ways and texts: the walking keys as `WalkKey` made from `Key` with a `KeysHeld` of named keys instead of key text and bits; the camera's `Motion::{Still, Flight, Ride}` instead of two options that exclude each other, a flight's and a ride's `Underway { camera, arrived }`; `Descent` (the folder names from a folder down to one below it, `Descent::between`) with `Reached { platform, whole }` instead of `strip_prefix` and name lists at every use, `TrailStep { folder, sub }`; the map's `Placed`, `MapPress` and `MapDrag::{NotMine, Pending, Look}`, a `Star`; the information panel as `InfoPanel { kind, total, hidden, path }` instead of four lines filled by index; one `pp` in the new `screen` module with `v2_of` and the one `fill` (K9). Found done at entry: the search as `FindQuery` and the next match's `Step` (SC8), `ZoomStep`, the rename detection's `ItemFingerprint` and `Arrivals` (SC6), the class colors as `ClassColors`, `Timestamp::now` instead of `unix_now`, the typed view and mode ids and commands (SC9), picked items as `Item` (SC7). Not made: folders stay paths in `Placed`, the pruned folders, the trail, a pending arrival and the changed folders, because the list core's `folder()` and the scan tree's `path()` give paths (SC7); `P2` stays in the UI-free model beside `V2`, as the small fix decided; the `filemar-platform` dependency left in the timeline's `Cargo.toml` is unused | SC6 (rest), SC7, SC8, SC9; K9 |

D31–D38 run in any order after D29 and D30, except D32 before D35 and D37. Review item 13 is closed after D30b.

Commits in total: 1 (S0.5) + 87.

---

## 6. Checks per commit

Always: `cargo build --workspace`, `cargo clippy --workspace`, `cargo fmt --check`. In addition:

| When | Check |
|---|---|
| a message id is added or removed (expected in D6c, D7e1, D9, D11a, D12c, D14c, D17b, D18b, D21a) | `cargo run -p filemar-i18n -- update`, then `check` |
| the diff touches `filemar-platform/src/windows` or a type its adapters build (expected in D1a, D2a, D3a, D5b, D6b, D7d, D9c, D13b, D21a) | `cargo clippy -p filemar-platform --target x86_64-pc-windows-gnu`; if it fails on dependencies, the Windows part is read and the commit says so |
| a type reachable from a stored file or an inter-process message changes (expected in D1b, D3b, D5a, D6b, D7a2, D7c1, D8b, D10, D11b, D12a, D13a, D13c, D17a, D19a, D19b, D19c) | format check S0.4 against every reference folder |
| the catalog code changes (D22) | `cargo run -p filemar-i18n -- update` leaves `filemar.pot` and every `.po` unchanged |
| the step's "done when" (table below) | `rg` over `crates/`; the count must reach the target |

**Done when** (baseline: hits / files in the snapshot):

| Step | Pattern | Today | Target |
|---|---|---|---|
| D1 | `as_secs() as i64` | 12 / 11 | 0 |
| D1 | `UNIX_EPOCH` | 20 / 15 | only in `Timestamp`, the id seed (`ids`) and the temp-folder age (`temp_dir`) |
| D1 | `SystemTime::now()` | 14 / 14 | same three places |
| D1 | time tests against `0` (`modified > 0`, `t > 0`, `newest <= 0`, …) | no reliable pattern, read by hand | 0 |
| D2a | raw attribute bits (`& ATTR_`, `ATTR_… != 0`, `ATTR_… \|`) | 68 / 32 | 0 outside `Attrs` |
| D4 | hand color conversions (`as f32 / 255.0`, `from_be_bytes([0`, `0xFF00_0000`, `as u32) << 16`) | 18 / 12 | 0 outside `Rgb`/`Rgba` |
| D4a | `NO_FOLDER_COLOR` | 11 / 5 | 0 |
| D5 | `type TabId`; `fn empty()` on the session ids (one macro for `WindowId` and `GroupId`); `ParentWindow(0)` | 1; 1 definition, 1 use; 10 / 7 | 0 |
| D6 | `u16::MAX`, `u32::MAX`, `u64::MAX`, `usize::MAX` | 7, 28, 17, 25 | each remaining hit is arithmetic, not "none" |
| D7f | `PlaceKind::of(` | 19 / 11 | 0 |
| D7f | `.into_path()` | 23 / 15 | 0 |
| D7f | `kind_of(` | 22 / 18 | 0 |
| D7f | `name_in(`, `scheme_len`, `parent_of(` | 6 / 5, 9 / 7 | 0 |
| D7f | `is_remote(` | 41 / 30 | 0 |
| D7f | `PLACE_RULES` / `place_rules()` | 22 / 16 | only where an address is parsed |
| D7f | `::ThisPC` and the place prefixes | 15 / 3 | only in `Place`'s text form |
| D8b | `TagMask` | 48 / 17 | 0 |
| D9 | `Result<…, String>` | 35 / 20 | 0, except `windows::pipe_security` (no finding names it) |
| D9 | `message: String` | 7 / 7 | only the `.po` entry's text (`gettext::po`); `OpError`, `SyncRun`, `UpdatePhase::Failed` and the parameters feeding them are typed |
| D10 | `ModeId::DETAILS` / `LIST` / `TILES` … | 41 / 16 | no `match` over these constants; `ModeId::classic()` and exhaustive `ClassicMode` matches |
| D11 | `ViewCmd::new(` | 29 / 7 | 0 |
| D11 | `format!("{cmd:?}")` as a key | 2 / 1 | 0 |
| D13b, D21a | `lock().unwrap()` (K1) | 4 / 2 | 0 |
| D16a | copy words as literals in `compare::files::keep` (K10) | `"copy of "`, `"kopie von "` | only in the table in `path::naming` |
| D18 | `Node::HIDDEN` / `LINK` / `DENIED` / `FOREIGN` | 27 / 10 | 0 outside `NodeFlags` |
| D28 | `exit(0)` in the watchdog (K5) | 1 | the named exit code 3 |
| D29 | `ViewSlots::left: u64` (K2) | 1 | one entry per registry position |
| D29–D38 | `filemar_platform::current()` in the view crates | 15 (view 1, calendar 3, fps 1, library 2, metro 1, plat 3, scape 1, space 2, timeline 1) | 0 |
| D30b | the copied explore functions (`key_label`, `chain`, `keys_bit`, `paint_crumbs`, `plate`, `label_colors`) in fps and plat | 12 / 6 | each once, in `filemar-view` |
| D38 | `fn pp` in scape (K9) | 5 / 5 | 1 |

Smoke runs in the headless sway (CLAUDE.md), with a copy of a reference config folder: after D7f (list above), D9e
(an error per kind: missing folder, denied folder, server login, failed copy), D11d (changed shortcuts from the
reference `settings.toml` still work), D12c (every settings page opens and saves), D14d (copy, move, trash, undo,
redo, a conflict, the jobs view), D19c (tabs, groups, split view, terminals, a tab moved to another window), D38 (each
view opens).

---

## 7. Tracking and end

- A finished commit marks its row **done** in this plan and the step in the source plan (nothing is renumbered).
- A finding is closed when its last step is done; appendix A lists the findings that span steps.
- When the last row is done, review items 6, 7 and 13 get their state in `docs/review.md`, then both plans are deleted
  (one commit).

---

## Appendix A – findings split over several steps

U2: D1, D2 · R5: D1, D2 · PL12: D1, D4, D37 · SC5: D1, D6, D8, D38 · C19: D1, D9 · F13: D2, D6 · V14: D2, D4, D29 ·
DL13: D2, D7e · TI11: D2, D35 · PL6: D2, D6, D37 · PL11: D2, D37 · SC7: D2, D38 · F47: D3, D14 · A8: D3, D11 ·
WG6: D3, D28 · V9: D3, D29 · V13: D3, D29 · TI4: D3, D35 · PL7: D3, D37 · SC8: D3, D38 · FP11: D3, D36 · A9: D4, D11 ·
TI13: D4, D35 · FP14: D4, D36 · SC9: D4, D38 · C13: D5, D13 · C17: D5, D7c · A41: D5, D8 · RN3: D5, D19 ·
DL6: D5, D27 · PF5: D5, D12 · F57: D6, D17 · V12: D6, D7f, D29 · DL2: D7e, D9 · SB7: D7e, D8 · PV2: D7e, D9 ·
V4: D7f, D8 · C18: D8, D9 · F68: D9, D14 · PL10: D9, D37 · C25: D10, D11 · MT5: D11, D29 · TI12: D30, D35 · SC6: D30, D38
