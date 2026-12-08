# Plan: domain types instead of text, numbers and flags

Status: **final**, 2026-12-03. The decisions are made, and the corrections found while planning the work (findings
without a step, types in a crate that cannot hold them, order conflicts) are in the step texts. The commits, their
order and the checks per commit are in `plan-domain-types-execution.md`. Every Rust file of the workspace (without
`3rdparty/`) was read line by line; the second part of this document lists the findings (508, each with an id such
as `F1` or `A34`). This first part orders them into refactoring steps.

The rules the steps enforce:

- Every concept with domain meaning is a dedicated type (enum, newtype, value object), never a raw string, a raw
  number or a generic container that has to be parsed or inspected again later.
- A value that can be one of several kinds is a sum type with one variant per kind, and every function takes and
  returns that type.
- Text exists only at system boundaries (persistence, network, clipboard, display, user input, command line, other
  programs' output) and is converted there exactly once.
- Kind-specific behavior is a method on the type with an exhaustive `match`, not scattered checks of prefixes,
  sentinel values, bit masks or tags.
- The size of a refactor is no reason to skip it; large steps are split into sub-steps.

## Frame for every step

- **Stored formats stay byte-identical.** A typed value serializes to exactly the text or number stored today
  (`#[serde(try_from = …, into = …)]` or a hand-written `Serialize`/`Deserialize` at the type), so `settings.toml`,
  `session.json`, exported settings, saved searches and the inter-process format do not change and no migration is
  needed. The exceptions are decisions 5 and 6. A step that cannot keep a format for another reason stops and asks
  first; no migration code is written.
- No `#[test]`s are written.
- New UI texts are message ids with entries in `en.po` and `de.po` (`cargo run -p filemar-i18n -- update`, then
  `check`).
- Every step, and every sub-step (`D7a`, `D7b`, …), builds, is clean in `cargo clippy --workspace` and `cargo fmt`,
  and is its own commit. Steps touching Windows code are also checked with `cargo clippy -p filemar-platform --target
  x86_64-pc-windows-gnu` (if that fails on dependencies, the Windows part is read instead and the commit says so).
- Bottom up: a new type lives in the lowest crate that needs it, and the crate boundaries stay as they are
  (`filemar-fs` and `filemar-core` have no UI and no platform code, all OS code is in `filemar-platform`, a view crate
  depends only on the layers below it, never on the app or another view). So a concept owned by a higher crate can
  have its value types lower down: tags are core's, but `TagName`, `TagId` and `TagSet` are in `filemar-fs`, because
  places, sorting and grouping use them.
- When a step needs a type that a later step is about, the earlier step makes the type and the later step uses it
  (the step texts name these cases).
- `plan-small-fixes.md` is independent of this plan; neither waits for the other. Where a step changes the same code
  as one of its steps (`K1` … `K10`), the step makes that small fix too, as that plan describes it and with its
  decisions; the step text names it under "Small fixes". Whichever plan comes later skips what is done.
- No old and new API side by side after a step: the carrier a type replaces (string constants, parse helpers, bool
  parameters, sentinel constants) is removed in the same step. A step split into sub-steps may keep a thin adapter
  between them; its last sub-step removes it.
- When a lower type changes, the view crates are adapted mechanically in the same step (they must build); their own
  findings are fixed in part B.
- No `_ =>` arm over filemar's own enums where a new variant must be handled; matches on own types are exhaustive.
- Each step lists the findings it closes; the step text says what to do, the finding gives the places.
- Steps keep their numbers; a finished step is marked **done**, nothing is renumbered.

## Decisions

Made 2026-12-03.

1. **Stored formats unchanged:** every typed field keeps today's stored text, including the magic place texts
   (`::ThisPC`, `::Tag:…`), the keymap keys (`SortDescending(true)`) and the bools in the settings. Exceptions:
   decisions 5 and 6.
2. **Times:** `Timestamp` wraps a `NonZeroI64` of Unix seconds, so `Option<Timestamp>` keeps `FileItem` at 56 bytes;
   the instant 1970-01-01 00:00:00 counts as unknown, as `0` does today.
3. **Keymap ids:** a `CommandId` type whose stored form is exactly today's key text, produced by a table per command
   instead of `Debug`; no change for existing settings.
4. **Shared parts of the explore views:** the code the first-person view and the platformer share by copy becomes one
   module `explore` in `filemar-view`.
5. **Saved-search places are stored by id:** `Place::SavedSearch(SavedSearchId)` is written as `::Search:<id>`, so
   its text converts without the settings. Today the text is `::Search:<name>`; tabs that show a saved search when
   the new version first starts are not restored. No migration code.
6. **Typed input is written in its canonical spelling:** text the user typed and that is parsed into a type
   (saved-search extensions and dates, custom command arguments, working folder, extensions and program,
   folder-program and custom-shell arguments, the rsync remote, the remembered server address) is written in the
   type's spelling from the next save on. Today's files still load, because the parsers accept today's spellings.
7. **Runtime ids for records stored without one:** custom commands, folder programs, favorites and saved tab
   sessions get ids made when the file is read; the ids are never written.
8. **`plan-small-fixes.md` stays independent** (frame): no order between the two plans; overlapping small fixes are
   made by the step that changes the same code.

---

## Part A – filemar without the views

### Phase A1: value types every layer uses

#### D1 Times **done**

- `filemar-fs`: `Timestamp` (Unix seconds, `NonZeroI64`, decision 2) with `now()`, `local()`, ordering and
  differences as `Duration`; every time field becomes `Option<Timestamp>`: `FileItem::{modified, created}`,
  `ItemMeta::{modified, created, accessed, changed}`, `Listing::times`, `ArchiveEntry`, compare files and link pairs,
  `tree::Node`, `vfs::Entry`, rename sources, `Vfs::set_modified(Timestamp)`, server meta (`secs(Option<u64>)` keeps
  `None`). `DateFormat::write` and `ui-base` `format::date` take `Option<Timestamp>` and print "unknown" from `None`.
- `filemar-core`: session times (`closed_at`, `saved`) and job times become `Timestamp`, durations become
  `Duration` (update delays, intervals); stored as the same `i64` seconds.
- `filemar-ui-base`: `theme::metrics` durations in one unit (`Duration`).
- One clock: every "seconds since the epoch from `SystemTime`" copy (timeline, fps, plat, scape, scenery, houses,
  `lib::unix_now`) calls `Timestamp::now()`; age questions (`now - modified < 7 days`) become `Timestamp::age()`.
  FP8 gets only the clock here; `FileAge` itself is made in D30.
- Done when no `as_secs() as i64`, no `modified > 0` / `!= 0` / `<= 0` time tests and no `UNIX_EPOCH` outside
  `Timestamp` remain.
- Findings: F12, C37, C42, U2, U8, P14, R5 (times), LB6, CA3 (dates), TI6, FP8, PL12 (times), SC5 (times), C19 (`at`).

#### D2 Item kind, attributes and extensions **done**

- `filemar-fs` `listing`: `ItemKind::{File, Folder, Link { to_folder }, …}`, an `Attrs` bit-set newtype with named
  queries (`is_hidden`, `is_system`, `is_read_only`, `cloud_state() -> CloudState`), and the listing's removed mark
  as listing state of its own. `FileItem` keeps 56 bytes: kind and attributes share the `u32`, behind accessors. The
  `ATTR_*` constants become private to the type.
- Extensions: `ExtId` newtype with `Option<ExtId>` instead of `0`; a case-folded `Ext` value type; `FileClass::of(&Ext)`
  instead of `of_name(&str)` and extension text compares.
- `name + is_dir` pairs and `(path, bool)` pairs become an `Item { path, kind }` or take `ItemKind`
  (`split_name`, `free_name`, `rename_selection`, `ItemPath` accessors, custom command targets).
- Ports: `Icons::needs_item_icon(ext, attrs: u32)` and the remote meta builders take and return the types; the
  views' raw attribute tests and `class_index` lookups go through them.
- Done when no `& ATTR_` / `ATTR_… != 0` remains outside the `Attrs` type.
- Findings: F6, F9, F11, F13 (hard link part), F14, F16, P3, R5 (attributes), U2 (attributes), V11, V14 (attributes),
  PV4, DL13 (attributes), CA4, SP6, LB3, TI11, PL6 (extension `0`), PL11 (raw bits), SC7 (raw bits), WG10, C4, C5.

#### D3 Directions, sides and other two-way choices **done**

- One small enum per concept, in the lowest crate that needs it: `SortDirection::{Ascending, Descending}` (fs),
  `Step::{Next, Previous}`, `ZoomStep::{In, Out}`, `Half::{Left, Right}` for split views and compare sides,
  `Orientation::{Horizontal, Vertical}` and `Axis::{Horizontal, Vertical}` (ui-base), `TerminalPlacement`,
  `ResultsIn::{CurrentTab, NewTab}`, `RunMode::{Preview, Run}`, `HistoryStep::{Undo, Redo}`, `Overwrite::{Ask, Replace,
  Skip}` for extraction, `MoveMode`, `SelectGesture::{Only, Toggle, Add}`.
- Every `bool` parameter and field that selects one of two behaviors takes the enum; `Option<bool>` for "none, left,
  right" becomes `Option<Half>`.
- Stored bools (`terminal_below`, `search_new_tab`, `sort.descending`, `vertical`) keep their stored form (decision 1).
- The names in this step are binding over the names the findings suggest (`Direction`, `Toward`, `Side`, …);
  `Direction` is taken in core (`cloud::rsync::Direction`). The metro view's own `pub(crate) Orientation` is replaced
  by the shared one.
- The listing's selection and visibility flags become `SelectMode::{Replace, Add}` and `Hidden::{Show, Hide}`, its
  anonymous results named structs (F21).
- Findings: F8, F20, F21, F29, F47, C20, C29, A8 (bool arguments), A20, A44, A56, TB7, TB10, TB15, JB3, T9, R8, PF4,
  WG6, WG7, V9, V13 (bool parts), MT4, TI4 (stored setting), TI8, PL7 (directions), SC8 (directions), FP11, SP5.

#### D4 Colors **done**

- `filemar-core`: `Rgb` with `to_rgba()` (ui-base side), `luma()`, `text_on()`; `PaletteColor::{Red, …, Gray}` with
  `message_id()` and `rgb()`; `folder_colors::PALETTE` and `tags::gray()`/`defaults()` index nothing by position.
- `filemar-ui-base`: one `Palette::selection_tint()`, one `Tone::{Error, Warning, Success}` with `color(p)`; every
  hand conversion (`rgb.0 as f32 / 255.0`, `0xFF00_0000 | c.0 << 16 …`, `u32::from_be_bytes([0, …])`) and every
  luma threshold goes through `Rgb`/`Rgba` methods.
- `Cmd::FolderColor(Option<PaletteColor>)` instead of `u8` with `NO_FOLDER_COLOR = u8::MAX`.
- Findings: C45, U7, A9, A67, OP17, TB13, WG13, TI13 (folder color, luminance), PL12 (folder color), V14 (color), FP14
  (`rgb`), SC9 (class colors).

#### D5 Identities **done**

- Newtypes for every id, each with its stored form unchanged: `TabId` (today a type alias), `JobId`, `Pid`,
  `SavedSearchId`, `SyncPairId`, `ShellId`, `CustomCommandId`, `FolderAppId`, `FavoriteId`, `CloudId { provider,
  account }`, `DriveKey` built from a typed place, `TipId` per view, `NodeId` for tree nodes (used in D18).
- `SavedSearchId` and `CompareId`/`JobId` live in `filemar-fs`, where saved searches, the job queue
  (`transfer::job_queue`) and `Place` are; D7a needs them.
- Custom commands, folder programs, favorites and saved tab sessions have no stored id: their ids are made when the
  file is read and never written (decision 7).
- `ids::new_id()` returns the caller's id type (generic constructor), not `String`.
- No "empty id" values: `WindowId::empty()`, `GroupId::empty()`, `ParentWindow(0)`, parked shell `0`, folder
  generation `0` become `Option<…>`; the window link's sentinel id disappears.
- Ids folded into one number by bit tags (tab, shell and cache keys) become enums.
- Findings: F49, F66, C13 (id part), C16, C17 (id part), C34, P4, P17, A7, A19, A41 (id part), A71, A75, TB3, TB4, TB8,
  TM2, IC1, IC2, SV3, OP2, JB1, RN3 (pids), DL6, PF5 (id part).

#### D6 Number sentinels in fs and core

- `Option` instead of `u64::MAX`, `usize::MAX`, `0` and `0.0` meaning "none", "unknown" or "default":
  `sort_indices_ranked` ranks, `NameIndex::built_for`, criteria bounds (`min_size`, `max_size`, `sized`),
  `TrashBin::trash_room`, `SectionLayout::position`, layout sizes (`preview_width`, `shelf_height`), split ratio,
  allocated sizes.
- `FolderSize::{Unknown, Exact(u64), AtLeast(u64)}` for every "size plus exact flag" pair.
- `SizeGroup` and `DateGroup` enums with their bounds and labels instead of parallel arrays and positions.
- `TagSet` (F19) is made here, in `filemar-fs` (sorting and grouping use it); core's `TagList` hands it out (D8).
- Small fixes: K6 for folder sizes (the count of unreadable folders on `FolderSize`, shown as a minimum size in
  Properties).
- Findings: F13 (allocated), F18, F19, F23, F57 (bounds), F64, C28, C30, P13, V12 (core parts), L15, OP11, JB4, TB9,
  DL12, PL6 (size classes), SC5 (sizes).

### Phase A2: places

The core of review item 7. A place is one sum type from the parser to the session; text exists only in the address
bar, at the stored form and in display.

#### D7a The `Place` type in `filemar-fs` **done**

- `enum Place { Folder(LocalPath), Archive(ArchiveLocation), Remote(RemotePath), ThisPc, Trash, Jobs,
  Shares(ServerName), Tag(TagId), SavedSearch(SavedSearchId), Compare(CompareId) }` with `parent() -> Option<Place>`,
  the capability questions (`takes_items`, `items_renamable`, `items_local`, `is_virtual`, …) as exhaustive matches,
  and `Display`/`FromStr` producing exactly today's stored texts, except `::Search:<id>` instead of the name (decision
  5). The payloads come from D8a (`TagId`) and D5 (`SavedSearchId`, `CompareId`).
- `ArchiveLocation { file: LocalPath, format: ArchiveFormat, inner: ArchivePath }`, `ArchivePath` as segments (no
  `""` for the root).
- `RemotePath { server: ServerAddress, path: ServerPath }`, `ServerPath` as segments; one `ServerAddress` (merging
  `remote_url::Server` and `server::address::ServerAddress`) with `user: Option<UserName>`.
- `PathKey` newtype instead of `path_key -> String`; names as `FileName`.
- Removed, in D7f (D7a to D7e may keep a thin text adapter for the code not changed yet): the `text::*` constants,
  `PlaceKind::of`, `PlaceKind::BadRemote`, `name_in`, `tag_name`, `search_name`, `is_remote`, `scheme_len`,
  `parent_of -> PathBuf`.
- Small fixes: K7 (passwords as `Secret`, together with R3's login types).
- Findings: F1, F2, F3, F4, F5, F7, F10, F25, R3 (user), R4 (path text).

#### D7b Typed paths in the VFS and the engine **done**

- `Vfs` with an associated path type (`LocalPath` for `LocalFs`, `ServerPath` for `RemoteVfs`) or one `VfsPath`
  enum; no stripping of server keys from path text, no string joins.
- Local-versus-server behavior as methods of the file system (`link_counts_target_bytes`, `kinds_from_listing`,
  `missing_is_error`) instead of `fs.local().is_none()` checks.
- `FileIdentity { volume, file }` instead of `(u64, u128)`.
- Small fixes: K3 (every writer ends with `finish` or `abort`, no network call in `Drop`), K6 for `LocalFs::list`
  (unreadable entries reported) and its `list_paths` callers.
- Findings: F40, F41, F52.

#### D7c Stored and remembered places in `filemar-core` **done**

- `Place`/`LocalPath` in session tabs and terminals, navigation history, recent folders, favorites, hidden favorites,
  folder colors (keyed by `PathKey`), cloud sync pairs, font paths, shelf items, remembered servers, update sources
  (`UpdateSource::{Share(LocalPath), Web(Url)}`), rsync remotes (`RsyncRemote { host, path }`), custom command
  working folders.
- One input parser for addresses (`Address::parse(text) -> Result<Place, AddressError>`), used by the address bar,
  the command line, "Copy to"/"Extract to" and the connect dialog; `file:` URLs decoded into a `LocalPath`.
- A `FavoriteList` owns the favorites and the hidden ones (C52); folder-color lookups return named
  `ColoredFolder` records (C53).
- Stored forms unchanged (decision 1), except the canonical spelling of the rsync remote and the remembered server
  address (decision 6); a check against an existing `session.json` and `settings.toml` before the commit.
- Findings: C1, C2, C3, C6, C7, C8, C12, C21, C33, C38 (addresses), C17 (paths), C52, C53, A5, A34, A53, A76.

#### D7d Places at the platform ports **done**

- `DirReader` implementations receive a `LocalPath` (virtual places never reach them), `Launcher::open_url(&Url)`,
  drive letters and UNC paths as typed values on Windows, `Location::remote` split into its three meanings, XDG user
  folders keyed by an enum, window titles from `Place::label()`.
- `DevicePath` (P16) is made here for P7's typed fields; D21 uses it.
- Findings: P1, P2, P6, P7, P11, U1.

#### D7e Places in the app **done**

- Navigation takes a `Place` (no `PathBuf` that is asked for its kind again); the list, the tabs, the address bar,
  drag and drop, the shelf, the sidebar, rsync, the preview loader and Properties keep the `Place`/`Item` they got.
- One display rule `Place::label()` for captions and crumbs; the place table looks up `Place::ThisPc`/`Trash`
  instead of parsing; This PC's drives are typed items; `MountPoints` sorted on construction with `volume_of`.
- The connect dialog's scheme and place part is here; its host key and connect error are D9's (DL2).
- Findings: A2, A4, A33, A40, A42, A45, L1, L2, L3, L8, L9, L19, TB2, TB6 (places), TB14, NV1, NV2, NV3, DR3, DR4,
  SB7 (places), SH2, SV7, SV8, SY3, DL1, DL2 (places), PV2 (places), DL13 (paths), TL2.

#### D7f Places at the view ports **done**

- `ViewHost` hands out typed places and items (`ViewHost::place_kind`, `local_path`, `is_archive_name` disappear),
  `DragOver::target: Option<Place>`, `ListChange` and `ViewEvent` with places and items, `Found::Place(Place)`,
  `ListRequest::Navigate { place, reselect: Option<Vec<FileName>> }`, `ItemAt::nowhere` gone. The views follow
  mechanically; their own path findings are part B.
- The last D7 sub-step: it removes the text adapter and everything D7a lists as removed.
- Findings: V3, V4 (place part), V12 (`ItemAt`).

### Phase A3: tags

#### D8 Tags as types **done**

Two sub-steps at different places in the order:

- **D8a, before D7a:** `TagName` (validated, with the name check of `tags::invalid_name`, the tag dialog and the
  settings page in one place) and `TagId` in `filemar-fs`, because `Place::Tag`, the quick filter and drops need
  them. Tags have no identity but their name (`TagDef { name, color }`), so `TagId` is the validated name.
- **D8b, after D7f:** `ItemTags(Vec<TagName>)` parsed once at the `TagStore` boundary and written back there,
  `TagList` (core) owning the order and handing out `TagBit` and `TagSet` (both in fs, next to D6's `TagSet`; today
  `TagMask = u64`, `0` = none).
- `TagIndex` stores and answers typed values; undo keeps `ItemTags`; quick filters and grouping by tag take `TagId`.
- Stored attribute text unchanged.
- Findings: C18 (tag names) in D8a; F15, F17, C43, C44, L11, A61, A73, DL5, PF9, SV6, SB7 (tags), V4 (tags), MT6
  (tags), SC5 (tags), A41 (drops by tag name) in D8b.

### Phase A4: errors and outcomes

#### D9 Typed errors, problems and notices **done**

- `filemar-fs`: `OpError { path, cause: OpCause }` with one variant per cause (review item 6); rename, links, trash,
  archive extraction (`ExtractResult` with typed skips and errors) and compare return typed errors; `Digest` instead
  of hex text.
- `filemar-core`: problems as enums (`SyncProblem`, `TagNameProblem`, `SyncOutcome::{Ok, Failed(SyncError)}`),
  load reports with typed field paths, undo errors without translated text inside `io::Error`.
- `filemar-remote`: `ConnectProblem` instead of problems inside `io::Error`, `HostKeyFingerprint`, protocol errors kept
  typed.
- `filemar-platform`: `PlatformFailure` instead of `Fn(String)` callbacks and message ids; "no release" as a variant,
  not an `io::ErrorKind`.
- App: `Notice { kind, severity }` instead of `(String, bool)` for the status line, the address bar note and the
  notice channel; workers answer with typed results (`Result<_, PlatformFailure>`, `ConflictCompare`); the text is
  made once, where it is shown.
- `filemar-i18n` tool: `Problem` enum and typed errors (`CatalogError`, `PluralRuleError`).
- Rename patterns: `compile` returns a real `RegexError` instead of `Result<_, ()>` (F68, error part; the rest of F68
  is D14's).
- Connect dialog: `HostKey { algorithm, fingerprint }` from the remote crate's problem and a typed connect error
  (DL2, the part D7e leaves).
- `ByteVerdict::{Same, Differs, Unreadable, Stopped}` is made here in `filemar_fs::compare` for OP15; D16 moves the
  compare cache to it (A22).
- Small fixes: K8 (keys that need a passphrase are named in the login problem).
- Findings: F30, F34, F45, F65, F67, F68 (errors), C18, C19, C31, C48, R1, R2, R7, P9, P18, U5, I6, I12, A18, A49, A63,
  L4, L13, OP9, OP15, SY2, RN2, DR5, SV4, SV11, PV2 (answers), NV4, NV6, PF7, LB2, PL10, DL2 (host key, error).

### Phase A5: modes, commands, keys and settings

#### D10 Classic modes and view ids **done**

- `ClassicMode` enum with `ModeId::classic() -> Option<ClassicMode>`, zoom steps and one `IconSizes` map over it;
  the list, the rows painter and the viewport match `ClassicMode` exhaustively.
- One `ViewId` type for worker addresses, settings sections and look sections (no `Section::new("…")` text), in core
  because it keys core's `ViewSections`; `ModeId` without a `Debug` that is used as a key; sidebar sections read by
  serde names.
- Small fixes: K2 for `ModeId::intern` (at most 64 unknown ids interned, then `Details`).
- Findings: C24, C25 (sidebar part), C32, V2, V8, L16.

#### D11 Commands and keys **done**

- `CommandId` with a per-command stored key (decision 3) instead of `Debug` text; commands with typed arguments
  (`Step`, `Half`, `ZoomStep`, `TagSlot(1..=9)`, `TabSlot::{Nth, Last}`, `Option<PaletteColor>`); views own a command
  enum and register `ViewCmd { view: ViewId, cmd: u16 }` made from it, with the argument in the variant (no `arg: u8`
  with `0` = none, no `ViewCmd::new("…")` texts, no `UNDO` text id).
- The command table: an explicit `Scope::{Items, Window}` column instead of group-number ranges, one
  "acts on items" answer, a `Submenu` enum instead of message ids, no placeholder entry, `MenuSlot::{Command,
  Separator}`, the trash wording as a capability enum, one `Command::tooltip()` for "label  shortcut".
- Keys: `Settings::shortcuts` as `BTreeMap<CommandId, Binding::{Default, None, Keys(KeyboardShortcut)}>` parsed when
  read; `KeyboardShortcut`/`Key` everywhere a key is bound or shown (`BINDABLE` as `&[Key]`, `Key::label()`,
  `Key::types_text()`); `FixedKey::{MenuBar, ContextMenu, PaneSwitch, ZoomAlias}` used by the window and the shortcut
  settings; the terminal's key identity by `Key`.
- `CommandId` lives in core: it keys `Settings::shortcuts`, and the views register commands without seeing the app.
- Findings: C25 (keymap), C26, A8 (indices), A9, A10, A11, A12, A13, A14, A15, A16, A17, A26, A27, TL1, TM5, U4, PF8,
  V1, WG5, CA5, MT5.

#### D12 Settings values and the settings window **done**

- Typed at the boundary: column widths keyed by `Column`, `ColumnGroup` enum, `LanguageChoice::{System, Fixed}`,
  `Option<FontFamily>`, sizes as `Option<…>`, placements (D3), reports (D9), `DateStyle::Custom(DatePattern)` with the
  pattern validated at input (F22).
- The settings window: a `SettingId` for rows and anchors (no ids from translated labels), `SettingsSection` enum, a
  `Choice` trait (`ALL`, `label()`) on every enum offered as a choice, used by radio groups, chip groups, drop-downs and
  the views' settings rows (no `(value, label)` tables, no `usize` positions with `usize::MAX`), `tf!` instead of
  string replacement, the custom command placeholders from core's `Placeholder` enum, a generic `ListEditor<T>` keyed
  by ids for custom commands, shells, folder programs, favorites and saved searches (runtime ids, decision 7). The
  editor works on today's records; D13 switches their fields to `ProgramCall`.
- Widgets: `DropdownSlot<K>` keyed by the owner's enum, `Selectable<K>`, number widgets over a `Bounded` value with a
  plural unit message id.
- Findings: C22, C23, C27, F22, I1, U3, A6, A29, PF1, PF2, PF3, PF5, PF6, PF12, WG1, WG2, WG11, WG12.

### Phase A6: domain areas

#### D13 Programs, commands and shells

- `ProgramCall { program, args: Vec<ArgTemplate>, working_dir: WorkingDir }` parsed once from the stored text;
  `Placeholder` enum with token and meaning; `FolderApp` without a throwaway `CustomCommand`; `ShellId` and
  `ShellFamily` once (not in core and platform separately); command-line switches as an enum; forwarding a target as a
  typed message; MIME types and `Exec` lines typed in the Linux adapter.
- Arguments, working folder, extensions and program are written back in their canonical spelling (decision 6).
- Small fixes: K1 for the MIME comment cache (`unwrap_or_else(PoisonError::into_inner)`).
- Findings: C9, C10, C11, C13, C14, C15, P10, P12, A48, A51, A65, TM1.

#### D14 File operations, jobs and undo **done**

- `filemar-fs`: one `OpKind` shared by requests and the job queue (transfer kinds versus delete kinds), requests with
  the target only where it exists (`OpRequest::{Transfer { target }, Delete, Trash, …}`), named records instead of
  tuples and parallel vectors (copied items, moves), `CompressionLevel`, `LinkName::{SameAsSource, Named}`,
  `Progress::phase` as an enum with one conversion.
- `filemar-core`: undo entries with named pairs and a `SavedSearchChange::{Added, Removed, Changed}`, undo through its
  port, `JobEnd::{Finished(JobResult), Cancelled, Failed(…)}`.
- App `ops`: a task's life as a state enum, one job classification, the queue plan by id, typed handover, typed
  rename of one item, units from the formatters, no English job names.
- Rename options: `SearchMode::{Text, Regex}`, a `Digits` newtype, the pattern parsed once into tokens (F68, the
  part D9 leaves).
- A69's typed update error comes from D20, which runs before this step.
- Small fixes: K6 for `discard::measure` (its doc comment says that unreadable entries are not counted).
- Findings: F42, F43, F44, F46, F47 (rest), F48, F28, F50, F51, F53, F68 (rename options), C46, C47, C49, C50, A28,
  A37, A68, A69, A72, OP1, OP3, OP4, OP5, OP6, OP7, OP8, OP10, OP12, OP13, OP14, OP16, JB2, SV12.

#### D15 Archives, file types and previews

- `ArchiveEntry` as an enum of entry kinds with `ArchivePath`, the format decided once (`ArchiveFormat` split into
  browsable, writable and extract-only), a `FileStamp { size, modified }` for caches, nested archives as a list of
  `ArchiveLocation`s, the app's archive facade answering from typed items; file types, preview formats and media
  readers chosen by `FileType`/`Ext` once instead of extension strings in five places.
- Small fixes: K6 for `archive::walk` (an entry that cannot be read goes into the skipped paths).
- Findings: F24, F26, F27, F31, F63, SV1, SV2, SV9, IC3, PV1, DL11 (hashes).

#### D16 Compare **done**

- Index newtypes for candidates and entries, `CompareResult` as two variants, `Side::{A, B}` instead of `0`/`1`,
  `FileStamp` and named verdicts instead of tuples and bool pairs; the compare cache moves from the app to the compare
  domain; the compare bar and the "file i is item i" invariant as typed pairs.
- The cache uses D9's `ByteVerdict`.
- Copy marks: one table of the known foreign copy marks in `path::naming`, used by `has_copy_mark` and the listing's
  stacks, and `CopyMark::all()` over every embedded language (F38).
- Small fixes: K10 (that is F38).
- Findings: F32, F33, F35, F36, F37, F38, F39, A21, A22, A23, A24, L5.

#### D17 Search and saved searches

- `SavedSearch` with typed fields (`SavedSearchId`, `Place`, `Criteria` with `Option` bounds), addressed by id, a
  draft type instead of empty-string sentinels, `SearchScope` covering "recursive", content hits as `Match { line,
  text }`, typed patterns, chips from typed criteria with `tf!`.
- Places of saved searches by id (decision 5); extensions and dates written in their canonical spelling (decision 6).
- Small fixes: K6 for the search (the count of unreadable folders in the search list's status).
- Findings: F54, F55, F56, F57 (rest), A39, A54, A55, A74, L6, L7, DL4, FN1, FN2.

#### D18 Folder trees and disk usage **done**

- `NodeId` (D5) with `Option<NodeId>` instead of `NONE`/`0`, `NodeFlags` set with named queries, node kinds as an enum
  (folder-only fields on the folder variant), `geom::Rect` instead of `[f32; 4]`; the Properties' usage nodes and
  permissions typed. The views use the same types in part B.
- DL10's `UnixMode` comes from D24, which runs before this step.
- Small fixes: K6 for the disk usage (the count of unreadable folders in the scan and its dialog).
- Findings: F58, F59, F60, F61, F62, DL9, DL10.

#### D19 Sessions, tabs and windows **done**

- `TabState` split into content, look and terminal parts; one tab-strip record shared by window and saved sessions;
  saved sessions by id, names compared by a `SessionName` type; tabs carry their state, not their stored record;
  unnamed groups as `Option<GroupName>`; the tab icon and highlight as enums; terminal layout as a struct with
  `TerminalPlacement`; peer messages and screen geometry with named types; window lists made once by the registry.
- Findings: C35, C36, C54, A43, A47, A59, TB1, TB5, TB11, TB12, TM3, RN3 (rest), RN4, SV15, SV16, PF10.

#### D20 Update, cloud and rsync

- Update target, digests, package facts and file names as types (`Target`, `Sha256`, `PackageFile`), the skipped
  version as `Version`, sources and probes as `UpdateSource`; cloud providers as an enum with their rules; rsync pairs
  with `SyncPairId`, `RsyncRemote`, `RsyncProgram::{Lookup, Path}` and typed runs.
- Findings: C39, C40, C41, UP1, UP3, UP4, SY1, SB4.

#### D21 Platform leftovers **done**

- `Credentials::{Anonymous, Password { user, secret }}`, mount names as message ids or data (no English text), tray
  menu entries as `TrayItem::{Command(id, label), Separator}`, clipboard files with `ClipboardMode`, preview host
  states as an enum, network state as an enum, the compositor as a typed capability, the OS questions (`is Windows`,
  Wayland, drive letters as a proxy) as one `Os`/capability type from the platform, volume rules in the platform.
- `DevicePath` comes from D7d. PF11's stored file names are typed in D28 (A1, SV5).
- Small fixes: K1 for the tray tooltip, K4 (`Stream::finish` instead of waiting in `Drop`).
- Findings: P5, P8, P15, P16, P19, RN1, SV13, A62, SV14, UP2, DL3, PF11, A31, A50, A70.

#### D22 Translation runtime and tool **done**

- `LanguageChoice` (D12), `NumberMarks`, the plural rule emitted by the build script, `HeaderField` enum, `Texts::{Single,
  Plural}` entries, `LanguageCode`, `SourcePos`, `MessageId`, `CallKind`, `Progress`.
- Findings: I2, I3, I4, I5, I7, I8, I9, I10, I11.

#### D23 Terminal emulator and the terminal UI **done**

- `Attrs` set and `Width::{Single, WideHead, WideTail}` for cells, `Option<MarkIx>` instead of `0`, CSI parameters as
  `Option`s, erase and report modes as enums, charsets as named fields, positions and ranges as structs, `LineNo`
  newtype, the reported folder as a typed path, `Key::F(FKey)` limited to real keys, selection granularity as an enum,
  a palette by value, a shell's end as one enum, cell attributes via the type in the painter.
- Findings: T1, T2, T3, T4, T5, T6, T7, T8, T10, T11, TM4, TM6, TM7, TM8.

#### D24 Remote leftovers **done**

- Unix mode and owner as typed values (`UnixMode`, `Owner`), the FTP listing format as an enum. Runs before D18,
  whose permission dialog (DL10) uses `UnixMode`.
- Findings: R6 (R4, R5, R8 are closed by D7a, D2 and D3).

### Phase A7: the app's window parts

#### D25 Sidebar and shelf **done**

- Sidebar rows as a `RowKind` enum (not a bag of flags), typed actions, remembered servers parsed once, sections
  decided in one place, the cache key as a struct, folder tree bookkeeping with named types; shelf items as `Item`s
  and the check state as one enum, shelf groups indexing items by a `ShelfIx` newtype (C51).
- Findings: SB1, SB2, SB3, SB5, SB6, SB8, SH1, SH3, A58, C51.

#### D26 File list and tabs

- Cache keys as structs, one implementation of shortcuts and terminals, look state as one enum, typed list events and
  requests, typed drop units.
- Findings: L10, L12, L14, L17, L18, A35, A36, A46, A64.

#### D27 Dialogs, menus and the rest of the window **done**

- Typed dialog modes and answers, typed tooltips, the pane row's kind as an enum, typed menu parts and geometry,
  quick filter chips from typed criteria, the palette's entries as typed items, the toolbar's special buttons as
  variants, the preview target as an `Item`, the drag source as an enum, the address picker's cache and open state as
  named structs (NV5, with A38's `OpenPicker`).
- Findings: A25, A30, A32, A38, A52, A57, A60, A66, DL6 (dialog part), DL7, DL8, DR1, DR2, TL3, PV3, NV5.

#### D28 Icons, runner and widgets **done**

- Icon cache keys and results as types; the process runner's tray and peers typed (D21, D19 cover the rest); the
  remaining widget findings: key contexts as a `KeyContext` enum, menu entries without flag bags, menu roles, typed
  offsets in the text field, the field shape as an enum; the trace's timing stretches and stored files as enums (U6,
  shared with A1's `StoredFile`).
- Small fixes: K5 (the watchdog ends with exit code 3).
- Findings: IC4, WG3, WG4, WG6 (roles), WG8, WG9, A1, A3, SV5, SV10, U6.

---

## Part B – the views

#### D29 The view framework (`filemar-view`) **done**

- Rows as a `Row` newtype, separate from `ItemIx`; the list's kind as `ListKind::{Folder, Search { full_text }, Trash,
  Tagged, Compare { checksums }}` with the columns following by `match`; the column header's gesture as an enum;
  scroll bars per `Axis`; `RenameAt` and `FinderHit` instead of nested options; icon generations and running-search
  stamps as `Option`s; tips as `TipId`; `DeleteMode`; `RunId`; `class_index` replaced by exhaustive matches on
  `FileClass`.
- Small fixes: K2 for the registry (`ViewSlots::left` with one entry per registry position, no limit of 64 views;
  the doc comment of `registry::empty_of`).
- Findings: V5, V6, V7, V9 (rest), V10, V12 (rest), V13 (rest), V14 (rest).

#### D30 Parts shared by the views **done**

- In `filemar-view` (decision 4): `SubfolderCounts` (the one-level scan the timeline, the first-person view and the
  platformer each wrote), `ItemFingerprint` for rename detection (timeline, scape), `FileAge::{Recent, Normal, Old}`,
  and the `explore` module for the first-person view and the platformer: `KeyBindings<A>` (one `Key` per action),
  `ActionSet<A>`, `Carried` (picked-up files with their source capabilities), `Breadcrumbs`, `Toast`, `Visited`,
  `Plate`, `PanelHit`, `PixelCanvas`. Closes review item 13.
- Findings: FP13, PL1, TI12 (fingerprint), SC6 (fingerprint).

#### D31 Library view **done**

- Findings: LB1, LB4, LB5.

#### D32 Calendar view **done**

- `DateKind` moves from this crate (`pub(crate)` today) to `filemar-fs` `listing`, next to `SortKey`: the timeline
  (TI5) and the platformer (PL6) use it, and views may not depend on each other. Runs before D35 and D37.
- Findings: CA1, CA2, CA6, CA7.

#### D33 Space view **done**

- Findings: SP1, SP2, SP3, SP4.

#### D34 Metro view **done**

- Findings: MT1, MT2, MT3, MT7, MT8.

#### D35 Timeline view **done**

- `StackClass::{Folder, File(FileClass)}`, `SkyPos`/`TowerIx`, `DateKind` as the date shown, `UnitSpan`, `TowerMove`,
  `PressOn`, `SpotKind`, `Orientation` from D3.
- Items without a known time get their own "no date" tower before the oldest one (a new message id in `en.po` and
  `de.po`); the stand-in that puts them at the epoch (`AxisTime::of_item`, made in D1c) is removed.
- Findings: TI1, TI2, TI3, TI4, TI5, TI7, TI9, TI10, TI11, TI12, TI13.

#### D36 First-person view **done**

- `FileClass` as the zone, `Vec<Cell>`, `DoorIx`/`WingId`/`SpotIx`/`SpriteIx`, `PanelHit` (D30), `KeyBindings` (D30),
  `ActionSet`, `SpriteLook`, `Pose`/`Facing`/`CellPos`, `RoomTheme`, `Task`.
- Findings: FP1, FP2, FP3, FP4, FP5, FP6, FP7, FP9, FP10, FP11, FP12, FP14.

#### D37 Platformer view **done**

- `Exhibit`, `ObjLook`, `CharacterFrame`, `SizeClass`, `ThemeId`, `PartIx`/`ObjectIx`/`HouseIx`, typed drop and discard
  outcomes, link and sibling checks behind the host port, one `Stack` record.
- Findings: PL2, PL3, PL4, PL5, PL6, PL7, PL8, PL9, PL10, PL11, PL12.

#### D38 Landscape and FSN view **done**

- `ScapeMode` decided once, `BlockId`/`RoadId`/`MemberIx`, `PaintEntry`, `Owner` with typed payloads and a `Parent`
  variant, `DirSource`, `FolderSize`, `NodeFlags`, a `SceneKey` struct, places instead of path text, `WalkKey`,
  `Query`, `Motion`, `InfoPanel`.
- Small fixes: K9 (one `pp` instead of five copies).
- Findings: SC1, SC2, SC3, SC4, SC5, SC6, SC7, SC8, SC9.

---

## Order and tracking

- Part A before part B. Within part A: D1 → D6 (each stands alone), D8a, D7a → D7f, D8b, D9, D10 → D12, then
  D24 → D18 → D15 → D16 → D17 → D13 → D20 → D14 → D19 → D21 → D22 → D23, then D25 → D28. Reasons for the order of
  the domain areas: D24 before D18 (`UnixMode`), D20 before D14 (the typed update error), D18 before D29 (`NodeId`),
  D17 before D19 (`SearchScope`).
- Part B: D29 and D30 first, then D31 → D38 in any order, except D32 before D35 and D37 (`DateKind`).
- The small fixes made by steps of this plan: K1 in D13 and D21, K2 in D10 and D29, K3 in D7b, K4 in D21, K5 in
  D28, K6 in D6, D7b, D14, D15, D17 and D18, K7 in D7a, K8 in D9, K9 in D38, K10 in D16.
- Some findings were fixed since they were written down (review item 7 already typed `WindowId`, `GroupId`,
  `DriveKey`); a step checks its findings against the code first and skips what is done.
- When D7 is done, review item 7 is closed; when D9 is done, the typed errors of review item 6; when D30 is done,
  review item 13. Their state is noted in the review before this plan is deleted, after its last step.

---

## Findings

### How they were collected

Every Rust file of the workspace (without `3rdparty/`) was read line by line, the app crate first in its own
modules, the view crates last. The search was for places that break the rules at the top of this document.

Categories:

- **S** – string or text instead of a type (ids, keys, kinds, states, commands, protocol words).
- **G** – generic carrier with domain meaning (`PathBuf`, `u64`, `usize`, `bool` parameters, tuples, maps keyed by
  primitives).
- **M** – magic and sentinel values (`0` = none, empty string = nothing, fixed numbers with meaning).
- **K** – kind checks scattered around instead of a method on the type.
- **O** – object model broken (logic far from its type, data clumps, public fields without invariants, parallel
  structures for the same thing, pass-through layers).

Not reported: parsers at real system boundaries (file formats, protocols, output of other programs) as long as
their result becomes a type right away; message ids of the translation system; user data (file and folder names,
input text); plain geometry and layout arithmetic in pixels.

Each finding has an id (`<crate prefix><number>`), its categories, the place (module and item) and the type that
should replace the carrier. Ids inside a finding (`(F12)`) point to the finding that introduces the shared type.

### filemar-i18n

Read completely (runtime, plural rules, catalog model, build script, tool).

- **I1 (M, S)** `runtime::Language::resolve(setting: &str, system: &str)`: the empty string means "follow the OS".
  The setting is a choice between two kinds: `LanguageChoice { System, Fixed(Language) }`, parsed once when the
  settings are read; `resolve` then takes that type and the OS language.
- **I2 (G)** `runtime::Language::number_marks() -> (&str, char)`: an anonymous pair. A `NumberMarks { thousands,
  decimal }` value object, which can also do the grouping that callers now do by hand with the pair.
- **I3 (S)** `runtime::File::plural: &'static str` is the raw `Plural-Forms` text, parsed at run time on first use
  (`Rules`). The build script parses and checks it anyway; it can emit the rule as data (or the plural count plus the
  text only for the parser) so the runtime holds a `PluralRule` and never a header string.
- **I4 (S)** `gettext::checks` / `gettext::po::Catalog`: the header fields are looked up by name text in six places
  (`"Language"`, `"Plural-Forms"`, `"X-Native-Name"`, `"Content-Type"`, `"Project-Id-Version"`). A `HeaderField`
  enum with its `.po` name gives `field`/`set_field` a typed key; unknown fields stay as a separate list.
- **I5 (K, O)** `gettext::po::Entry`: `plural: Option<String>` and `strings: Vec<String>` together encode "one text"
  or "one text per plural form"; the invariant (`plural == None` ⇔ one string) is checked in the parser, in `merge`,
  in `new_language` and in `template_of` separately. A `Texts::{Single(String), Plural { id_plural, forms }}` enum
  carries it.
- **I6 (S)** `gettext::checks::problems -> Vec<String>`, `tool::workspace::{call_problems, missing_ids}` and the
  warnings in `main::check`: every problem is a formatted sentence at the moment it is found. A `Problem` enum
  (`WrongLanguage`, `BadPluralForms`, `PluralCount`, `Placeholders`, `MissingId`, `UntranslatedEnglish`,
  `CallArguments`, …) with `Display` at the console boundary.
- **I7 (S, G)** The language code is a `String` / `&str` everywhere in the tool and the build script
  (`catalogs_in -> Vec<(String, PathBuf)>`, `ENGLISH`, `GERMAN`, `problems(code: &str)`). A `LanguageCode` newtype
  and a `CatalogFile { code, path }` struct instead of the pair.
- **I8 (S, G)** `tool::workspace::Use::at: String` and `Collected::first: String`: a source position formatted as
  `"crates/…/file.rs:12"` when it is found. A `SourcePos { file: PathBuf, line: usize }` with `Display`.
- **I9 (S)** `tool::workspace::valid_id(&str)`: a message id is checked as text in the tool. A `MessageId` newtype
  whose constructor validates (`area.name`) and that `Found`, `Entry` and the maps use.
- **I10 (G, K)** `tool::extract::Found { plural: bool, args: Option<usize> }`: the kind of call (`t`, `tf!`, `tn!`,
  `tr_mark!`) is spread over a bool and an option and re-derived from the name text in `call`
  (`name == "tn"`, `("tn", true)`). A `CallKind::{Text, Filled(usize), Plural(usize), Mark}` enum.
- **I11 (G)** `tool::workspace::progress -> (usize, usize)` and `wanted -> Vec<(PathBuf, String)>`: anonymous
  pairs; `Progress { done, all }` and `CatalogText { path, text }`.
- **I12 (S)** Errors of the tool and the parser are `Result<_, String>` (`PluralRule::parse`, `read`, `uses`,
  `template_of`). Typed errors (`PluralRuleError`, `CatalogError { path, kind }`) with `Display`.

### filemar-term

Read completely. The emulator's parsing at the byte boundary (`Emulator::csi`, `esc`, `osc`, `c0_or_c1`) is fine;
the findings are about what travels on after it.

- **T1 (G, K)** `cell::Cell::attrs: u16` with `pub const BOLD … SPACER`: the attributes are a raw bit set, tested by
  hand with `attrs & Cell::SPACER != 0` in `grid`, `reflow`, `row`, `term` and `writer`. An `Attrs` bit-set type
  (`contains`, `insert`, `remove`) for the style flags. `WIDE` and `SPACER` are not style at all but the cell's
  *kind*: a `Width::{Single, WideHead, WideTail}` field (it fits in the same 16 bytes), with `width()` and
  `is_tail()` on the cell instead of the six scattered mask tests.
- **T2 (M)** `cell::Cell::marks: u16`: `0` means "no marks", otherwise a 1-based index; every user checks
  `marks != 0` and subtracts 1 (`marks::Marks::{get, add, take, compact}`, `reflow::rewrap`, `reflow::wrap`,
  `row::text_len`, `writer::combine`). A `MarkRef(NonZeroU16)` in an `Option` keeps the 16 bytes and makes the "none"
  case a type.
- **T3 (M)** `marks::Marks::get` and `row::Row::marks` return `""` for "no marks". Return `Option<&str>`.
- **T4 (G, M)** `csi::Params::{private, inter}: u8` with `0` = none, and `Params::get/raw` with `0` = omitted:
  after parsing, the dispatch matches raw bytes `(0, 0, b'@')`, `(b'>', 0, b'c')`. A `Private::{Question, Greater,
  Less, Equals}` and `Intermediate` as `Option<…>` enums, made once in `Params::parse`.
- **T5 (G)** `emulator::Emulator::{erase_display, erase_line}(mode: u16)`, `report(what: u16)`,
  `set_mode(private: bool, mode: u16, on: bool)` and the tab clear (`p.raw(0)` `0`/`3`): numeric protocol codes
  travel past the parser. Enums `EraseRange::{ToEnd, ToStart, All, History}`, `StatusReport::{Status, Cursor}`,
  `Mode::{Ansi(AnsiMode), Dec(DecMode)}` with one variant per supported mode, `TabClear::{Here, All}`, each with
  `from_param` at the parser and the behavior on the type.
- **T6 (G)** `cursor::Saved::charsets: [bool; 2]`, `gl: usize`, `writer::Writer::{charsets, gl}`,
  `designate(set: usize, dec: bool)`, `shift(gl: usize)`: the charset slot is an index and the charset a bool. A
  `Slot::{G0, G1}` and a `Charset::{Ascii, DecGraphics}` with `map(char)` (today the free `dec_graphics`).
- **T7 (G)** Positions and ranges are anonymous tuples throughout: `Writer::position() -> (usize, usize)`,
  `Screen::region() / row_bounds() -> (usize, usize)`, `Screen::line_range() -> (u64, u64)`,
  `reflow::Rewrapped::cursor`, `Grid::reflow(cursor: (usize, usize))`, `Term::cursor() -> (usize, usize,
  CursorShape)`, `Term::text(from: (u64, usize), to: (u64, usize))`, `Term::word_at -> (usize, usize)`. Value
  types `CellPos { row, col }`, `LinePos { line: AbsLine, col }`, `RowRange { top, bottom }`, `ColRange`,
  `CursorState { pos, shape }`.
- **T8 (G)** Absolute line numbers are bare `u64` (`Grid::{line, view_line, first_line}`, `Term::line`), next to
  `usize` screen rows and scroll offsets: an `AbsLine(u64)` newtype keeps the two row spaces apart.
- **T9 (G)** Bool parameters that select behavior: `Grid::scroll_up(…, keep: bool)`, `Grid::set_lines(…, history:
  bool)`, `Writer::set_alt_screen(…, on: bool, save: bool)`, `Screen::switch(on: bool, …)`. Enums
  (`Leaving::{ToHistory, Discard}`, `ScreenKind::{Primary, Alternate}`, `SaveCursor::{Yes, No}`); `ScreenKind`
  also replaces the `saved[modes.alt_screen as usize]` index in `Writer::save/restore/resize`.
- **T10 (S, K)** `host::Host::cwd: Option<String>` and `Term::cwd() -> Option<&str>`: the reported folder is text,
  and `file_url_path` decides "Windows path" by checking byte 2 for `:`. Return a `PathBuf` (the folder is a path)
  and keep the drive-letter rule in one named function of the URL decoder.
- **T11 (G)** `input::Key::F(u8)` accepts any number and returns `false` for 13…255. A `FunctionKey` (1–12) type,
  or variants `F1…F12`.

### filemar-fs

Read completely. Grouped by context.

#### Places and paths (`path`, `server`)

- **F1 (S, K, O) – the central finding.** `path::place::Place` is "a path text plus a kind parsed from it"
  (`Place { path: Text, kind: PlaceKind }`), and the text is the carrier everywhere: virtual places are magic paths
  (`text::THIS_PC = "::ThisPC"`, `TRASH`, `JOBS`, `TAG_PREFIX "::Tag:"`, `SEARCH_PREFIX "::Search:"`,
  `COMPARE_PREFIX "::Compare:"`, share lists `\\server`), servers are URLs in a `PathBuf` (`RemotePath::to_path`).
  `PlaceKind::of` re-parses the text with a chain of prefix checks; `PlaceKind::Tag` and `PlaceKind::Search` carry
  no payload, so the name is read back out of the text (`PlaceKind::name_in(path)`, `Place::tag_name`,
  `Place::search_name`). `Place::parent` / `Place::parent_of` / `ItemPath::parent` return a `PathBuf` again, so the
  caller has to parse once more. Target model: one sum type, text only at persistence and in the address bar:

  ```rust
  enum Place {
      Folder(LocalPath),                 // also a share folder
      Archive(ArchiveLocation),          // archive file + format + inner ArchivePath
      Remote(RemotePath),
      ThisPc, Trash, Jobs,
      Shares(ServerName),
      Tag(TagId),
      SavedSearch(SavedSearchId),
      Compare(CompareId),
  }
  ```

  with `parent(&self, …) -> Option<Place>`, `kind`-free capability methods (`takes_items`, `items_renamable`, …)
  matched exhaustively on the variants, and `Display`/`FromStr` (or serde) as the only text conversion.
  `PlaceKind::BadRemote` disappears: an unparsable server address is an input error at the address bar, not a
  place. `PlaceRules::is_real_folder` (archive guessing) stays an input-time decision of the parser.
- **F2 (S)** `path::place::remote_url::RemotePath::path: String` (server path as text, `/`-joined by hand in
  `join`, `parent`, `name`, `normalize`) and `server::RemoteFs` taking `&str` paths (`list`, `stat`, `open_read`,
  `create`, `make_dir`, `rename`, `remove_*`, `set_*`, `home() -> String`). A `ServerPath` value type (absolute,
  normalized, components) used by `RemotePath` and every `RemoteFs` method.
- **F3 (M, S)** `remote_url::Server::user: String` with `""` = "default user", `Server::key() -> String` used as an
  identity key (`server::vfs::RemoteVfs::key`, `job_queue::drive_key`, `RemoteVfs::on_server` strips it from path
  text). `user: Option<UserName>`; `Server` itself (it derives `Hash`/`Eq`) is the key; its text form is only
  written by `Display`.
- **F4 (S, G, O)** `server::address::ServerAddress { host: String, path: String, user: Option<String> }` is a second
  model of a server login next to `Server` (`user` absent is `None` here and `""` there; `remote(user: &str)` takes
  `""` for "keep the address's user"). `parse -> Result<_, &'static str>` returns a message id as the error type.
  `uri()`, `unc() -> Option<String>`, `mount_key() -> String` build keys as text. One `ServerAddress` with a typed
  `AddressError` enum, `Scheme`-specific behavior on `Scheme`, and `MountKey` as a value type.
- **F5 (K)** `remote_url::is_remote(path)` and `remote_url::scheme_len` decide "server or not" from path text; they
  are called outside the place module (`server` re-exports `is_remote`). Gone once F1 is done: ask the `Place`.
- **F6 (G)** `path::place::item::ItemPath::{to_path_buf, parent -> Option<PathBuf>, name -> Option<Cow<str>>}`:
  the typed item path turns into text for every consumer (`transfer::sides::Sides::resolve` returns
  `(Arc<dyn Vfs>, PathBuf)`, `run::run` maps sources back to `PathBuf` for the trash). `parent` returns `ItemPath`
  (or the folder `Place`).
- **F7 (S, G)** `path::paths::PathCase::path_key(path) -> String`: a comparison key as a plain string (map keys,
  `DriveKey`). A `PathKey` newtype.
- **F8 (G, K)** `path::naming::NameRules { invalid_chars, windows_rules: bool }`: a bool selects the rule family and
  every method branches on it. `enum NameRules { Windows, Posix }` with the behavior per variant.
- **F9 (G)** `path::naming::split_name(name, is_dir: bool) -> (&str, &str)`, `free_name(…, is_dir: bool, …)`,
  `unique_name(…, is_dir: bool, …)`, `rename_selection(…, is_dir: bool, …)`: the item kind as a bool and the result
  as a pair. An `ItemKind` (or `NameShape::{Folder, File}`) parameter and a `NameParts { stem, ext }` result.
- **F10 (S)** `path::place::archive_name::ArchiveFormat::stem(name)` returns `""` for "nothing left", which
  `archive::extract_here` maps to `"Archive"` by matching the empty string. `Option<&str>`.

#### Listings (`listing`)

- **F11 (G, K) – attributes.** `listing::items::{ATTR_READONLY … ATTR_REMOVED}: u32` and `FileItem::attrs` /
  `ItemMeta::attrs: u32`: a raw bit set tested by hand (`attrs & ATTR_DIRECTORY != 0`) in about 40 places across
  `filemar-fs` alone (`compare`, `search`, `tree`, `usage`, `vfs::entry`, `server`, `listing::*`) and more in every
  other crate. Three concepts are mixed: the item's *kind* (`ATTR_DIRECTORY`, `ATTR_LINK`, `ATTR_REPARSE`), its
  Windows attribute flags (hidden, system, read-only, archive, cloud states) and filemar's listing state
  (`ATTR_REMOVED`). Types: `ItemKind::{File, Folder, Link { to_folder: bool }, …}`, an `Attrs` bit-set newtype with
  named queries (`is_hidden`, `cloud_state() -> CloudState`), and the removed flag as listing state of its own.
  `FileItem` must stay 56 bytes: the kind fits into the bits of the same `u32`, behind an accessor.
- **F12 (M, G) – times.** Every time is `i64` Unix seconds with `0` = unknown: `FileItem::{modified, created}`,
  `ItemMeta::{modified, created, accessed, changed}`, `Listing::times: Vec<[i64; 2]>`, `ArchiveEntry::modified`,
  `compare::File::modified`, `LinkPair::modified: [i64; 2]`, `tree::Node::modified`, `RenameSource::modified`,
  `vfs::Entry::modified`, `Vfs::set_modified(secs)` ("0 or less: nothing"), `server::secs(Option<u64>) -> i64`
  (turns a real `None` into `0`), `datetime::local(0) = None`, `DateFormat::write(unix, now)`. A `Timestamp`
  newtype (and `Option<Timestamp>` where it may be unknown; a niche keeps the item size).
- **F13 (M)** `ItemMeta::allocated: u64` ("0 = unknown") and `ItemMeta::hard_link_id: u64` ("0 = a single name or
  unknown"), consumed as `meta.hard_link_id == 0` in `usage::disk_usage`, `usage::folder_sizes`,
  `compare::files::collect`. `Option<NonZeroU64>` / a `HardLinkId` newtype.
- **F14 (G, M)** Extension ids are bare `u16` with `0` = none (`FileItem::ext_id`, `Extensions::intern/name/merge`,
  `GroupLabel::Extension(u16)`, `Filter::ext_id`), and `Extensions::intern` returns `u16::MAX - 1` for "ids used
  up". An `ExtId` newtype.
- **F15 (S)** `filter::QuickFilter::{extension: Option<String>, tag: Option<String>}`: a tag chosen by its name
  text, an extension as free text. `Option<TagId>` (tags are core's) and an `Extension` value type (lowercase,
  without dot) shared with `Extensions` and `search::saved`.
- **F16 (K, M)** `filter::Filter { ext_id: Option<u16>, ext_missing: bool, min_size: u64 (0 = any) }`: two fields
  encode three states of one criterion. `ExtFilter::{Any, Only(ExtId), NoneInListing}`.
- **F17 (G, M, K)** `group::group_tagged(…, tags: &ItemVec<u64>, …)`: one generic `u64` per item means "tag bit
  mask" for `GroupBy::Tags` and "duplicate group index + 1, 0 = unique" for `GroupBy::Duplicates`; the caller has to
  know which. Two typed inputs (`ItemVec<TagSet>`, `ItemVec<Option<DuplicateGroup>>`) or a `GroupInput` enum.
  `GroupLabel::Tag(u8)` is a tag *position*, `GroupLabel::Duplicate(u32)` an index: newtypes.
- **F18 (K)** `group::{DATE_GROUPS, SIZE_GROUPS, size_group, date_starts}`: groups are positions in parallel arrays
  (`[(u64, &str); 7]`, `[i64; 7]`, `unwrap_or(7)`). `SizeGroup` and `DateGroup` enums with `upper_bound()`,
  `label()` and `of(size)` / `of(time, today)`.
- **F19 (G, M)** `sort::sort_indices_ranked(…, outer_ranks: &ItemVec<u64>)` with `u64::MAX` = "no rank", and
  `sort::tag_rank(mask: u64)`: a tag set is a raw `u64` mask across the code base. A `TagSet` bit-set type (core
  owns tags) with `rank()`.
- **F20 (G)** `sort::SortOrder::descending: bool` → `Direction::{Ascending, Descending}`;
  `FolderPlacement::group(is_dir: bool) -> u8`.
- **F21 (G)** `filter::top_extensions -> Vec<(String, usize)>`; `stack::leaders -> Vec<usize>`;
  `shown::Selection::{select_range(…, add: bool), begin_band(add: bool), apply_band(…, toggle: bool)}`,
  `shown_order(…, show_hidden: bool, …)`, `dir_reader::DirReader::read_subfolders(visit: FnMut(&OsStr, bool))`.
  Named result structs and small enums (`SelectMode::{Replace, Add}`, `Hidden::{Show, Hide}`).
- **F22 (K, O)** `datetime::DateSettings { style: DateStyle, pattern: String }`: `pattern` only means something for
  `DateStyle::Custom`, and it is checked again at every `DateFormat::new` (`items` returns empty = invalid, then the
  style silently becomes ISO). `DateStyle::Custom(DatePattern)` with a validated `DatePattern` made at input
  (`pattern_valid` moves into its constructor).
- **F23 (M)** `changes::NameIndex::built_for: usize` with `0` = "not built yet" (`apply` checks
  `built_for == 0 || built_for > l.len()`). `Option<usize>`.

#### Archives (`archive`)

- **F24 (K, O)** `archive::entry::ArchiveEntry { path: String, is_dir: bool, size, modified, index: Option<usize>,
  executable: bool, link: Option<Link> }`: the entry kind is spread over `is_dir`, `link` and `index == None`
  ("implicit folder"); `size` and `executable` are meaningless for folders and links. `EntryKind::{Folder {
  implicit: bool }, File { index, size, executable }, Link(Link)}`.
- **F25 (S, M)** The path inside an archive is a `String` with `""` = archive root: `split_archive_path ->
  (PathBuf, String)`, `extract(items: &[String])`, `ArchiveIndex::{children(folder: &str), listing, subtree,
  spelled}`, `path::normalize`, `index::below`, `walk::Item` names, `write::Job::path`, `ExtractResult::skipped`.
  An `ArchivePath` value type (normalized, `/`-separated, `is_root`, `parent`, `join`, `strip_prefix`) and an
  `ArchiveLocation { file, format, inner: ArchivePath }` (also the payload of `Place::Archive`, F1).
- **F26 (K)** The format is derived from the file name again and again (`ArchiveFormat::from_name(&name)` in
  `extract_with`, `extract_job::extracted_size`, `index::ArchiveIndex::open`, `path::split_archive_path`), with
  fallbacks that differ (`unwrap_or(Zip)`, `Some(Zip) | None => zip`). Read it once into `ArchiveLocation`.
- **F27 (K)** `ArchiveFormat` mixes formats that can be browsed, written and only extracted; `compress` returns an
  `Unsupported` error for `SevenZ` at run time, `write_tar::write` and `tar::tar_stream` return errors for `Zip` and
  `SevenZ`. `ArchiveFormat::{Zip, SevenZ, Tar(TarCompression)}` with `TarCompression::{None, Gz, Xz, Zst}`, and a
  `WritableFormat` subset, so the compiler rejects writing 7z and tar code never sees a ZIP.
- **F28 (G, M)** Compression level `Option<u32>` (`None` = default 6, clamped `min(9)` at use, `0` = store; tar.zst
  maps every other level to "fastest"). A `CompressionLevel::{Store, Level(1..=9)}` value type.
- **F29 (G)** `archive::extract::{extract, extract_with}(…, overwrite: bool, …)`, `write::{place, write_from}`,
  `source::Source::new(…, fill: bool, …)`, `index::ArchiveIndex::spelled(…, folders_only: bool)`. Enums
  (`Existing::{Keep, Replace}`, `Shortfall::{Stop, PadWithZeros}`).
- **F30 (S, G)** `write::ExtractResult { skipped: Vec<String>, errors: Vec<(String, String)> }`: archive paths and
  error messages as strings in pairs; `record`/`record_one` call `e.to_string()`. Typed `(ArchivePath, ExtractError)`.
- **F31 (G)** `archive::cache::Key = (PathBuf, u64, Option<SystemTime>)`: an anonymous "file stamp" tuple. A
  `FileStamp { size, modified }` value type (the same idea appears in `compare::tree::FileStamp`, F35, and in the
  watcher/learned folders of the app).

#### Comparing (`compare`)

- **F32 (G)** Indices are bare `u32` everywhere: `compare::files::collect::Candidates::{given_entry, distinct,
  aliases}`, `Origin::{Given(u32), Found { dir, name, len }}`, `Group::files: Vec<u32>`, `CompareResult::{unique,
  failed}`, `current -> (CompareResult, Vec<u32>)`, `search::{split, hash_all, finish}`. Newtypes `EntryIx` and
  `FileIx` (like `ItemIx`).
- **F33 (O, K)** `files::result::CompareResult` has two shapes chosen by `lists_unique: bool`: "given files" (with
  `unique`, `failed`, `pairing`) and "folder search" (only `unique_count`); `finish` and `current` branch on the bool
  and clear fields that do not apply. `enum CompareResult::{Given { … }, Searched { … }}` (or an inner
  `Listing` enum) with the shared counts on a common struct.
- **F34 (G, M)** `files::read::compare_pair -> Result<Pair, (u8, io::Error)>` where `0` = file a, `1` = file b
  (`if which == 0`); `hash_file -> io::Result<Option<Hash>>` where `None` = cancelled. A `Side::{A, B}` enum and
  `Pair::Cancelled`-like outcome (or `Err(Cancelled)`). `Hash = [u8; 32]` is an alias: a `ContentHash` newtype.
- **F35 (G)** `compare::tree::FileStamp = (u64, [i64; 4])` with positions `[modified a, changed a, modified b,
  changed b]` read as `stamp.1[0]`, `stamp.1[2]`; `Level = (PathBuf, PathBuf, String)`, `FileStampedPair =
  (PathBuf, PathBuf, String, FileStamp)`, `BytePair::key: &str` (names joined with `/` as a cache key),
  `TreeCompare::enters(…, attrs: (u32, u32))`, `TreeCompare::new(roots: (&Path, &Path))`, `volumes: (Volumes,
  Volumes)`. A generic `Sides<T> { a: T, b: T }`, `PairStamp { size, a: Times, b: Times }`, and a `RelPath` key.
- **F36 (G)** `compare::listings::Comparison::{pending, pending_folders}: Vec<(ItemIx, ItemIx)>`,
  `settle((i, j), same: bool)`, `into_marks -> (ItemVec, ItemVec)`, `Pending { files, folders }`: pairs as tuples
  and the verdict as a bool. `ItemPair { a, b }`, `Sides<ItemVec<CompareMark>>`, `Verdict::{Same, Differs}`.
- **F37 (G)** `compare::tree::Verdict { same: bool, unread: bool }`: four combinations of two bools, one of which
  never happens with `unread` set by a byte difference. An enum `Verdict::{Same { unread }, Different { unread }}`
  or `{Same, SameUnread, Different, DifferentUnread}`.
- **F38 (M)** `compare::files::keep::has_copy_mark` and `listing::stack::MARKS` hard-code English and German words
  (`"copy of "`, `"kopie von "`, `"copy"`, `"kopie"`, `"final"`, `"draft"`, …) next to the translated
  `CopyMark::current()`. A `CopyMarkWords` table per language (in the catalog, like `ops.copy_name`) instead of
  literals in two modules.
- **F39 (G)** `compare::files::link::LinkPair::modified: [i64; 2]` (duplicate, kept). Fields `duplicate_modified`,
  `kept_modified` (or `Timestamp` pairs, F12).

#### Transfer (`transfer`, `vfs`)

- **F40 (S, G) – the VFS speaks text.** `vfs::Vfs` takes `&Path` for both file systems; `server::vfs::RemoteVfs`
  finds its server part by stripping the `Server::key` string from the path text (`on_server`), builds child paths
  by string concatenation (`join`) and parents by slicing (`parent`); `Vfs::same_path` on a server is a byte compare
  of the text. Paths of one file system as an associated type (`LocalPath` for `LocalFs`, `ServerPath` for
  `RemoteVfs`), or one `VfsPath` enum, so a server path can never reach `LocalFs` and back.
- **F41 (K)** Local-vs-server behavior is chosen by `fs.local().is_none()` / `is_some()` checks all over the engine
  (`totals::add_totals` "link counts bytes", `engine::transfer::one`, `copier::note`, `delete::remove_tree`,
  `remove::remove_copied`, `transfer::source_entry`, `transfer::item`, `copier::replace`). Behavior belongs on the
  file system: `Vfs::link_counts_target_bytes()`, `Vfs::kinds_from_listing()`, `Vfs::missing_is_error()`, or an
  enum `FsSide::{Local(&LocalFs), Remote(&RemoteVfs)}` matched once.
- **F42 (O)** Parallel vectors for one record: `engine::copier::Copier::{copied: Vec<PathBuf>, copied_kinds:
  Vec<EntryKind>}` (the second only filled for servers) and `engine::delete::remove_tree::{stack, kinds}`. A
  `Vec<Copied { path, kind: Option<EntryKind> }>`.
- **F43 (K, O)** `file_ops::op::OpRequest { kind: OpKind, sources, target: Option<ItemPath> }`: `target` only exists
  for copy and move, and `run::run` reports a missing target at run time (`OpError::at(Path::new(""), …)`, an empty
  path as "no path"). `enum OpRequest::{Copy { sources, target }, Move { sources, target }, Delete { sources },
  Trash { sources }}`.
- **F44 (O)** `file_ops::op::OpKind` and `job_queue::JobKind` repeat `Copy`, `Move`, `Delete`, `Trash`; `JobKind`
  adds the other jobs. `JobKind::Transfer(OpKind)` or one enum.
- **F45 (S) – errors as text.** `file_ops::op::OpError { path, message: String }`, made with `e.to_string()` /
  `t(…)` at about 50 places (engine, archive, compare, rename, links, trash). The UI cannot tell kinds apart, and
  `trash::trash` matches errors by path to copy their message. `OpError { path, cause: OpCause }` with
  `OpCause::{Io(io::ErrorKind, …), NotFound, CannotCopyRoot, IntoItself, SameItem, FileFolderClash,
  SpecialFile, LinkSkipped, NoTrashOnServer, StillExists, …}` and `Display` at the UI. (Review item 6, still open.)
- **F46 (G)** Tuples in outcomes and inputs: `OpOutcome::moved: Vec<(PathBuf, PathBuf)>`, `engine::move_as(pairs:
  &[(LocalPath, LocalPath)])`, `rename::RenameResult::done: Vec<(OsString, OsString)>`,
  `rename::execute(pairs: &[(OsString, OsString)])`, `links::LinkOutcome::errors: Vec<(OsString, String)>`,
  `start::Resolved = Option<(Arc<dyn Vfs>, PathBuf)>`. `Move { from, to }`, `Rename { old, new }`.
- **F47 (G)** Bool parameters choosing behavior: `engine::cx::Cx::moving` and `Engine::new(moving: bool, …)` (there
  is `OpKind` for it), `count::counted(…, threaded: bool, …)`, `start::sides(ctx, memo: bool)`,
  `RemoteVfs::new(…, memo: bool)`, `Files::copy_file(…, keep_created: bool, …)`, `server::items::create(…,
  is_folder: bool, content)`, `conflict::Conflict::local: bool`. Enums (`TransferMode::{Copy, Move}`,
  `Counting::{Alongside, First}`, `NewItem::{Folder, File(Vec<u8>)}`).
- **F48 (M)** `links::create_links(names: &[String])`: an empty string means "use the source's name". `&[Option<…>]`.
- **F49 (S)** `job_queue::DriveKey(String)` filled from `Server::key()` or `PathCase::path_key` text. `enum
  DriveKey::{Server(Server), Volume(PathKey)}`.
- **F50 (G)** `job_queue::small_totals -> Result<Option<(u64, u64)>, Cancelled>` and `is_small(bytes, items)`:
  `Totals` exists; return it and put `is_small` on it.
- **F51 (K)** `engine::copier::Copier::replace` removes the temporary file with `EntryKind::Link` and the comment "a
  file or a link"; the kind is used as a flag. A `Vfs::remove_file_or_link` (or the real kind).
- **F52 (G)** `vfs::files::FileIdentity = (u64, u128)` (volume, file number). A struct with named fields.
- **F53 (M)** `file_ops::progress::Progress::phase: AtomicU8` with two hand-written tables (`0 => Scanning` …,
  `Phase::Scanning => 0` …). `#[repr(u8)]` on `Phase` and one `TryFrom<u8>`.

#### Searching (`search`)

- **F54 (S) – saved searches stored as typed text.** `search::saved::definition::SavedSearch { id: String, folder:
  String, extensions: String, name_pattern: String, … }` and `Modified::Between { from: String, to: String }`: the
  id is text, the folder is text (not a `Place`/`LocalPath`), and the extension list and the dates are kept as the
  user typed them and parsed again on every run (`criteria::Criteria::new` → `parse_extensions`, `parse_date`).
  `SavedSearchId`, `folder: LocalPath`, `extensions: Vec<Extension>`, `from/to: Option<NaiveDate>`, parsed once in
  the dialog. (Changing the stored form needs the user's decision; there is no migration.)
- **F55 (M)** `search::saved::{by_id(list, id: &str), name_taken(…, except: &str), suggest_name(…, except: &str,
  …)}`: `""` stands for "no search excepted". `Option<&SavedSearchId>`.
- **F56 (G)** `search::content::find_in_file -> io::Result<Option<(usize, String)>>`,
  `scan::Scanner::find -> …Option<(usize, String)>`, `saved::criteria::Hit::line: Option<(usize, &str)>`. A
  `LineMatch { line, snippet }`.
- **F57 (G, M)** `saved::criteria::Criteria { min_size: u64 (0), max_size: u64 (u64::MAX), sized: bool, since:
  Option<i64>, until: Option<i64> }`: a range encoded by sentinels plus a flag. `Option<SizeRange>` and a
  `TimeRange`.

#### Trees and usage (`tree`, `usage`)

- **F58 (M, G)** `tree::scan::NONE: u32 = u32::MAX` as "no node" (`Node::parent`, `remap -> Vec<u32>` "NONE: gone",
  `Tree::path` loop), node ids as bare `u32` (`Tree::{name, lower, os_name, children, node_mut}`, `graft::Kid::Old`).
  A `NodeId` newtype and `Option<NodeId>`.
- **F59 (G, K)** `tree::scan::Node::flags: u8` with `Node::{HIDDEN, LINK, DENIED, FOREIGN}` tested by hand
  (`bits & Node::LINK == 0`), built from `attrs` by `entry_flags(attrs: u32) -> u8`. A `NodeFlags` bit-set type.
- **F60 (O)** `tree::scan::Node` carries folder-only fields (`own`, `complete`, `first`, `files`, `dirs`, `entries`)
  for files too, next to `kind: NodeKind`. Keep the flat layout but give `NodeKind::Folder` the folder facts (or a
  `Folder` accessor that only exists for folders).
- **F61 (M)** `usage::disk_usage`: node 0 is the root and doubles as "no parent" (`Node::parent: u32`, `while i !=
  0`, `if p == 0`), `Node::name: String` is empty for the root and for `SmallerFiles`. `Option<NodeId>` and
  `NodeKind::SmallerFiles { count }` without a name.
- **F62 (G)** `usage::disk_usage::Rect = [f32; 4]` (x, y, width, height) passed to `squarify`; a struct with fields.
- **F63 (K, S)** `usage::media::read(path, ext: &str)` dispatches on extension strings (`"mp4" | "m4v" | …`),
  `has_media_info(ext)` searches two string arrays. A `MediaFormat` enum read once from the extension, with
  `has_dimensions()` / `has_duration()`. `MediaInfo { dimensions: Option<(u32, u32)>, duration: Option<f64> }`:
  `Dimensions { width, height }` and `std::time::Duration`.
- **F64 (M)** `usage::folder_sizes::FolderSize::allocated` ("0 where the reader does not know it"). `Option<u64>`.
- **F65 (S)** `usage::hash::{file_hash, sha256_file} -> io::Result<String>` (hex text as the result of hashing),
  `Sha256::finish -> [u8; 32]`. A `Digest` value (algorithm + bytes) with `to_hex()` at the display/clipboard edge.

#### Smaller items

- **F66 (S)** `ids::new_id() -> String` (32 hex characters) and `ids::next_number() -> u64`: the id generators hand
  out raw text and numbers that `WindowId`, `GroupId`, tab ids and saved-search ids wrap later. Generic
  `Id<T>`-style constructors per id type.
- **F67 (S)** `rename::RenameError::{Exists { new: String }, Failed { old: String, … }}` and
  `rename::RenamePreview { old: String, new: String }`: names as `String` while the rest of rename works with
  `OsString` (lossy for non-Unicode names). `OsString`/`FileName`.
- **F68 (G)** `rename::RenameOptions { use_regex: bool, match_case: bool, replace_all: bool, digits: u8 (clamped
  1..=10 at use), start: u32 }`, `compile -> Result<_, ()>` (the cause is dropped). `SearchMode::{Text, Regex}`,
  `Digits` newtype, a real `RegexError`. `rename::pattern::expand` matches token names as strings per call: a
  parsed `Pattern(Vec<Token>)` made once.

### filemar-core

Read completely. Grouped by context. Many core findings are consumers of the fs findings: core keeps places,
paths, times and tags in the same text and number carriers.

#### Paths and places kept as text

- **C1 (S, G) – stored places are `String`.** `session::TabState::path: String` (`""` = no path, dropped in
  `SavedTabSession::instantiate`), `session::TerminalState::directory: String`, `navigation::RecentFolders(Vec<String>)`
  (`visit(&str)`, `menu(current: &str)`), `navigation::Favorite::{Folder(String), File { file: String }}`,
  `NavPrefs::hidden_favorites: Vec<String>`, `cloud::SyncPair::local: String`, `machine::FontFace::path: String`. Every
  user re-parses with `Path::new(…)` and writes back with `to_string_lossy()` (`favorites::follow_move`,
  `CloudSettings::pair_of`). In memory these are `Place` (F1) or `LocalPath`; text only in the serde form.
- **C2 (S, G) – maps keyed by path-key text.** `folder_colors::FolderColors::colors: BTreeMap<String, Rgb>`,
  `ListPrefs::saved_views: BTreeMap<String, SavedView>`, `tags::TagIndex::items: BTreeMap<String, (String, String)>`,
  and the `Vec<String>` keys in `shelf::Shelf::{remove, groups}`. The keys are turned back into paths
  (`Path::new(key)` in `FolderColors::{children_of, below, move_path}`, `TagIndex::{children_of, move_path}`) and moved
  by slicing the text (`key[from_len..]`). A `PathKey` type (F7) with `parent`, `is_under`, `rebase`, and maps keyed by
  it; the stored path beside it as `LocalPath`.
- **C3 (G) – `PathBuf` where the type is known.** `navigation::History::{back, forward}: VecDeque<PathBuf>` (virtual
  places and servers as paths, F1); `History::navigated` treats an empty `from` as "no previous folder" (M);
  `shelf::ShelfItem::path: PathBuf` and `Shelf::plan -> Plan { sources: Vec<PathBuf> }`; `undo::UndoEntry` paths
  (`Move`, `Created`, `Trashed`, `Tags`), which the comment in `revert::move_back` declares local ("Undo entries come
  only from operations on this computer") before converting with `LocalPath::from_system`. Use `Place` for history and
  `LocalPath` where only this computer is possible, so the invariant is the type's.
- **C4 (G, M) – path plus a bool.** `custom_commands::Target<'a> = (&'a str, bool)` (path text, is folder),
  `Shelf::add(items: (PathBuf, bool))`, `ShelfItem::dir: bool`, `Favorite::new(path, is_file: bool)`,
  `FolderApp::launch` building `[(folder, true)]`. An `(ItemPath, ItemKind)` pair type (F9, F11), e.g.
  `Item { path, kind }`.
- **C5 (S) – names taken out of path text by hand.** `copy_path::name`, `custom_commands::{name, extension}`,
  `launch::resolve::select_target`, `cloud::rsync::SyncPair::title`, `shell::CustomShell::info` each split at `/` and
  `\` themselves (with different root and trailing-separator rules). `copy_path::format_paths(paths: &str)` takes text.
  Once paths are typed, the name comes from the type; `format_paths` takes `&[Place]`/`&[ItemPath]` and only writes
  text.
- **C6 (M) – empty path as "none".** `ShelfItem::folder()` returns `Path::new("")` for a root;
  `Shelf::add` skips empty paths; `job::Job::wait` reports a crash as `OpError { path: PathBuf::new(), … }`.
  `Option<&Path>` / an error without a path (F43, F45).
- **C7 (K) – kind of an input decided by prefixes.** `address::starts_new_path` (`"::"`, `"://"`, drive letter),
  `launch::resolve::resolve_path` (`THIS_PC_CLSID`, `"shell:"`, `"::"`, server URL turned into a `PathBuf` with
  `RemotePath::to_path`, `Place::this_pc().into_path()`). Both are input boundaries, so the checks belong there, but
  the result must be a typed `Place` / `LaunchInput::{ShellFolder(String), Place(Place), Path(PathBuf)}`, not a path
  text that `PlaceKind::of` parses again (`launch::resolve`, `undo::UndoEntry::folders` with `Place::trash().into_path()`).
- **C8 (S) – `file:` URL decoded into text.** `launch::url::file_url_to_path -> Option<String>`,
  `address::clean_pasted -> Vec<String>`, `address::clean_line -> String`. The cleaning is input work and fine; the
  result should go straight into the address parser that makes the `Place`, instead of handing a cleaned `String` on.

#### Commands, programs and shells

- **C9 (S, K) – argument templates parsed on every launch.** `custom_commands::CustomCommand::arguments: String` and
  `working_dir: String` are split (`split_args`) and searched for `{…}` keys matched as strings (`"path"`, `"paths"`,
  `"name"`, `"nameNoExt"`, `"ext"`, `"folder"`; unknown keys stay as text) in `fill` on every call; `{paths}` is
  recognized by comparing the whole argument text. The same for `folder_apps::FolderApp::arguments` and
  `launch::CustomShell::arguments`. An `ArgTemplate(Vec<Arg>)` with `Arg = Vec<Piece::{Text(String),
  Placeholder(Placeholder)}>` and `Placeholder::{Path, Paths, Name, NameNoExt, Ext, Folder}`, parsed once when the
  setting is read; `Display` writes the typed text back (stored form unchanged).
- **C10 (S, M) – command fields with sentinel text.** `CustomCommand::working_dir: String` (`""` = current folder),
  `extensions: String` (`.ps1; .psm1` or `jpg png`, split and lowercased per call in `extension_list`), `program:
  String` ("a full path, a program on the PATH, or a document / URL"). `working_dir: Option<ArgTemplate>`,
  `extensions: Vec<Extension>` (F15), `program: Program::{Path(PathBuf), OnPath(String), Document(…)}` decided at
  input. (Stored form: changing it needs the user's decision.)
- **C11 (O) – `FolderApp` borrows `CustomCommand`.** `FolderApp::launch` builds a throwaway `CustomCommand` to reuse
  its launch code. The shared part (program, argument template, launch) is a type of its own (`ProgramCall`) used by
  `CustomCommand`, `FolderApp` and `CustomShell`.
- **C12 (G) – `Launch { program: String, args, working_dir: String }`.** The working folder is a path as text.
  `working_dir: PathBuf` (or `LocalPath`).
- **C13 (S, K) – shell ids with a text prefix.** `launch::shell::ShellInfo::id: String`, user shells get
  `format!("{CUSTOM_ID}{name}")` with `CUSTOM_ID = "custom:"`; `TerminalPrefs::default_shell: String` (`""` = platform
  default), `session::TerminalState::shell: String`, `launch::find_shell(shells, id: &str)`. `enum ShellId {
  Detected(String), Custom(String) }` with serde as `custom:<name>` and `Option<ShellId>` for the default.
- **C14 (S, K) – command-line switches as strings.** `launch::Args::switches: Vec<String>` (lowercased `--…`),
  `Args::has_switch(&str)`, `Args::from_pid` re-parses `--from-pid=<n>` on each call; `Args::{path, select}:
  Option<String>`. `enum Switch { NewWindow, FromPid(u32), Autostart, Restart, Other(String) }` parsed in
  `tokens::parse`; the Explorer switches likewise (`ExplorerSwitch::{Select, E, Root, N, Separate, IdList}` instead of
  `SWITCHES: [&str; 6]` and lowercase matching).
- **C15 (S, M) – forwarding a target as positional strings.** `launch::Target::to_forward -> Vec<String>`
  (`["--open", folder, select or ""]`), `from_forward` finds the marker by text and reads `""` as "nothing to select".
  The IPC boundary may stay text, but as one serialized `Target` (serde), not positions with an empty-string
  sentinel. `Target::Folder { folder: PathBuf, select: Option<String> }` → `folder: Place`, `select: Option<FileName>`.

#### Cloud and rsync

- **C16 (S, K) – `CloudId(pub String)` built as `"<kind>:<account>"`.** `CloudId::new(provider.key(), &label)`,
  `CloudId::rsync(pair_id)`, and `CloudId::rsync_pair` reads the pair back by stripping `"rsync:"`;
  `CloudSettings::remove_pair` uses that to find hidden entries. `enum CloudId { Account { provider, account },
  SyncRoot(String), Dropbox(DropboxAccount), Rsync(SyncPairId) }` with the text form only in serde.
  `clients::parse_dropbox_info` loops over `["personal", "business"]` strings → `DropboxAccount::{Personal, Business}`.
- **C17 (S, K) – rsync pair fields as text.** `SyncPair::id: String` (→ `SyncPairId`, also the key of
  `Session::sync_runs: BTreeMap<String, SyncRun>`), `local: String` (`""` = not set, parsed in `pair_of` each time),
  `remote: String` whose kind (`host:path`, `user@host:path`, `rsync://`, another local folder) is decided by
  `is_remote(&str)` twice per `arguments` call. `remote: SyncRemote::{Ssh { user, host, path }, Daemon(Url),
  Local(LocalPath)}` parsed at input. `CloudSettings::{pair, remove_pair}(id: &str)` take the id as text.
- **C18 (S) – problems as message ids.** `SyncPair::problem() -> Option<&'static str>` and `tags::invalid_name ->
  Option<&'static str>` return message ids as the error type. `enum PairProblem { NoLocal, NoRemote }`,
  `enum TagNameError { Empty, Comma, TooLong }` with the message id on the type.
- **C19 (G, M) – `SyncRun { at: i64, ok: bool, message: String }`.** The outcome is a bool plus a message that only
  means something when `ok` is false. `SyncRun { at: Timestamp, outcome: SyncOutcome::{Done, Failed(String)} }`.
- **C20 (G) – `SyncPair::arguments(dry_run: bool, …)`.** `RunMode::{Preview, Run}`. `rsync::PathStyle` shares its
  name with `copy_path::PathStyle` but means something else (the rsync build's path flavor): rename
  (`RsyncPathFlavor`).
- **C21 (S, M) – `RememberedServer { address: String, user: String }`.** The address as typed, parsed again by
  `ServerAddress` wherever it is used; `user` `""` = none. `CloudSettings::{remember_server, forget_server}` take
  `&str`. Store a parsed `ServerAddress` (F4) with `Option<UserName>`.

#### Settings, looks and views

- **C22 (S) – column widths keyed by text.** `ListPrefs::column_widths: BTreeMap<String, f32>` and
  `folder_view::ClassicLook::widths: BTreeMap<String, f32>` key by `Column::id()` strings although `Column` is an enum
  (`Hash`/`Eq`; add `Ord`). `BTreeMap<Column, Width>`; `Column::id` stays only as its serde name.
- **C23 (M, K) – `Column::group() -> u8`.** `0` own columns, `1` dates, `2` media, `3` cloud. `enum ColumnGroup {
  Item, Dates, Media, Cloud }`.
- **C24 (K, M) – the classic modes as string constants.** `kinds::ModeId(&'static str)` is an open id (views register
  modes), but core matches its five classic constants with a fallback arm: `zoom::sizes` (`_ => &[]`),
  `settings::IconSizes::get` (`_ => 0`), `ListPrefs::icon_size` (`LARGE_ICONS` special-cased, `0` = none). The icon
  sizes are split over two settings (`IconSizes` for four modes, `LargeIconSize` for the fifth). A `ClassicMode` enum
  with `zoom_steps()` and one `IconSizes` map over it; `ModeId::classic() -> Option<ClassicMode>`; `icon_size ->
  Option<IconSize>`.
- **C25 (S) – `Debug` text as a stored key.** `ModeId`'s `Debug` exists because "the keymap stores a command's
  shortcut under its debug text (`View(Details)`)"; `navigation::sidebar::known_sections` matches stored names with
  `format!("{s:?}") == *n`. Persistence must not depend on `Debug`: serde names (`SidebarSection` already derives
  `Deserialize`; read each entry leniently) and a real `CommandId` (see C26).
- **C26 (S, M) – shortcuts as two strings.** `Settings::shortcuts: BTreeMap<String, String>`: command id text →
  GPUI keystroke text, `""` = no shortcut. `BTreeMap<CommandId, Binding::{None, Keys(Keystroke)}>`, both parsed when
  the file is read.
- **C27 (S, M) – settings strings with `""` = default.** `Appearance::language` (`""` = follow the OS, I1),
  `UpdatePrefs::skipped_update` (a version as text, `""` = none → `Option<Version>`),
  `TerminalPrefs::default_shell` (C13).
- **C28 (M) – `0.0` = default size.** `Layout::preview_width`, `Layout::shelf_height` (`0 = default`).
  `Option<PaneSize>`.
- **C29 (G) – placement bools.** `TerminalPrefs::terminal_below`, `TabState::terminals_below` → `TerminalPlacement::{
  Below, Beside}`; `History::nearest(back: bool)` → `Direction::{Back, Forward}`; `zoom::{step, pane_step}(larger:
  bool)` → `ZoomStep::{In, Out}`; `tags::edit(…, on: bool)` → `TagChange::{Add, Remove}`;
  `SectionLayout::{move_section, move_among, can_move}(delta: isize)` used as ±1 → `Step::{Up, Down}`.
- **C30 (M) – `SectionLayout::position -> usize` with `usize::MAX` = not found.** `Option<usize>` (or no fallback,
  since `ordered` holds every section).
- **C31 (S, O) – load reports as text.** `store::Report::{dropped, unusable}: Vec<String>` hold field paths built as
  text in `lenient::fix` (`format!("{path}.{key}")`, `"[{index}]"`), `vec![String::new()]` means "everything"
  (M); `Settings::drop_nameless -> Vec<String>` returns field names that `Settings::import` matches as `"tags"` to pick
  a message. `FieldPath(Vec<Segment::{Key(String), Index(usize)}>)` with `Display`, `enum Pruned { Everything,
  Fields(Vec<FieldPath>) }`, `enum NamelessList { Tags, SavedSearches }`. `Report { dropped, unreadable: bool }`
  encodes three outcomes (`Clean`, `Pruned`, `Unreadable`) in two fields.
- **C32 (S) – view section ids as `&'static str`.** `view_sections::Section::new("classic")`,
  `ViewSections::{raw: BTreeMap<String, toml::Table>, typed: Vec<(&'static str, …)>}`, `get/change/remove(view:
  &str)`. A `ViewId` newtype shared with the view registry (the same ids name the views' modes and sections).
- **C33 (G) – `UpdateSources(Vec<String>)`.** A source is "a share or web folder", decided later by
  `update::is_web` (`contains("://")`). `Vec<UpdateSource>` with `UpdateSource::{Folder(PathBuf), Web(HttpsUrl)}`,
  parsed in `From<String>` (C38).

#### Session

- **C34 (M) – ids with an empty value.** `session::ids` `WindowId`/`GroupId` have `empty()`/`is_empty()` for "no id"
  ("a record read from an old or broken session, or a stand-in where none applies"), and `From<String>` accepts any
  text. `Option<WindowId>` where none applies; the id itself a `u128` (F66) with a hex text form.
- **C35 (O) – tab strip fields repeated.** `WindowSession` and `SavedTabSession` both hold `tabs`, `groups`,
  `active_tab: usize` (clamped at use); `SavedTabSession::instantiate -> (Vec<TabState>, Vec<TabGroup>, usize)`. A
  `TabStrip { tabs, groups, active }` type with `instantiate` on it.
- **C36 (O, G) – `TabState` mixes three concerns.** The tab's content (`path`, `shell_tab: bool` = no file list,
  `recursive`), its terminal pane (`terminals`, `active_terminal: usize`, `terminals_below`, `terminal_ratio`,
  `terminals_hidden`) and the split (`split: bool` = "this tab is the left half, the next tab the right one",
  `split_ratio` only meaningful when `split`). `TabContent::{Folder { place, recursive }, ShellOnly}`, a
  `TerminalPane` struct, and the split as a value that names both halves (or `split: Option<SplitRatio>`).
- **C37 (G) – times as `i64`.** `WindowSession::closed_at: Option<i64>`, `SavedTabSession::saved: i64`,
  `Session::close_window(…, now: i64)`, `SyncRun::at`. `Timestamp` (F12). `Session::recent_files: RecentFolders`: a
  list of files in a type named for folders (`RecentPlaces`).

#### Update

- **C38 (S, K) – update locations as text.** `update::{is_web, is_https, check_address, check_package_address,
  manifest_location, resolve}` all take `&str` and decide "web or file" by `contains("://")` again in each;
  `manifest_location` and `resolve` build URLs and paths by string concatenation (`format!("{dir}/{name}")`,
  `rfind('/')`); `Package::url: String` is rewritten in place. `enum UpdateLocation { Web(HttpsUrl), File(PathBuf) }`
  made once (refusing `http://` at that point), with `join(name)` / `resolve(relative)` per variant.
- **C39 (S) – target and digests as text.** `update::target() -> String` (`"linux-x86_64"`) compared with
  `Manifest::target: String`; `Package::{sha256, exe_sha256}: String` compared with `eq_ignore_ascii_case` against
  `sha256_file -> String` (F65). `Target { os, arch }` and a `Sha256Digest([u8; 32])` parsed from the manifest.
- **C40 (M) – package sentinels.** `Package::exe: String` (`""` for an AppImage), `Package::size: u64` with
  `size_limit(0)` = "not announced". `size: Option<u64>`; the program path belongs to the package kinds that have one
  (`PackageKind::{Zip { exe }, Tarball { exe }, AppImage}` after parsing).
- **C41 (K) – update file names built and parsed in four places.** `install::{sibling, started_marker,
  download_file, new_program}` and `cleanup` (strips `DOWNLOAD`/`NEW` prefixes and checks digits).
  `enum UpdateFile { Old, Started, Download(Pid), New(Pid) }` with `path_next_to(target)` and `parse(name)`.
- **C42 (G) – durations as `u64` seconds.** `FIRST_CHECK_DELAY_SECS`, `CHECK_INTERVAL_SECS`. `Duration` constants.
  `Manifest::date`/`Release::date: String` – a date type (or keep as display text and say so).

#### Tags

- **C43 (S, O) – the stored tag value is the working type.** The comma-separated attribute text travels everywhere:
  `tags::{names, has, edit, renamed, mask, add_missing}(value: &str, …)`, `TagStore::{read, write}` with
  `Option<String>`, `TagIndex` stores `(path text, value text)` and answers `get -> Option<&str>`, `under ->
  Vec<(PathBuf, String)>`, `paths_with(name: &str)`, `undo::UndoEntry::Tags { previous: Vec<(PathBuf,
  Option<String>)> }`. `ItemTags(Vec<TagName>)` parsed once at the `TagStore` boundary (and written back there), with
  `contains`, `with`, `without`, `renamed`; `TagName` a validated newtype (C18).
- **C44 (O, G) – the tag list as free functions over `Vec<TagDef>`.** `position(list, name)`, `mask(list, value)`,
  `add_missing(&mut Vec<TagDef>, value)`; `ListPrefs::tags: Option<Vec<TagDef>>`. A `TagList` type owning the order
  that hands out `TagBit`s and `TagSet` masks (F19): `TagMask = u64` is a bare alias today, and `MAX_SHOWN` is checked
  by hand in `mask`.
- **C45 (M) – palette positions as numbers.** `folder_colors::PALETTE: [(&str, Rgb); 9]` (message id, color pairs),
  `tags::gray()` is `PALETTE[8].1`, `tags::defaults()` picks `[0, 1, 2, 3, 5, 6, 8]`. `enum PaletteColor { Red, …,
  Gray }` with `name()` and `rgb()`; `folder_colors::next_group_color` iterates the enum.

#### Undo, jobs and errors

- **C46 (G) – undo pairs as tuples.** `UndoEntry::Rename { pairs: Vec<(OsString, OsString)> }`, `Move { pairs:
  Vec<(PathBuf, PathBuf)> }` (F46). `Renamed { old, new }`, `Moved { from, to }`.
- **C47 (K, O) – `UndoEntry::SavedSearch { before: Option, after: Option, index }`.** Four combinations, one of which
  (both `None`) is meaningless; `is_empty` compares `before == after`. `SavedSearchChange::{Added(after),
  Edited { before, after }, Deleted(before)}` with the index.
- **C48 (S) – translated text inside `io::Error`.** `undo::revert::move_back` (`ops.original_name_taken`,
  `common.not_found`, `common.no_parent_folder`, and `io::Error::other(e.message.clone())` turning an `OpError` back
  into an `io::Error`), `update::tar` (`update.package_cut_off`, `update.package_damaged`), `command_line::batch_arg`,
  `tags::unsupported`. The error kind is the domain fact; the message is chosen at display. Typed causes (F45:
  `OpCause::{NameTaken, NotFound, NoParent, …}`, `TarError`, `TagError::Unsupported`).
- **C49 (O) – undo bypasses its own port.** `undo::revert` checks existence with `Path::symlink_metadata` and moves with
  `std::fs::{create_dir_all, rename}` directly, next to the injected `Files`/`Trash` ports it uses for the rest. The
  file-system questions go through `Files`.
- **C50 (O, M) – job end state as a bool plus an option.** `job::End { finished: bool, result: Option<JobResult>,
  notify }`: `result == None` after `finished` means "crashed". `enum End { Running { notify }, Done(JobResult),
  Crashed }`. `job::start` names the thread from `format!("{:?}", request.kind)` or `"Remote"`.

#### Smaller items

- **C51 (G) – `shelf::Group::items: Vec<usize>`.** Indexes into the shelf; a `ShelfIx` newtype.
- **C52 (O) – `Favorites` is a trait implemented for `Vec<Favorite>`.** An extension trait stands in for a
  `FavoriteList` type; its `move_to` repeats `navigation::move_entry`. The hidden favorites are a separate
  `Vec<String>` beside the list (`is_hidden`, `set_hidden`, `follow_move` keep the two in step by path text): a
  `shown: bool` on each entry, or a `FavoriteList { entries, hidden }` that owns both.
- **C53 (O) – `folder_colors::FolderColors::{children_of, below}` return `Vec<(String, Rgb)>` /
  `Vec<(PathBuf, Rgb)>`.** Named results (`ColoredFolder { name | path, color }`).
- **C54 (G) – `SavedTabSession` names compared with `to_lowercase()`.** `Session::save_tab_session`. A `SessionName`
  with case-insensitive equality.

### filemar-remote

Read completely. The protocol parsing itself (FTP listing lines, SFTP metadata, `known_hosts`) is boundary work and
fine; the findings are what crosses into filemar's model.

- **R1 (O, S) – connect problems smuggled through `io::Error`.** `login::Problem` (`NeedsPassword`,
  `UnknownHostKey`, `ChangedHostKey`) is boxed into an `io::Error` (`Problem::into_error`, picking an `ErrorKind` per
  variant) and recovered by downcasting (`login::problem(&io::Error)`), because `RemoteHub::connect` and
  `Hub::login` return `io::Result`. `Result<Arc<dyn RemoteFs>, ConnectError>` with `ConnectError::{NeedsUser(Problem),
  Io(io::Error)}`; the caller matches instead of downcasting.
- **R2 (S) – host-key fingerprints as text.** `Problem::UnknownHostKey { algorithm: String, fingerprint: String }`,
  `Problem::ChangedHostKey { fingerprint: String, … }`, `Login::accept_host_key: Option<String>`,
  `sftp_auth::Client::accept: Option<String>` compared with `key.fingerprint(…).to_string()`. A `HostKeyFingerprint`
  value (algorithm + SHA-256 bytes) with `Display`.
- **R3 (M, S) – empty user = anonymous / default.** `ftp::FtpFs::connect` decides anonymous login with
  `server.user.is_empty()` and fills `"anonymous"` / `"anonymous@"`; `sftp_auth::Target::of` filters the empty user
  and falls back to `common::Env::user_name()`, itself `""` when unknown. `ftp::Login { user, password: String, tls:
  bool }`. With F3's `Option<UserName>`: `FtpLogin::{Anonymous, User { name, password }}` and the TLS choice from
  `Protocol` (`Security::{Plain, ExplicitTls}`) instead of a copied bool.
- **R4 (S) – server paths cut and joined as text.** Every `RemoteFs` method takes `&str` (F2); `ftp::FtpFs::stat`
  splits with `rsplit_once('/')` and checks `path == "/"`, `sftp::SftpFs::list` joins with `format!("{dir}/{name}")`,
  `stat` takes the name with `rsplit('/')`; `home: String`, `Hub::home -> Option<String>`. `ServerPath` (F2)
  with `parent`, `name`, `join`, `is_root`.
- **R5 (G, K) – raw attribute bits and zero times built here.** `ftp_list::meta` and `sftp::item_meta` assemble
  `attrs` from `ATTR_DIRECTORY | ATTR_LINK | ATTR_HIDDEN` (hidden decided by a leading `.` in both, separately),
  test `meta.attrs & ATTR_LINK != 0`, and write `size: 0` for folders; times `map_or(0, …)` and `server::secs`
  (F11, F12). `set_modified(path, secs: i64)`: SFTP does `u32::try_from(secs).unwrap_or(0)` (a time past 2106 or
  before 1970 silently becomes the epoch), FTP skips an invalid time. With `ItemKind` / `Attrs` and `Timestamp` the
  conversions are one constructor per protocol, and an unrepresentable time is an error.
- **R6 (G) – Unix mode and owner as raw values.** `RemoteMeta { mode: Option<u32>, owner: Option<String>, group:
  Option<String> }`; `ftp_list::mode` assembles the bits by shifting, `sftp` masks `p & 0o7777`,
  `RemoteFs::set_mode(path, mode: u32)`; owner/group are a name or a numeric id turned into text
  (`uid.to_string()`). A `UnixMode` bit-set (with `Who::{Owner, Group, Others}` × `Access::{Read, Write, Execute}`)
  and `Owner::{Name(String), Id(u32)}`.
- **R7 (S) – protocol errors flattened to text.** `common::other(e)` = `io::Error::other(e.to_string())`,
  `ftp::ftp_error` uses the server's reply body or `"FTP {code}"`, `sftp::sftp_error` the status message or code text;
  `common::timed_out` and `ftp::not_found` put translated text into the `io::Error` (C48). The status codes are the
  domain facts: a `RemoteError::{Ftp(Status, reply), Sftp(StatusCode, message), Ssh(…), TimedOut}` kept as the
  error's source, with the text made at display.
- **R8 (G) – listing format as a bool.** `ftp::FtpFs::mlsd: bool` and `ftp_list::parse(line, mlsd: bool) ->
  Option<(String, ItemMeta)>`. `enum ListCommand { Mlsd, List }` with `parse(line)` on it, returning a named
  `Listed { name, meta }`.

### filemar-platform

Read completely (ports, `common`, the Linux and the Windows adapter). Parsing system formats (mountinfo,
`globs2`, desktop entries, registry values, FILE_FULL_DIR_INFO, D-Bus replies) is boundary work and fine; the
findings are about the port types and what leaves the adapters.

- **P1 (S, K) – virtual places reach the folder readers as path text.** Both `DirReader` implementations call
  `PlaceKind::of(dir, &PLACE_RULES).is_this_pc()` in `read_dir_labeled`, `read_dir_until` and `read_subfolders`, and
  the Windows one takes the server of a share list with `kind.name_in(dir)` to call `network::list_shares(server:
  &str)` (which builds `\\{server}` again); `lib::place_rules` exists for that parse. `common::virtual_folders::list_drives`
  names This PC's items by their root path text, "so the list's `folder.join(name)` is the drive itself". With F1
  the readers get only `LocalPath` folders; This PC and share lists are listings of their own `Place` variants,
  served by a `Places::this_pc()` / `Network::shares(&ServerName)` port.
- **P2 (K) – URLs opened as paths.** `Launcher::open_url(url: &str)` is `shell::open(Path::new(url))` on both
  systems, and the Linux `shell::open` finds out again with `contains("://")` whether its path is an address. An
  `HttpsUrl` (C38) parameter and an `open_url` of its own per adapter.
- **P3 (G, M) – raw attributes and zero times at the ports.** `Icons::needs_item_icon(ext, attrs: u32)` (the Windows
  adapter tests `ATTR_DIRECTORY`, `ATTR_READONLY | ATTR_SYSTEM`), `Icons::{type_icon, type_name}(ext: &str /* "" =
  none */, is_dir: bool, …)`; both dir readers, `virtual_folders::list_drives` and `network::list_shares` build
  `ATTR_*` bit sets; Windows `dir_reader::filetime_to_unix(0) = 0`, `change_time`/`allocation_size` return `0` for
  unknown, `hard_link_id: 0`; Linux sets `ATTR_HIDDEN` from a leading dot in three places. F11/F12/F13, and a
  `FileType::{Folder, File(Option<Extension>)}` parameter for the type icon and name.
- **P4 (M) – `ParentWindow(pub isize)` with `0` = none.** `ParentWindow(0)` is passed by `open_url`, `start`.
  `Option<ParentWindow>`.
- **P5 (S, M) – credentials as two strings.** `ConnectRequest { user: String, password: String }`: "both empty:
  anonymously (Linux) or with the signed-in user's credentials (Windows)"; the Linux adapter merges `request.user`
  (`""` = none) with `request.address.user: Option<String>` (F4) and `linux::connect::connect(address: &str, user,
  password)` passes `--anonymous` when both are empty; Windows turns empty strings into null pointers.
  `drive: Option<char>` plus `remember: bool`, which only means something with a drive. `Credentials::{Default,
  User { name, password }}`, `drive: Option<DriveMapping { letter: DriveLetter, persistent: bool }>`.
- **P6 (K, G) – drive letters and UNC paths read from path text (Windows).** `eject::eject` takes the first char of
  `to_string_lossy()`, `network::device` likewise, `network::disconnect` and `locations::is_remote` test
  `starts_with(r"\\")`, `drives::network_display_name` splits the remote text; `drives::remote_path -> Option<(String,
  bool)>`, `remembered_mappings -> Vec<(char, String)>`, `Network::free_drive_letters -> Option<Vec<char>>`,
  `Network::reconnect_network(path, remote: &str, interactive: bool)`. A `DriveLetter` type, a `UncPath { server,
  share, rest }` value, `Interaction::{MayAsk, Silent}`.
- **P7 (S, O) – `Location::remote: Option<String>` has three meanings.** The source of a network mount
  (`server:/export`, `\\server\share`), a GVFS address assembled as text (`format!("{}://{}", scheme, host)` in
  `linux::locations::gvfs_location`), and the account of a cloud folder put there "for its tooltip"
  (`common::cloud_clients::location`). Next to it `device: Option<String>`, `path: PathBuf`. Typed fields
  (`network: Option<NetworkSource>`, `device: Option<DevicePath>`, the account on the `CloudId`), `path: LocalPath`.
- **P8 (S) – English display text that bypasses the message ids.** Linux `locations::parse_mountinfo` names the root
  `"File System"`, `gvfs_location` writes `"{share} on {server}"`; Windows `drives::local_drive` `"USB Drive"`,
  `"DVD Drive"`, `"Local Disk"`, `locations::user_folders` fallbacks `"Desktop"` … (`""` = take the file name),
  `cloud_folders` `"OneDrive - Personal"`, `sync_roots::google_drive` `"Google Drive ({letter}:)"`,
  `folder_programs::KNOWN` `"File Explorer"`, `"Command Prompt"`, `pty::shells` `"Command Prompt"`, `"Windows
  PowerShell"`; error texts in `linux::local_socket` ("the socket belongs to another user", "not a socket name", "…
  is not a folder of this user alone"), `windows::local_socket` ("the pipe belongs to another user"),
  `instance`/`peers` ("message too large"), Linux `shell::open` ("{} does not exist"). Either message ids or a typed
  name the UI words (`DriveName::{Label(String), Unlabeled(DriveKind)}`); errors typed (P9).
- **P9 (S) – failures and details handed over as finished text or message ids.** `common::failure::on_failure(Fn(String))`
  and `report(String)`: failures noticed later (opening failed, a drag or the system menu failed, dropped or
  pasted virtual files not written) reach the app as sentences; `linux::shell::open_failure -> Option<String>`;
  `linux::unsupported(id: &'static str)` and about 40 `io::Error::new(kind, t(…))` (C48).
  `FileDetails::version: Vec<(&'static str, String)>` (label message id, value), `AccessEntry { rights: &'static str
  /* message id from rights_name(mask) */, allow: bool }`, `FileDetails::{owner, group, mode}` (R6). A
  `PlatformFailure` enum (`OpenFailed { path, why: OpenFailure::{NoSuchFile, NoApplication, Exit(i32)} }`,
  `DragFailed(…)`, `SystemMenuFailed(…)`, `VirtualFilesNotWritten(Vec<(PathBuf, io::Error)>)`), `VersionField` and
  `AccessRights` enums, `Ace::{Allow, Deny}`.
- **P10 (S, K) – MIME types and `Exec` lines as text (Linux).** `mime::MimeDb` takes and returns `&str` types
  (`DIRECTORY`, `UNKNOWN`, `"inode/fifo"`, `parents(&str)` with `starts_with("text/")`, `icon_names` built with
  `replace('/', "-")`), `by_ext: HashMap<String, (u32, String)>`, `patterns: Vec<(u32, String, String, bool)>`;
  `desktop_entry::list_entries(text, group: &str, mime: &str)` with the group headers as strings. `AppInfo { id:
  String, exec: String }`: the `Exec` value is split (`split_marked`) and its field codes are matched character by
  character on every launch (`desktop_entry::command_line`), the same for thumbnailers (`thumbnailers::by_mime:
  HashMap<String, String>` and `expand`), and `folder_programs::arguments` re-encodes `%f %F %u %U` into filemar's
  own `{path}` text template, quoted and joined, which core splits again (C9). `MimeType` (interned newtype with
  `media()`, `is_text()`), `Glob { weight, mime, pattern, case }`, `ExecLine(Vec<ExecArg>)` with
  `FieldCode::{File, Files, Url, Urls, Icon, Name, Percent}` parsed when the entry is read, `DesktopId`.
- **P11 (S) – XDG user folders keyed by text.** `linux::locations::parse_user_dirs -> Vec<(String, PathBuf)>`,
  matched with `"DESKTOP"`, `"DOWNLOAD"`, … in `user_folders` and again, with other names, in
  `shell_folders::shell_folder`. `enum XdgUserDir { Desktop, Download, Documents, Pictures, Music, Videos,
  Templates, PublicShare }` with its key, its `LocationKind` and the Explorer names that map to it.
- **P12 (O) – the same knowledge twice.** The shell family by program name in core `launch::shell::family_of` and in
  `linux::pty::shells` (the copy without PowerShell); the Windows command-line quoting in core
  `command_line::program_arg` and `windows::pty::push_arg`; the thumbnail size folders in `linux::thumbnails::SIZES`
  and `thumbnailers::cache_folder`; the UI language from the environment in `linux::fonts::ui_language` (reads
  `LANGUAGE`) and `xdg::languages` (does not); This PC's CLSID in core `launch::resolve` and
  `windows::default_fm::CLASSES`; the command-line switches split between core (`--new-window`, `--from-pid`) and
  `areas::system` (`--autostart`, `--wait-instance`) (C14); `types::FolderProgram` and core `FolderApp` are the same
  three strings (C11). One owner each.
- **P13 (M) – `TrashBin::trash_room -> Option<u64>` with `u64::MAX` = "no limit known".** Both adapters return
  `Some(u64::MAX)` for the home trash or unreadable settings. `enum TrashRoom { None, Unlimited, Limited(u64) }`.
- **P14 (G, M) – trash items.** `TrashEntry { id: OsString, deleted: i64, size: u64 /* 0 for folders */, is_dir:
  bool, original: PathBuf }`; `trash_restore_each(ids, each: FnMut(usize, TrashRestored) -> bool)`,
  `trash_purge_each(ids: Option<&[OsString]> /* None = all */, …)`; a failed listing reports
  `OpError::new(PathBuf::new(), text)` for every id (C6). `TrashId`, `Timestamp`, an item kind with the size only for
  files, `Purge::{All, Items(&[TrashId])}`, `ControlFlow` instead of the bool.
- **P15 (G, M) – tray menu as pairs.** `TraySpec::menu: Vec<(u32, String)>` with an empty label = separator (checked in
  both adapters), `TrayEvent::Menu(u32)`. `enum TrayItem { Entry { id, label }, Separator }` with a typed command id.
- **P16 (G) – small anonymous carriers at the ports.** `ClipboardFiles { cut: bool }` and
  `Clipboard::set_clipboard_files(paths, cut: bool)` → `ClipboardIntent::{Copy, Cut}`;
  `NativeMenu::show_native_menu(at: (i32, i32))` → a screen point; `WindowChrome::set_window_border_color(rgb:
  Option<[u8; 3]>)` and `AccentColors { light: [u8; 3], dark }` → core's `Rgb`; `WindowChrome::{toggle_maximized,
  begin_window_drag} -> bool` where `false` means "the toolkit must do it" → `Handled::{Done, LeftToToolkit}`;
  `System::ui_language() -> String` with `""` = unknown → `Option<Locale>`; `Volume::device: String` and
  `Volumes::mount(device: &str)` → `DevicePath`; process ids as bare `u32` in `instance`, `peers`, `temp_dir`,
  `update::Leftovers` → `Pid`.
- **P17 (S) – ids made by hand in the adapters.** `CloudId::new("syncroot", &id)`, `CloudId::new("googledrive",
  …)`, `CloudId::new("onedrive", &account)`, `CloudId::new("onedrive", "")` (C16); shell ids `"pwsh"`,
  `"powershell"`, `"cmd"`, `"git-bash"`, `"wsl"`, and the program file name on Linux (C13);
  `common::cloud_clients::sources() -> Vec<(PathBuf, Option<CloudProvider>)>` where `None` means "Dropbox's
  `info.json`" → `ClientConfig::{Qt(CloudProvider), DropboxInfo}` with its parser.
- **P18 (K) – "no release yet" carried as an `io::ErrorKind`.** Linux `update::copy_output` finds a 404 by
  `text.contains(" 404")` in curl's stderr, Windows by the status code; both return `io::ErrorKind::NotFound`, which
  the update check reads as "nothing published". `enum DownloadError { NotFound, Http(u16), Tool(String),
  Io(io::Error), Cancelled }`.
- **P19 (M) – `windows::preview_host::{pack, unpack_state}`.** A hand-written `1 => Loading, 2 => Shown, …` table for
  `HostState` in an atomic (like F53). `#[repr(u8)]` and one `TryFrom<u8>`.

### filemar-ui-base

Read completely. Geometry, painting, palettes, metrics, animation and the worker lanes are in good shape; the
findings are where the layer touches the domain.

- **U1 (S, K) – window titles from path text.** `format::folder_title(path)` parses `PlaceKind::of(path,
  &place_rules())`; `format::place_title(path, kind)` reads tag and saved-search names back out of the path
  (`kind.name_in(path)`) and words a compare by its number. A `Place::title()` (F1) on the typed place.
- **U2 (M, G) – zero time and raw attribute bits in the formatters.** `format::date(unix_secs: i64, …)` prints
  nothing for `0`; `format::attributes(item)` tests `ATTR_READONLY … ATTR_REPARSE` from a `(bit, letter)` table
  (F11, F12). `date(Option<Timestamp>)` and `Attrs` queries.
- **U3 (S) – the language setting as text.** `format::apply_locale(settings, system_language: &str)` resolves
  `settings.appearance.language` (`""` = follow the OS) with the OS locale text (I1, C27, P16).
- **U4 (S) – `keys::BINDABLE: &[&str]`.** The keys a view may bind are GPUI key names as strings, next to the `Key`
  enum that already names them (`Key::name`). `&[Key]`.
- **U5 (S, G) – notices as text plus a bool.** `notice::post(text: String, error: bool)`, the channel carries
  `(String, bool)`, `notice::error(String)`, and the app's `show: fn(String, bool, &mut App) -> bool`. A `Notice {
  level: Level::{Info, Error}, text }`; sources that report a failure kind hand over the kind (P9, F45) and the text
  is made where it is shown.
- **U6 (S) – timing stretches matched by name.** `trace::begin(what)` / `trace::end(what)` pair up by comparing
  `&'static str` names across calls; `trace::load_report(what: &str /* "settings", "session", "tag index" */, …)`.
  Diagnostics only, but the begin/end pair is a small protocol keyed by text: a `Stretch` enum, and a
  `StoredFile` enum shared with the store (C31).
- **U7 (G) – colors converted by hand.** `theme::rgb(core Rgb)` and `theme::load_system_accent` (from `[u8; 3]`)
  each assemble the `0xRRGGBB` integer themselves; `Palette::dark: bool`. One `From<Rgb> for Rgba` (with P16's
  `Rgb` accent colors) and a `Brightness::{Light, Dark}`.
- **U8 (G) – durations in three units.** `theme::metrics` mixes `f32` seconds (`MOTION_*`, `MENU_HOVER_DELAY`,
  `LONG_PRESS`, `SHELF_FLIGHT`), an `f64` (`TYPE_AHEAD_RESET`) and `Duration` (`LOW_FRAME_RATE_INTERVAL`,
  `OPS_DONE_SHOWN`); `anim::duration(base: f32, …)`. One type (a `Seconds(f32)` newtype for the animation clock, or
  `Duration`).

### filemar-view

Read completely. The role traits, `ListCore`, the stamps (`IndexStamp`, `ItemRef`, `NamedRef`, `Built`), `Layout`
and the view parts are well typed; the findings are the text ids of the open plug-in set, paths and tuples at the
ports, and kind checks on the classic modes.

- **V1 (S, M) – a view's commands as a string plus a number.** `view_cmd::ViewCmd { id: &'static str, arg: u8 /* 0
  = none */ }`, compared by text (`ViewCmd::is`), `view_cmd::UNDO = ViewCmd::new("undo")` names the window's own
  command by text; `ViewCmdSpec::key: &'static str` (the keymap id), `ViewCmdSpec::submenu: Option<&'static str>`
  and `registry::ModeSpec::{label, submenu: Option<&'static str>, part: u8}` identify submenus by their message id
  and groups by a number. The set is open (views register), so a closed enum is wrong here, but each view can own a
  command enum and the registry carry `ViewCmd { view: ViewId, cmd: u16 }` made by that enum (`impl From<FsnCmd> for
  ViewCmd`), with the argument part of the variant; submenus a `ViewSubmenu` enum (or an id newtype) and parts an
  ordered enum.
- **V2 (S) – `ViewId(pub &'static str)` and `view_sections::Section::new("…")`.** The same view name text is the
  address of worker messages, the key of the settings and look sections (C32) and the stable id in the registry.
  One `ViewId` type used by all three.
- **V3 (G) – paths and path/bool pairs at the view ports.** `view_roles::DragOver { target: Option<PathBuf> }`,
  `ListChange::{Leaving(&Path), FoldersChanged(&[PathBuf])}`, `ItemTargets::picked -> Vec<(PathBuf, bool)>`,
  `item_targets::Target { path: PathBuf, folder: bool }` with `Targets::of(Vec<(PathBuf, bool)>)` /
  `into_pairs`, `deep::DeepSelection::items -> Vec<(PathBuf, bool)>`, `ViewCx::item_path -> PathBuf`,
  `view_cx::ListRequest::Navigate { path: PathBuf, reselect: Option<Vec<String>> }`, `ViewEvent::{OpenInNewTab,
  Opened, Transfer, Trash}` with `PathBuf`s, `view_parts::Found::Place(PathBuf)`. `Place` for folders shown or
  navigated to, an `Item { path: ItemPath, kind: ItemKind }` (C4), names as `FileName`/`OsString`.
- **V4 (S, K) – the view host offers path-text parsing.** `ViewHost::place_kind(path: &Path) -> PlaceKind`,
  `ViewHost::local_path(&Path) -> Option<LocalPath>`, `ViewHost::is_archive_name(&str)`;
  `view_parts::finder::place_name` checks `Place::is_this_pc_path(path)`; `ViewHost::tags_under -> Vec<(PathBuf,
  String)>` (C43); `node_tags::NodeTags = Vec<(u32, Box<str>)>` (F58 node id, C43 value). With F1 the host hands out
  typed places and `ItemTags`.
- **V5 (G) – rows as bare `usize`.** Shown positions are `usize` everywhere (`Layout::{item_rect, hit, visible, step}`,
  `Viewport::{grid_row_at, grid_hit, drop_row}`, `PointerState::{hovered, pressed}`, `ViewQueries::row_at ->
  Option<usize>`, `ItemState::of(…, row: usize)`), next to `ItemIx` item indices and `u32` group starts
  (`Layout::Details { groups: Arc<[u32]> }`, `rows::Groups::starts: &[u32]`). A `Row` newtype keeps the two index
  spaces apart (`shown.view()[row]` is the one conversion).
- **V6 (O, G) – the list's kind as seven bools.** `rows::widths::Shown { cloud, search, full_text, compare, trash,
  tagged, checksums }` (`full_text` only with `search`, `checksums` only with `compare`), `rows::Header::trash: bool`,
  `RowsStyle::cloud`. A `ListKind::{Folder, Search { full_text }, Trash, Tagged, Compare { checksums }}` (with the
  cloud column as the folder's own fact), from which the columns follow by `match`.
- **V7 (O, G) – the column header's gesture as three options of tuples.** `rows::Header { cols: Vec<(Column, f32,
  f32)>, press: Option<(Column, f32, f32)>, drag: Option<(Column, f32)>, resize: Option<(Column, f32)>, start, live:
  Vec<(Column, f32)> }`; at most one of `press`/`drag`/`resize` is set. `HeaderGesture::{Idle, Pressed { column, x,
  grab }, Moving { column, grab }, Resizing { column, x, start, live }}` and a `ShownColumn { column, x, width }`;
  `HeaderUse::SaveWidths(Vec<(Column, f32)>)` → `Vec<ColumnWidth>`. `Header::press(p, clicks: usize)` reads `2` as
  a double click.
- **V8 (K) – the classic modes matched as string constants.** `rows::grid::paint` matches `ModeId::LIST |
  ModeId::DETAILS`, `ModeId::TILES`, `_` (the icon modes), `Viewport::grid_origin(mode)` special-cases
  `ModeId::DETAILS` (C24). With `ClassicMode` the match is exhaustive.
- **V9 (G) – scroll axis as a bool.** `scroll::ScrollState { drag: Option<(bool /* vertical */, f32, f32)>, bars:
  [Option<Rect>; 2] }` indexed by `!vertical as usize`, `for vertical in [true, false]`, `set_axis(vertical: bool,
  …)`. An `Axis::{Vertical, Horizontal}` with the two bars as fields (or `Axis`-indexed) and a `ThumbDrag` struct.
- **V10 (G) – nested options for three outcomes.** `ViewRename::rename_rect -> Option<Option<Rect>>` ("`None`: the
  rows decide, `Some(None)`: not shown") and `view_parts::Finder::hit -> Option<Option<Found>>`. Enums
  (`RenameAt::{Rows, At(Rect), Hidden}`, `FinderHit::{NoRow, Gone, Found(Found)}`).
- **V11 (O) – the framework calls the platform directly.** `paint::icon` asks
  `filemar_platform::current().icons().needs_item_icon(ext, it.attrs)` with the raw attribute bits (F11), although
  every other app service reaches the views through the `ViewHost` / `ItemIcons` ports. A method on `ItemIcons`.
- **V12 (M, G) – sentinels in the core and the icon keys.** `core::BuiltStamp::hits: u32` (`u32::MAX` = no running
  search), `IconGeneration::NONE { id: 0, load: u64::MAX }` and `Content::icon_id() -> u64` (`0` = none),
  `ItemIcons::new_folder(old: u64)` (`0` = none); `icon::ItemAt::nowhere()` is `In(Path::new(""), OsStr::new(""))`
  and `ItemAt::Below(root, dir: &str, name)` / `LocalItem::Below` take `dir == ""` as "the root itself";
  `ItemIcons::thumbnail(…, stamp: (i64, u64), …)` (F31); `deep::DeepSelection::remove_paths` deselects with a
  placeholder `DeepItem { dir: false, size: 0 }`. `Option`s, a `FileStamp`, and `Option<&str>` / a `RelPath` for the
  search hit's folder.
- **V13 (G) – small tuples and bools.** `view_roles::ViewTip::id: (&'static str, usize)` (a view-chosen text plus
  number) → a `TipId` per view; `ViewQueries::origin -> (f32, f32)` and `view_parts::body_origin` → `V2`;
  `ViewCommands::{zoom, can_zoom}(larger: bool)` (C29); `item_targets::ItemOp::Delete { permanent: bool }` →
  `DeleteMode::{Trash, Permanent}`; `scan_job::Source::of(local: bool, …)` chooses the variant from a bool;
  `ScanJob::start -> (u64, Control)` and `run: u64` → a `RunId`; `Finder::paint(…, (text, dim): (Rgba, Rgba),
  (type_to_filter, no_matches): (&str, &str)) -> Vec<(Rect, usize)>`; `ViewSlots::left: u64` (one bit per registry
  position, silently limited to 64 views); `class_color::class_color(…, dark: bool)` (U7);
  `view_cx::ViewEvent::Transfer { kind: OpKind, … }` accepts `Delete`/`Trash`, which a transfer cannot be (F44).
- **V14 (M) – raw values in painting.** `paint::cloud_status` tests `item.attrs & ATTR_PINNED` (F11);
  `paint::icon` converts a folder color with `u32::from_be_bytes([0, c.0, c.1, c.2])` (U7); `art::ACCENT_KEY =
  0xFF00FF01` is a magic pixel replaced by the accent while drawing; `art::class_index(FileClass) -> usize` keeps the
  art table order outside `FileClass`.

### filemar-view-library

- **LB1 (M, K) – shelf 0 is the folder's own shelf.** `Spot` carries a shelf number where `0` means "the folder's
  own items" and every other number a subfolder's shelf; `Plate(0)` checks are scattered through picking, painting
  and drops. → `Shelf::{Own, Sub(SubShelf)}`.
- **LB2 (S) – the view message's error is text.** `LibraryMsg` carries a `String` error (F45). → the typed `OpError`.
- **LB3 (S, K) – the kind of a book taken from the name text.** `Volume::of` takes the extension from the name text,
  `is_ebook` compares it against a list of strings, and painting splits stem and extension again. → a `FileClass` /
  `BookKind` decided once where the item enters the view, and a `NameParts { stem, ext }` kept with it.
- **LB4 (G) – tuples instead of named types.** `ShelvedKey = (ViewStamp, bool)`, the rows key, `boards: Vec<(u32,
  f32)>`, the `Picks` anchor `(Spot, PathBuf)`, `Press::single`, `Piece::thumb`, `path() -> (PathBuf, bool)`, and
  `Spot::key`, which packs shelf and index into one integer for tooltip and drop ids. → small structs and a `SpotId`.
- **LB5 (O) – platform globals called directly.** `path_case` and `dir_reader` are taken from
  `filemar_platform::current()` inside the view instead of through the `ViewHost` port (V11).
- **LB6 (M) – sentinels.** `modified != 0` means "date known" (F12); `colors_version = u64::MAX` means "never
  built". → `Option<Timestamp>`, `Option<u64>` / `Built`.

### filemar-view-calendar

- **CA1 (S) – `Day = i32` is an alias, not a newtype.** Any `i32` passes as a day; `today` falls back to
  `Day::MAX`. → `struct Day(i32)` with its arithmetic, and `Option<Day>` for an unknown today.
- **CA2 (G) – tuples everywhere.** `day_cell -> (i32, u32, u32)`, `year_span` / `month_span -> (Day, Day)`,
  `DayCounts::sum -> (u64, u64)`, `HashMap<Day, (u32, u64)>`, `Days` range `Option<(Day, Day)>`, and `RangeKey =
  (u64, DateKind, (Day, Day))` compared by `.1` and `.2`. → `DayRange`, `DayTotals { files, bytes }`, `CellPos`,
  a `RangeKey` struct.
- **CA3 (M, G) – index tables with sentinels.** Files and folders are bare `u32` table indices with folder `0` =
  root; `dates: [i64; 3]` is indexed by `DateKind as usize`, and date `0` means unknown (then replaced by the
  modified date); the patch uses `GONE = u32::MAX`. → `FileId` / `FolderId` newtypes with `FolderId::ROOT`, a
  `Dates` struct with one `Option<Timestamp>` per `DateKind` and a method per kind, `Option` instead of `GONE`.
- **CA4 (M) – raw attribute bits in scan and patch.** `patch_root` items are `(&OsStr, u64, u32 attrs, [i64; 3])`
  and the scan tests raw `ATTR_*` bits (F11). → `Attrs` / `ItemKind` and the `Dates` struct.
- **CA5 (S) – command keys mimic Debug text.** `COMMANDS` keys such as `"CalendarDate(Modified)"` copy the `Debug`
  form of an enum, and `DATE.with(index)` passes an index into `DateKind::ALL` (C25). → a `CommandId` per
  command with a typed argument `DateKind`.
- **CA6 (G, M) – packed tip keys and level 0.** The tooltip key packs values with `1 << 40`; the heat level is a
  `u8` where `0` = no files. → a `TipId` enum and `Option<HeatLevel>`.
- **CA7 (O) – dead and duplicated behaviour.** `picked_paths` always returns `false`; `FileClass::of_name` takes the
  class from the name text (LB3); `filemar_platform::current().dir_reader` is called directly (LB5).

### filemar-view-space

- **SP1 (M) – node `NONE = u32::MAX` means "the tail", node `0` the root.** The flat tree maps node `k` to
  `flat[k - 1]` by arithmetic. → `enum Cell { Node(NodeId), Tail { parent: NodeId, … } }` and `NodeId::ROOT` (F58).
- **SP2 (O) – one `Hit` struct for three layouts.** `Hit { node, parent, level, opened, tail, arc }`: `opened` is
  only meaningful for the treemap, `arc` only for the sunburst, `tail` is `0` unless the hit is a tail, `level 0` in
  the side list is the head; `Bar` uses `NONE` the same way. → one hit type per layout (`TreemapHit`, `SunHit`,
  `IcicleHit`) or an enum with those variants.
- **SP3 (K) – mode checks against constants.** Painting and input match `ICICLE` / `TREEMAP` / `SUNBURST` with a `_`
  fallback (C24), so a new layout is silently handled as the fallback. → a `SpaceLayout` enum with the layout
  behaviour on it, matched exhaustively.
- **SP4 (G) – tuples and arrays for geometry and keys.** `Hover<u32, (u32, u32, u32)>`, the tip key `1 << 32 |
  parent`, the framing window `(f64, f64)`, `current -> ((f64, f64), f32, bool)`, `glide_to(from: ((f64, f64),
  f32))`, `polar -> (f32, f32)`, `paint_sun_row((row, share): (Rect, Option<f32>))`, `usage::Rect = [f32; 4]`
  (F62), the keys `(u64, u64)`, `(u64, u32, u32, u32)` and `(u64, u32, ViewStamp)`, and `new_tree(Option<(IndexStamp,
  Vec<ItemIx>)>)`. → `Window { start, end }`, `Frame`, `Polar { angle, radius }`, `geom::Rect`, key structs.
- **SP5 (M) – `Zoom { inward: bool, from: Rect }`.** `from` is a default value when zooming out. → `enum Zoom {
  In { from: Rect }, Out }`.
- **SP6 (M, K) – raw attributes and text classes.** `flat` items are `(OsString, u64, bool)`, `patch_level` items
  `(&OsStr, u64, u32 attrs)` with raw `ATTR` tests (F11); `FileClass::of_name` (LB3); direct `dir_reader` (LB5).

### filemar-view-metro

- **MT1 (S, M) – station ids and tree nodes are both bare `u32`.** `Station::{node, parent, first, main}`,
  `Plan::here` (a station) next to `PlanKey.2` (a node), `Picks<u32>` (cursor = node), `Hover<u32>` (station) and
  its tip (node), `Camera::shown_here`, `counts: HitMap<(Rect, u32)>` all mix the two index spaces. `NONE` marks the
  top's parent, "no children" in `main`, and a node gone after a remap (then filtered with `!= NONE`); node `0` is
  the top, and `node_path` loops `while n != 0 && n != NONE`. → `StationId` and `NodeId` newtypes, `Option` for
  parent, main child and remap results (F58).
- **MT2 (M, K) – `NO_LINE = u32::MAX` and "is top" twice.** The top and its "+n" station have line `NO_LINE`;
  `MetroColors::line` checks it and maps index `INK_LINE = 2` to the ink. `StationKind::{Top, Stop}` exists, but
  `layout` and `pack` test `parent == NONE` instead, and `stations` derives `top: bool` from the kind and then
  branches on it for radius, opacity, ring, label size, name and label place. → `Option<LineId>` with a
  `LineColor` enum, and the per-kind behaviour as methods on `StationKind`.
- **MT3 (G) – tuple keys and coordinates.** `PlanKey = (u64, Orientation, Option<u32>, u64)` compared field by field
  in `build`; `Map::breadth`, contours and `Travel::spot` are `(f32, f32)` lo/hi or `(d, b)` pairs, `ranges`
  `(u32, u32)`; `Glide` keeps parallel `from: Vec<(f32, f32)>` and `grows: Vec<bool>`; `Waypoint::Gone(f32, f32)`;
  `Glide::between(here: (Option<u32>, Option<u32>))`; `paint_map((whole, area))`, `Board::paint((frame, tip))`,
  `paint_rows((pointer, over))`, `paint_station(ring: (Rgba, f32))`, the label place `match (top, horizontal,
  side)`. → `PlanKey` struct, `MapPoint { d, b }`, `Span { lo, hi }`, a `StationStart { from, grows }`, `Move {
  from, to }`.
- **MT4 (G) – bool parameters choosing behaviour.** `StationItems::select(…, (s, toggle, add))` (→ the list's
  select gesture enum `Only / Toggle / Add`), `scan::fits_list(job, local, hidden, …)` and `start(local, hidden)`
  choose the `Source` variant from bools (V13), the `MATCH` command's `arg != 0` means "forward" (→ `Direction`),
  `Board::mouse_move -> Option<Option<RowsMove>>` and `release -> Option<bool>` (→ an outcome enum).
- **MT5 (S) – command and tip ids as text.** `ViewCmd::new("fsn_prune" | "fsn_unprune" | "fsn_match")` are shared
  with the FSN view only by equal strings; the keymap key `"MetroVertical"`; the tip id `("metro_tip", node)` (V13).
  → `CommandId` values declared once and imported, a `TipId`.
- **MT6 (M) – search marks as bit bytes.** `States`/`Search` keep `marks: Vec<u8>` with `MATCHES = 2` / `LEADS = 1`,
  `0` = faded and an empty vector = no search; the query is `Option<(&str, bool)>` with `prefix: bool`; the cache keys
  are three `Option<(u64, u64)>`, the cut key uses `0` for "no cut"; `colors` empty = no colors; `TagMask` `0` = no
  tags (C43). → `enum Mark { Out, Leads, Matches }`, `Option<SearchMarks>`, `enum Query { TypeAhead(..), Filter(..)
  }`, `Built` keys, `TagSet`.
- **MT7 (M) – raw node flags.** `tip_text`, `states::flag(tree, node, flag: u8)`, `paint` and `stations` test
  `Node::LINK / DENIED / FOREIGN / HIDDEN` as raw `u8` bits (F58). → a `NodeFlags` set type with named queries.
- **MT8 (M, O) – small sentinels and duplicated lookups.** `MetroPrefs::board_width` `0` = default and
  `Board::split` likewise (→ `Option<f32>`); `top_name` returns `""` when unknown and names fall back to `""`; the
  drive root is scanned under an empty `OsString` name; the tooltip separator `"  ·  "` is a literal; `scan` calls
  `filemar_platform::current().dir_reader()` directly (LB5); tags arrive as `(PathBuf, String)` (C43); `drop_target`
  returns a bare `Option<PathBuf>` for "a station" or "the tab's folder" (→ a `DropTarget` enum).

### filemar (the app)

Read module by module. Many app findings are consumers of the lower ones (paths as `PathBuf`, raw attributes,
times as `i64`); those are named only where the app adds its own parsing or sentinel on top.

#### Start, stores and commands (`main`, `app_state`, `persist`, `places`, `window_ref`, `commands`, `command_menu`)

- **A1 (S, K) – stored files named by text.** `persist::Saver::new(name: &str, …)` picks the error message with
  `match what.as_str() { "settings" => …, _ => … }`; `main` and `app_state::discovery` pass `"settings"`,
  `"session"`, `"machine cache"` to `trace::load_report`; `app_state::notices::Store::{Settings, Session, TagIndex}`
  is a third list of the same files. One `StoredFile::{Settings, Session, TagIndex, MachineCache}` enum (U6) with
  its file name, thread name and messages, used by the saver, the trace and the notice cards.
- **A2 (S, K) – the app's place table parses path text.** `places::Places { entries: Vec<(PathBuf, PlaceIcon)> }`,
  `Places::of(path: &Path)` runs `PlaceKind::of(path, …)` to find This PC and the trash, `Places::children(folder:
  &Path) -> Vec<(&OsStr, PlaceIcon)>` checks `is_this_pc()` and hands out a drive's *root path* as an item "name".
  With F1: `of(&Place)` matches `Place::ThisPc | Place::Trash` and looks up `Place::Folder(LocalPath)`; a
  `PlaceEntry { path: LocalPath, icon }`; This PC's children are a typed `ThisPcItem::Drive(LocalPath)`, not names.
- **A3 (G) – versions and cache keys as tuples.** `discovery::PlacesCache::built: Option<(bool, u64)>` (locations
  read, network version), `Discovery::places_for -> (Arc<Places>, u64)`; `lanes::WorkerLanes::{list: Lanes<(DriveKey,
  EntityId), _>, stat: Lanes<(DriveKey, PathBuf), _>}`, `StatTask::sends: Vec<(EntityId, StatSend)>`. A
  `Versioned<T> { value, version }` (or `PlacesVersion` newtype), `PlacesSource { locations_read, network }`, lane key
  structs (`ListLane { drive, list }`, `StatLane { drive, folder: LocalPath }`).
- **A4 (G) – mount points as a bare sorted `Vec<PathBuf>`.** `discovery::current_volumes -> Arc<Vec<PathBuf>>` is
  "mount points, longest first, so the first prefix match is the volume": an invariant kept by the caller's sort.
  A `MountPoints` type that sorts on construction and answers `volume_of(&LocalPath)` (shared with fs's `Volumes`).
- **A5 (S) – stored text written from paths.** `session_store::SessionStore::visited(folder: &Path)` writes
  `folder.to_string_lossy()` into `RecentFolders` (C1); `startup::pair_folders` filters `p.local.is_empty()` and
  makes `PathBuf::from(&p.local)` (C17). Gone with typed fields.
- **A6 (M) – empty font family = none.** `main::ui_font_family` filters `!f.family.is_empty()` twice and returns
  `Option<String>`; `Start::font: Option<String>`. `FontFace::family: Option<FontFamily>` (a newtype) decided where
  the font is read.
- **A7 (G) – `WindowRef::pid: Option<u32>`.** A bare process id (P16): `Pid`.
- **A8 (G) – commands with bool and index arguments.** `commands::Cmd::GoToDifference(bool)` (`true` = next),
  `CopyDifferences(bool)` (`true` = left to right), `Zoom(bool)` (`true` = larger), `SortDescending(bool)`;
  `ToggleTag(u8)` (a tag position 1–9), `SwitchTab(u8)` (1–8 a tab, 9 the last one). `Step::{Next, Previous}`,
  `Toward::{Right, Left}` (a `Half` enum, A20), `ZoomStep::{In, Out}` (C29), `Direction` (F20), a `TagSlot`
  (1..=9) newtype and `TabSlot::{Nth(1..=8), Last}`.
- **A9 (M) – `Cmd::FolderColor(u8)` with `NO_FOLDER_COLOR = u8::MAX`.** An index into `folder_colors::PALETTE` and
  a sentinel for "remove"; `Cmd::folder_color` looks the index up. `Cmd::FolderColor(Option<PaletteColor>)` (C45).
- **A10 (K, M) – the command table's positions decide behavior.** `Command { group: u8, part: u8, submenu:
  Option<&'static str> }`: groups and parts are numbers, a submenu is identified by its message id (V1);
  `Command::acts_on_items` decides by `match (self.menu, self.group) { (File, 1..=3) => id != RestartAsAdmin, (Edit,
  1..=5) => id != ClearShelf, … }`, so moving an entry to another group silently changes how its key is routed.
  An explicit column (`Scope::{Items, Window}`) on each entry, and a `Submenu` enum (or id newtype) with its label.
- **A11 (M) – `Command::get` answers a placeholder.** The static `MISSING` entry (`label: ""`, id `CommandPalette`)
  stands for "a parametrized id without an entry". With finite argument types (A8, A9, the views' typed commands
  V1) the table can be built per argument value and checked to be complete; `get` then needs no stand-in.
- **A12 (S) – the trash name compared as a message id.** `table::TRASH_NAME: OnceLock<&'static str>` holds the
  platform capability's message id and `Command::text` decides with `TRASH_NAME.get() == Some(&"common.recycle_bin")`.
  A `TrashName::{Trash, RecycleBin}` capability enum that knows its message ids.
- **A13 (S, M) – the keymap keeps the stored text.** `keymap::Table::{overrides: BTreeMap<String, String>}` is
  parsed again on every rebuild (`KeyboardShortcut::parse(text)`, `""` = no shortcut); `keymap::id(cmd) -> String` is
  the command's `Debug` text (C25, C26); `by_shortcut: HashMap<KeyboardShortcut, Vec<u16>>` holds table positions as
  `u16`. `BTreeMap<CommandId, Binding>` parsed once at the settings boundary, and a `CommandIx` newtype.
- **A14 (S, O) – keys the window keeps for itself, answered as text.** `keymap::fixed_use(shortcut, zoom_default:
  bool) -> Option<&'static str>` returns the translated reason, and its doc says "the window's `key_down` checks the
  same keys in the same order": the same rule twice. A `FixedKey::{MenuBar, ContextMenu, PaneSwitch, ZoomAlias}` enum
  with `of(shortcut)` used by both `key_down` and the shortcut settings, and the message on the variant.
- **A15 (M) – `Option<&Command>` with `None` = separator.** `command_menu::fold(cmds: &[Option<&Command>], …)`. A
  `MenuSlot::{Command(&Command), Separator}`.
- **A16 (S) – `Cmd::of_view` compares with the view text id `UNDO`.** `if cmd == UNDO { Cmd::Undo }` (V1): the
  window's own command reached through a view's string id. A typed `ViewCmd::Window(Cmd)`-like variant, or the
  views naming `Cmd::Undo` through their port.

#### The window's parts (`app`)

- **A17 (O, K) – two definitions of "acts on items".** `commands::table::Command::acts_on_items` decides by
  `(menu, group)` ranges (A10), `app::command_state::acts_on_items` is a second, hand-written list of item
  commands, and `command_state::listless_enabled` a third rule set again by `(c.menu, c.group)` ranges
  (`(Menu::View, 0 | 3 | 4) | (Menu::Go, 2) | (Menu::Favorites, _)`). One column on the command entry
  (`Scope::{Items, Folder, Window}`) that all three read.
- **A18 (G) – the status line message as `(String, bool)`.** `Transfers::show_message(text, error: bool)`,
  `Root::show_message`, `StatusMessage::shown: Option<(String, bool)>`, `WindowRequest::Message(String, bool)`,
  `FileList::show_message(text, bool)`, and the `(String, bool)` tuples built for them (`active_list::renamed`,
  `compare_files::replace_with_hard_links` passes `pairs.is_empty()` as the flag). One `Notice { level, text }`
  (U5) used by the status bar and the lists.
- **A19 (G) – tab ids as bare `u64` and tab positions as `usize`.** `compare::CompareSession::pair: Option<(u64,
  u64)>`, `shown_pair -> Option<(u64, u64)>`, `list_of(read, id: u64)`, `pane_of`, `address_go::typed_arrived(tab:
  u64, …)`, `Tabs::other_half() -> Option<usize>` indexing `strip().tabs()[other]`. A `TabId` newtype (the
  session's tab id) and a `SplitPair { left: TabId, right: TabId }`.
- **A20 (G, K) – the two halves of a split view as bools.** `CompareSession::copy_differences(to_right: bool)`,
  `follow(second: bool, …)`, `Cmd::CopyDifferences(bool)`, `focus_half`, `Cmd::GoToDifference(bool)`. A `Half::{Left,
  Right}` enum with `other()`, and `Sides<T>` (F35) for the pairs that follow (`(left, right)` lists, panes, folders).
- **A21 (G) – compare bookkeeping as tuples.** `compare::CompareKey = (u64, ListingStamp, ListingStamp,
  CompareOptions)` read as `key.3`, `key.1.index.load`; `compare_work::Job { folders: Option<(PathBuf, PathBuf)>,
  loads: (u64, u64) }`; `ContentCache { folders: (PathBuf, PathBuf), files: HashMap<String, (FileStamp, bool)>,
  trees: HashMap<String, (FolderStamp, bool)>, trees_for: Option<((u64, u64), CompareOptions)> }`;
  `compare_work::FolderStamp = [i64; 4]` (F35 again); `Progress::get -> Option<(usize, usize)>`,
  `show_progress(progress: Option<(usize, usize)>)`, `FileList::checksum_progress -> Option<(usize, usize)>`;
  `inside(changed, folders: (&Path, &Path))`. Structs (`CompareKey`, `Sides<T>`, `Progress { done, total }`), the
  verdict as `Verdict` (F37), the cache key as `RelPath`/`PathKey` instead of `String`.
- **A22 (O) – the app owns compare caching that belongs to the compare domain.** `compare_work::run` and
  `same_bytes` implement the "results kept per name with what they were read at" cache, the folder generation and
  the time stamps; `same_bytes -> Option<bool>` folds "unreadable" and "stopped" into `None`. The pair cache and its
  validity rules are compare logic (`filemar_fs::compare`), with a `ByteVerdict::{Same, Differs, Unreadable,
  Stopped}`; the app only starts it and shows the progress.
- **A23 (O, G) – compare bar as parallel arrays.** `compare_bar::BUTTONS: [(&str, Glyph, Cmd); 4]` with a separate
  `enabled: [bool; 4]`, and `if id == "compare_copy_right"` (a string compare) to put a divider in;
  `list::CompareShow { only: [bool; 4] }` indexed by the position `k` in `FILTER_MARKS`, `toggle(only, k)`;
  `mark_label` maps `CompareMark::Same` to the "different" count because `Same` never is a filter mark. A
  `BarButton { glyph, cmd, divider_before }` struct, a `FilterMark` enum (the marks that can be filtered) and a
  `FilterMarks` set over it.
- **A24 (K) – "default compare options" decided in the view.** `compare_bar::mode_chip` highlights with `options.mode
  != CompareMode::Fast || options.ignore_hour || options.subfolders`. `CompareOptions::is_default()`.
  `compare_result_bar::KEEP_RULES` repeats the order of the command table: `Keep::ALL`.
- **A25 (S, K) – the network row's verb through an `Option`.** `context_menu::network_entry` calls
  `NetworkMonitor::connect(path, Some(remote))` to reconnect and `connect(path, None)` to *disconnect*; the location
  is found by `l.path == *path` and its state by `kind == LocationKind::NetworkDrive { connected: false }`. A
  `NetworkAction::{Reconnect { remote }, Disconnect}` and a lookup by `LocalPath`.
- **A26 (S) – key names as GPUI text.** `context_menu::key_anchor` tests `k.key == "menu"` next to `Key::of(k) ==
  Some(Key::F10)`; `filter_field` and `find_box` write `format!("{}  Esc", t("find.clear"))` with a literal key name.
  A `Key::Menu` / `Key::Escape` and `keymap::key_label` (U4).
- **A27 (K) – menu parts selected by message id and number.** `context_menu::MenuBuilder::{submenu, submenu_of,
  view_entries}` identify submenus by their message id (`tr_mark!("cmd.select_duplicates")`, `c.submenu ==
  Some(tr_mark!("cmd.compare")) && c.part > 0`) and groups by `u8` (A10). With a `Submenu` enum and named parts
  the selection is typed.
- **A28 (M) – dialog answers as button positions.** `dialog::Ask::confirm(…, answer: Fn(&mut P, usize, …))` ("the
  last one = cancel"), `delete::confirm_then` checks `answer == 0`. A confirm dialog generic over its answer enum
  (`Confirm<A>` with `Delete | Cancel`, `ThrowAway | Cancel`), so a reordered button list cannot swap the meaning.
- **A29 (S) – settings sections named by message id.** `DialogHost::open_settings(page, section: Option<&'static
  str>)`, `prefs::TAGS_SECTION`, `prefs::SAVED_SEARCHES_SECTION`, `SettingsDialog::scroll_to_section(&str)`. A
  `SettingsSection` enum (it can carry its page, which makes the `(page, section)` pair one value).
- **A30 (G, K) – the pane row's kind from its optional fields.** `active_list::item_properties` decides "a volume"
  with `!row.sub && !kind_of(&row.path).is_remote() && (row.section == Section::Drives || row.state.network.is_some()
  || row.path.parent().is_none())`; `delete::delete` tests `r.tag.is_some() || r.saved_search`;
  `copy_item_paths` skips `row.action.is_some()` ("a row that mounts or connects something has no path yet"). The
  sidebar row needs a kind enum (`RowKind::{Folder, Volume, Network, Tag(TagId), SavedSearch(Id), Mount(…)}`, see
  the sidebar findings) from which these answers follow by `match`.
- **A31 (G) – Properties' "volumes" flag.** `ActiveList::open_properties(paths: Vec<PathBuf>, volumes: bool)`,
  `Properties::new(paths, volumes, …)`. `PropertiesOf::{Items(Vec<ItemPath>), Volumes(Vec<LocalPath>)}`.
- **A32 (G) – small behavior bools in the window's parts.** `ActiveList::favorite_selection(add: bool)`
  (`FavoriteChange`), `Transfers::paste_command(into_folder: bool)` (`PasteInto::{ShownFolder, SelectedFolder}`),
  `delete::delete(permanent: bool)` and `ItemOp::Delete { permanent }` (`DeleteMode`, V13), `FileList::create_new(bool)`
  (`NewItem::{Folder, TextDocument}`), `WindowRequest::CycleFocus(bool)` and `completion.step(bool)` (`Step`),
  `Transfers::transfer_paths_to(kind, paths, read_only: bool, target)` (the source's `Place` answers it),
  `compare_files::start_compare` passing `hidden: bool` (F21).
- **A33 (S) – selections and clipboard items by name text.** `address_go::Clip::Select(PathBuf, Vec<String>)`,
  `Workspace::select_names(Vec<String>)`, `address_go::select_in_folder` (`to_string_lossy` of each name),
  `compare::follow` comparing `to_string_lossy` names and `FileList::subfolder_named(&str, case)`. Names are
  `OsString` (`FileName`); lossy text loses non-Unicode names.
- **A34 (S, G) – typed addresses become a `PathBuf` before they are understood.** `address_go::address_submit` maps
  every typed line with `nav::expand(t, &folder) -> PathBuf` and probes it (`typed::probe`), `Target::Missing(String)`
  carries a finished message, `edit.more: Vec<String>`. The address bar is an input boundary: the parse there
  should produce `Place`s (F1, C7) and a typed `AddressProblem`, and `probe` answer per place.
- **A35 (G) – nested options and results for one outcome.** `clipboard::clipboard_read(files: Option<Result<Option<
  ClipboardFiles>, String>>, …)` (worker gone / failed as text / nothing / files), `dnd::drag_moved` matching
  `drag.prepared().map(|p| p.get())` as `None | Some(None) | Some(Some(Ok)) | Some(Some(Err))`. Outcome enums
  (`ClipRead::{Files, Empty, Failed(io::Error), Gone}`, `Prepared::{NotNeeded, Pending, Ready(paths),
  Failed(err)}`); errors stay typed until shown.
- **A36 (M) – a drag identified by its pointer address.** `Transfers::drag_out_tried: usize` holds `Arc::as_ptr(&drag)
  as usize` (`0` = none), compared by `drag_out_tried(key)`. A `DragId` handed out when a `Drag` is made, and
  `Option<DragId>`.
- **A37 (O) – undo entry facts taken apart in the app.** `file_ops::record_undo` walks `UndoEntry::Rename` /
  `Batch` to collect renamed paths, `file_ops::select_results` matches every variant to find created paths,
  `file_ops::favorites_follow` passes `favorites` and `hidden_favorites` separately into `navigation::follow_move`
  (C52), and `refresh_folders` / `reload_selecting` compare `case.path_key(a) == case.path_key(b)` by hand.
  `UndoEntry::{renamed_paths, created_paths}` belong to the entry, the favorites' follow to a `FavoriteList`
  (C52), and the path comparison is `PathCase::same_path` (or `PathKey`, F7).
- **A38 (G) – menu geometry and chip state as tuples.** `MenuRequest::Entries(entries, at, Option<(Pixels,
  Option<Pixels>)>)` (width, max height), `SearchUi::filter_open -> (Option<Entity<FileList>>, f32)`,
  `Picker::set_open(Some((index, folder)))`, `find_box::search_box` reading `(text, scope, recursive, running,
  saved)` and `chips::add_summary` matching `(saved, searching)`. `MenuSize { width, max_height }`, `OpenPicker {
  crumb, folder }`, and a `SearchState::{None, Running, Done, Saved}` on the list instead of separate bools.
- **A39 (S, K) – quick filter chips as `(value, message id)` tables.** `find::chips::{KINDS, SIZES, AGES}` pair each
  value with its label; the size chip sets `q.min_size = v` (a raw `u64`, `0` = any, F16); the type chip compares
  `q.extension.as_deref() == Some(ext.as_str())` and the tag chip `q.tag = Some(name)` (F15). The values as enums
  with `label()` (`SizeFilter::{Any, AtLeast(Bytes)}`), the type as `Extension`, the tag as `TagId`.
- **A40 (S) – the address picker selects the next crumb by its label text.** `address::show_picker` finds the
  entry to highlight with `label.as_ref() == n` where `n` is the next crumb's display label. Compare the folder
  names (`OsStr`) the entries were made from.
- **A41 (S) – custom commands by list position, drops by tag name.** `context_menu::custom_submenu` hands the
  position `i` to `item_actions::run_custom_command(i, …)` (a command removed meanwhile runs the next one);
  `DropHost::tag(paths, tag: &str, …)` and `tagging::tag_paths(paths, tag, true, …)` name the tag by text with a
  bool for on/off. A `CustomCommandId`, a `TagId` and `TagChange::{Add, Remove}` (C29).
- **A42 (S, K) – navigation takes a `PathBuf` and re-asks its kind.** `Workspace::go(path: PathBuf)` (the entry for
  every navigation: address bar, sidebar, palette, saved searches, shelf, compare result) runs
  `crate::archive::place(path.clone()).local_folder()` and `crate::archive::kind_of(&path).is_jobs()`;
  `Workspace::history_jump` and `leave_volume` ask `kind_of(&target).is_jobs()` again and build `Place::this_pc().
  into_path()` / `Place::jobs().into_path()`; `nav_bar::address_bar` chooses the icon by `kind.is_jobs()`,
  `kind.compare_job().is_some()`, `*kind == PlaceKind::Search`, else a path icon. With F1 the navigation API takes a
  `Place`, and the icon is `Place::icon()` (exhaustive).
- **A43 (G) – positional `Option`/`bool` arguments when opening tabs.** `Tabs::open(path, None, group, true)`,
  `tabs.open(path, None, None, false)`, `Workspace::search_in_new_tab(folder, scope, recursive: bool, query: &str)`,
  `sync::edit_pair(Some(&id), None, false, wcx)`. An `OpenTab { place, look: Option<Look>, group: Option<GroupId>,
  activation: Activation::{Front, Behind} }` and a `SearchRequest { scope, recursive, query }` value (scope and
  "recursive" may well be one `SearchScope` enum).
- **A44 (G) – history and hold direction as `bool` and `Option<bool>`.** `Workspace::history_jump(back: bool, …)`,
  `NavAction::HistoryJump(bool, usize)`, `Navigator::{hold_start, history_menu}(back: bool, …)`, `history_menu(…,
  held: bool, …)`, and `nav_bar` mapping `NavAction::Back => Some(true), Forward => Some(false), _ => None`. A
  `HistoryDirection::{Back, Forward}` (C29) and `Option<HistoryDirection>`.
- **A45 (S) – the frame keeps the window title as text and parses it back.** `Frame::title: String` holds `"{name} –
  filemar"`, and `sync_frame` compares by `strip_suffix(APP_NAME)` and `strip_suffix(" – ")`. Keep the shown name
  itself and format the title only when it is set.
- **A46 (G) – frame and hover state as nested options and tuples.** `Frame::border_sent: Option<Option<[u8; 3]>>`
  (U7, P16), `Frame::set_hover_target(Option<(WindowHandle<Root>, f32, usize)>)`, `WindowRequest::HoverTarget(…)`,
  `Root::tab_hover(Some((x, n)))`, `WinFacts::layout: (WindowGeometry, f32)`, `Overlay::ConfirmClose(Vec<u64>,
  Option<GroupId>)`. `BorderState::{Unsent, Sent(Option<Rgb>)}`, `TabDropHover { window, x, count }`, `TabId`
  (A19).
- **A47 (O) – `GroupCmd` and `TabCmd` repeat each other.** `group_host::apply_local` maps every `GroupCmd` variant to
  a `TabCmd` variant one to one (`Rename`, `Recolor`, `Reorder(g, up: bool)`, …). One group command enum used by the
  settings page and the tab bar (and `Step::{Up, Down}` for the bool).
- **A48 (S, G) – "Open with" and type icons keyed by extension text.** `ItemActions::open_with: HashMap<String,
  Vec<AppInfo>>` with `extension(path) -> String` (`""` = none); `shelf::fly::type_icon` builds `ext` the same way
  (`String::new()` for folders); `Icons::type_icon(ext: &str, dir: bool, px)` (P3). A `FileType::{Folder,
  File(Option<Extension>)}` made once from an item, used as the map key and the icon request.
- **A49 (S) – worker failures as finished text.** `item_actions::on_worker(work: FnOnce() -> Option<String>)`, every
  launch, open-with, native menu and shortcut error formatted with `tf!` on the worker; `clipboard::paste` maps the
  clipboard error with `e.to_string()`; `external::transfer_paths_to` and `ops_commands::copy_to_clipboard` turn
  `materialize` errors into text; `NetworkMonitor::take_message() -> Option<String>`; `Operations::take_refused ->
  Vec<String>`. A typed `ActionError { action, cause: io::Error }` (or the `PlatformFailure` of P9) carried to the
  status bar, worded there (U5, F45).
- **A50 (O) – platform knowledge in the app.** `item_actions::native_menu_for` matches
  `raw_window_handle::RawWindowHandle::Win32(handle)` to build a `ParentWindow` from the `hwnd`, and passes the point as
  `(i32, i32)`; `ParentWindow(0)` is passed in five places (P4). The conversion from a GPUI window to the platform's
  parent handle belongs to the platform crate (`NativeWindow` already exists: `ParentWindow::of(&NativeWindow)`).
- **A51 (S, M) – custom commands and folder programs as loose text.** `item_actions::run_custom` turns the targets
  into `Vec<(String, bool)>` and then `Vec<(&str, bool)>` and the folder into `to_string_lossy` text for
  `CustomCommand::launches`; `open_folder_with` does the same for `FolderApp::launch`; `Path::new(&launch.
  working_dir)` reads the working folder back from text (C9, C11, C12); `command.run_as_admin: bool` becomes
  `RunAs` at every use; `c.program.trim().is_empty()` decides "unusable command" in `context_menu`, `menu_extras` (twice)
  and `palette::custom_names`, `app.name.trim().is_empty()` falls back to the program text. Typed `ProgramCall` (C11),
  `run_as: RunAs` stored, and a command without a program rejected at input instead of filtered at every menu.
- **A52 (S) – the palette's entries as text.** `palette::Entry::{Tab { id: u64, path: String }, Folder { path:
  String, kind: &'static str /* message id: favorite or recent */ }, File { path: String }, Tag { name }, Search
  { name }, Custom { index } }`, `JumpSources { tabs: Vec<(u64, String, String)>, folders: Vec<(String, &'static
  str)>, custom: Vec<(usize, String)> }`, `PaletteAction::{Tab(u64), Folder(PathBuf::from(text)), Tag(String),
  Custom(usize)}`; `Entry::File` splits the path text at `/` or `\` by hand (C5); a saved search becomes
  `Place::saved_search(name).into_path()`. Typed entries (`TabId`, `Place`, `FolderSource::{Favorite, Recent}`,
  `TagId`, `SavedSearchId`, `CustomCommandId`) with the haystack text made from them.
- **A53 (O) – a third address parser.** `palette::CommandPalette::typed_path` expands `~` and decides "absolute" by
  itself, next to `nav::expand` (A34) and core's `address` cleaning. One address parser producing a `Place`.
- **A54 (S, K) – saved searches addressed by name.** `saved_searches::{shown_name -> Option<String>, edit_search(name:
  &str), delete_search(name: &str)}` (found by `x.name == name`), `go_menu` checks `shown == s.name`, `row_menu`
  uses `row.name`, `SavedSearchHost::edit(name: Option<String>)`, `Place::saved_search(&search.name)`, while
  `store_search` and `put_back` find them by `id`. Two identities for one thing; renaming a search changes the
  place's path. `SavedSearchId` everywhere, `Place::SavedSearch(SavedSearchId)` (F1, F54).
- **A55 (M, O) – a new saved search drafted with empty-string sentinels.** `saved_searches::draft` sets `id:
  String::new(), name: String::new()` for "new", `folder` from `to_string_lossy` with `""` as the home fallback, and
  converts the quick filter into criteria by hand (`MinSize::OneMb => SizeLimit { 1, Mb }`, `Age::ThisWeek =>
  Modified::Within { 7, Days }`, `quick.extension.unwrap_or_default()` as the extension text). A `SavedSearchDraft`
  without id (the id given when it is stored), and `From<MinSize>` / `From<Age>` on the fs types.
- **A56 (G) – dialog modes as bools.** `saved_searches::search_dialog(search, editing: bool, from_settings: bool)`,
  `store_search(search, editing: bool)`, `Frame::confirm_close(bool)`, `Transfers::undo_or_redo(redo: bool)`,
  `ShelfPart::{set_open, drag_moved}(bool)`, `set_pinned(bool)`, `MenuRequest::{Bar(Menu, bool), List(Point, bool)}`,
  `MenuEvent::Neighbor(bool)`, `menu_bar::bar_neighbor(menu, next: bool)`, `menu_extras::new_shell_submenu(as_tab:
  bool)`, `WindowRequest::Cycle(Cycle, bool)`, `ops_commands::copy_to_clipboard(cut: bool)`. Small enums
  (`DialogMode::{New, Edit}`, `ReturnTo::{Window, Settings}`, `UndoStep::{Undo, Redo}`, `Step`, `ShellTarget::{Pane,
  Tab}`, `ClipboardIntent`).
- **A57 (S, G) – server logins passed as `(String, String)`.** `ItemActions::connect_server(server: Option<(String,
  String)>)`, `connect_remembered(address: String, user: String)` which parses `ServerAddress::parse(&address)` at use
  and drops the error (`Some(Err(_))`), `ConnectEvent::Connected { remember: Option<(String, String)> }`,
  `navigation::act` finding the user with `s.address == address` and `unwrap_or_default()` (`""` = none),
  `ItemActions::server: String` (`""` = none). And `list_glue` answers `ListEvent::NeedsLogin(folder)` by turning the
  *folder path* into the address text (`folder.to_string_lossy()`, `Some((address, String::new()))`). A parsed
  `ServerAddress` with `Option<UserName>` (F4, C21) carried from the place that needs the login.
- **A58 (O) – the app decides what can be shelved.** `ShelfPart::enabled(AddToShelf)` tests `!kind.is_trash() &&
  !kind.is_this_pc() && !kind.in_archive()`. A capability on the place (`Place::items_shelvable()`, F1), like the other
  `takes_items` / `items_local` answers.
- **A59 (O) – `WinRead::tabs: Option<&Tabs>` with a panic for the workspace.** `None` means "the workspace's own
  call", and `tabs()` panics there ("the workspace reads its own tabs"). A read type without tabs for the workspace
  (or the workspace's accessor passing its tabs explicitly) makes the misuse a compile error.
- **A60 (G) – the preview target as `(PathBuf, bool)`.** `PreviewPart::set_target(Option<(PathBuf, bool)>)`,
  `FileList::current_item`, `PreviewPane::set_target`, `QuickLook::set_target`; `shelf::fly::Flight::item: (PathBuf,
  bool)`; `QuickLookEvent` turned into `open: bool` in `quick_look_event`. An `Item { path, kind }` (C4) and the
  event passed on as it is. `impl Root {}` in `app::preview` is empty.
- **A61 (S, K) – a tag row is "its color", the tag name comes from the path text.** `sidebar::Row::tag:
  Option<Rgb>` means "this row is a tag; here is its color" (`row.tag.is_some()` decides the kind, `.bg(rgb(c))` paints
  it), and `app::sidebar::side_row` gets the tag's name for the drop target with `kind.name_in(&row.path).filter(|_|
  kind == PlaceKind::Tag)`; `side_drag::reorder_index` finds a row's settings entry by `d.name == *row.name` (tags),
  `s.name == *row.name` (saved searches) and the favorite by the path text. The row needs its target as a type
  (`RowTarget::Tag(TagId)`, `RowTarget::SavedSearch(SavedSearchId)`, `RowTarget::Favorite(FavoriteId)`), see the
  sidebar findings.
- **A62 (G) – network state of a row as `Option<(bool, Option<String>)>`.** `row.state.network` is read as
  `Some((false, Some(remote)))` (remembered, disconnected), `Some((true, _))` (connected), and `is_some_and(|(connected,
  _)| !connected)` for the tooltip, in `side_row_menu::row_menu` and `app::sidebar::side_row`. A `NetworkState::{Connected,
  Disconnected { remote: Option<NetworkSource> }}` (P7).
- **A63 (S, M) – names checked with message ids as the problem.** `side_rename::SideRename::problem: Option<&'static
  str>` (translated text), `check_rename` builds it from `name_rules().problem(..).message()`, `tags::invalid_name(name)
  .or(taken.then_some(tr_mark!("tags.name_taken")))` and `saved_name_taken`; `side_rename::Target::{Item(PathBuf),
  Tag(String /* name */), Search(String /* id */)}` names tags by text and searches by id text. A `NameProblem` enum
  (`Invalid(NameRuleProblem)`, `TagName(TagNameError)`, `Taken`) worded where it is shown, and `TagId` /
  `SavedSearchId` (C18, A54).
- **A64 (G, M) – a bool passed as a position because a `fn` pointer only takes `usize`.** `terminal_actions::area_menu`
  passes the shells' place as `usize::from(below)` and reads it back with `i == 1` ("`run` takes plain functions: the
  place travels as the index (1 = below)"). A closure or an op enum (`ShellMenuOp::{Restart(ShellIx), Place(Placement),
  …}`) instead of `fn(&mut Shells, usize, …)`; `AreaAction::{Activate, Close}(usize)` a `ShellIx` newtype,
  `AreaAction::Below(bool)` the `TerminalPlacement` of C29.
- **A65 (S) – shells by id text.** `Shells::open_shell(shell: Option<&str>, as_tab: bool)` with
  `shell.unwrap_or(&default)` (`default` may be `""`), `AreaAction::New(Option<String>)`, `menu_extras` comparing
  `s.id == d` and setting `default_shell = id.clone()`. `ShellId` and `Option<ShellId>` (C13).
- **A66 (K) – special buttons inside a generic toolbar table.** `toolbar::TOGGLES: &[Option<(&str, Glyph, Cmd,
  &str)>]` (`None` = divider) and the loop inserts the folder-view button `if cmd == Cmd::ToggleFavorite` and gives
  the shell button its own click `if cmd == Cmd::ToggleShell`; drop-downs are identified by their element id text
  (`ToolMenu::open: Option<(&'static str, …)>`, `MenuRequest::Tool(&'static str, DropDown)`); `custom_buttons ->
  Vec<(usize, String, String, bool)>`. A `ToolbarItem::{Toggle { glyph, cmd, tip }, Divider, FolderView, Shell}` enum,
  a `ToolButton` enum for the drop-downs, and a named `CustomButton`.
- **A67 (M) – the same red twice.** `title_bar::caption_button` and `side_marks::unreachable` each write
  `gpui::rgb(0xC42B1C)`. A palette entry (`Palette::danger`) instead of a literal per use.
- **A68 (O, K) – undo entry wording and path facts in the app.** `undo::{undo_what, redo_what}` match every
  `UndoEntry` variant to pick a message, `undo::moved_back` walks `Rename` / `Move` / `Batch` again (third copy, A37),
  and failed items are found by comparing `OpError::path` (F45). `UndoEntry::kind() -> UndoKind` (with
  `UndoKind::inverse()`), `UndoEntry::moved_back(&errors)` on the entry (core), the wording on `UndoKind` in the app.
- **A69 (O) – enums copied one to one.** `update_host::SharedUpdates::state` maps every `update::Phase` variant to an
  `UpdatePhase` variant of the same shape (A47 likewise for `GroupCmd`/`TabCmd`); `UpdateState::checked_at:
  Option<String>` is a time as text and `Phase::Failed { message: String }` an error as text. One phase type shared
  by the updater and the settings page, a `Timestamp` and a typed update error.
- **A70 (K, M) – volume rules in the app.** `volumes::volume_entries` decides "can be unmounted" with `path !=
  Path::new("/")` (the Linux root as a literal in the app) and "ejectable" with `matches!(loc.kind,
  RemovableDrive | OpticalDrive)`; `VolumeOp::Mount(String)` names the device as text; `volume_done` takes
  `io::Result<Option<PathBuf>>` and has an arm for `(Mount, Ok(None))` that cannot happen. `LocationKind::ejectable()`
  and a platform answer `Volumes::can_unmount(&LocalPath)`, `DevicePath` (P16), and one result type per operation
  (`Mounted(LocalPath)`, `Unmounted`).
- **A71 (M, O) – the window link's accessor lends a sentinel id.** `window_link::at` passes `static NO_ID: WindowId =
  WindowId::empty()` as the read's id ("it reads its own id"), `WindowLink::new` makes a new id when `id.is_empty()`
  (C34). Like A59: a read type without the borrowed field, and `Option<WindowId>` at the session boundary.
- **A72 (G) – positions as identity in dialog answers.** `tab_sessions::SessionAction::{Open(usize, OpenMode),
  Update(usize), Rename(usize, String), Delete(usize)}` address sessions by list position; `trash::confirm_purge(n:
  Option<usize>)` uses `None` for "empty the trash"; `JobSpec::Purge { ids: Option<…>, names }` (P14);
  `toggle_tag_at(n: u8)` indexes with `usize::from(n).wrapping_sub(1)`; `tags_menu` matches `selection_tag_counts()`
  by tag position. `SessionName`/id, `PurgeScope::{All, Selected(Vec<TrashId>)}`, `TagSlot` (A8).
- **A73 (S, G) – tagging works on the stored text.** `tagging::Tagged = (Vec<(PathBuf, Option<String>)>,
  Vec<(PathBuf, Option<String>)>, Vec<(PathBuf, String)>)`, `toggle_tag(name: &str)`, `set_tag(name, on: bool)`,
  `tag_paths(paths, name, on: bool)`, `rewrite_tag(old, new: Option<String> /* None = remove */)`, `delete_tag(name)`,
  `TagHost::{rename(old, new), delete(name)}`, the color looked up by name with `tags::gray()` as fallback in two
  places; the read-edit-write loop over a `TagStore` is written twice (`tag_paths`, `rewrite_tag`). `TagId`, `ItemTags`
  (C43), a `TagChange::{Add(TagId), Remove(TagId), Rename { from, to }}` applied by one core function, and a
  `TagWriteResult { changed: Vec<Changed { path, before, after }>, failed: Vec<(path, io::Error)> }`.
- **A74 (O) – tab views keep a copy of the saved searches to detect renames.** `tab_views::TabViews::searches_seen:
  (u64, Vec<(String, String)>)` (settings version with `u64::MAX` = never, `(id, name)` pairs) is compared every frame,
  and renamed searches move the tabs' paths from `Place::saved_search(old_name).into_path()` to the new name's. This
  whole mechanism exists because places name saved searches by name (A54); with `Place::SavedSearch(id)` it goes away.
- **A75 (G) – workspace lookups by `u64` and split halves by `Option<bool>`.** `Workspace::{half_of(id: u64) ->
  Option<bool>, activate_id(u64), pane_of(u64), list_of(u64), list_event(tab_id: u64, …), show_compare_result(id:
  u64)}` (the result tab found by `t.path() == Place::compare(id).into_path()`), `close_now(ids: &[u64], …)`,
  `TabMoves::{detach_tabs, give_tabs_to, move_to_new_window}(ids: Vec<u64>)`, `park_shells(ids: Option<&[u64]>)` (`None`
  = all), `tab_hover(Option<(f32, usize)>)`, `screen_xy -> (f32, f32)`; `split::SplitUi::{edge: Option<bool>,
  edge_at -> Option<bool>, drag: Option<(f32, f32)>}`, `tab_bar` hover keys (`hover(key: u64)` for "a tab's id, a
  chip's or split handle's key" — three id spaces in one number). `TabId` (A19), `Half` (A20), `BarItemKey::{Tab(TabId),
  Chip(GroupId), Pair(TabId)}`, `TabScope::{All, Only(Vec<TabId>)}`.
- **A76 (S) – a typed folder in "Copy to" / "Extract to" becomes a path by text expansion.** `transfer_to::OpsDialogs::
  accept` uses `nav::expand(&text, base)` with `base` falling back to an empty path (`unwrap_or_default()`), the field
  starts with `unwrap_or_default()` too, and `render` maps `OpKind::Move => move, _ => copy` (a delete kind would show
  as copy). The address parser of A53 producing a `Place`, `Option` instead of the empty path, and the dialog's own
  `TransferMode::{Copy, Move}` (F47).

#### The file list (`list`)

The list's own structure is good: `Effects` is a typed bit set, `Lifecycle`/`Cleared` are proper events, the parts
(`Annotations`, `Browsing`, `Finding`, `Grouping`) own their state and answer for themselves. The findings are where
the list keeps the lower layers' carriers and where it re-derives the item's source by hand.

- **L1 (K, O) – where an item lies is chosen by the same if-chain five times.** `list_info::ListInfo::{item_path,
  item_folder, item_at, local_item}` and `row_facts::result_folder` each ask `trash_entry(i)` first, then
  `tagged_path(i)`, then `finding.results()`, then the shown folder; `VirtualItems::{trash_entry, tagged_path}` decide
  again by `kind().is_trash()` and `*kind == PlaceKind::Tag || kind.compare_job().is_some()`, and
  `VirtualItems` holds two parallel `ItemVec`s of which at most one is used. One `ItemSource` per list
  (`Folder(LocalPath | Place)`, `SearchHits { root, dirs }`, `Trash(ItemVec<TrashEntry>)`, `RealPaths(ItemVec<LocalPath>)`)
  with `path(i)`, `folder(i)`, `at(i)`, `local(i)`, `folder_label(i)` per variant.
- **L2 (S, K) – the place is parsed from path text at every navigation.** `FileList::{navigate, show_folder}(folder:
  PathBuf)` call `crate::archive::place(folder)`; `run_search` does it again for the folder it just left,
  `sync_saved_search` builds `crate::archive::place(Place::saved_search(&now.name).into_path())` (place → text →
  place); `run_saved` makes the root from `PathBuf::from(&saved.folder)`; the loader re-parses with
  `looks_archived(place.path())` / `place.reparse(&LearnedFolders)` on its worker and `receive_listing` with
  `reparse_folder`; `prefetch::worth_reading` runs `PlaceKind::of(folder, …)`; `CoreStash::folder: PathBuf` and
  `ListEvent::{Navigated { from, to }, Shown}` carry paths that the tab parses once more. With F1 the list takes and
  emits `Place`; the "archive or real folder" learning (`LearnedFolders`) is part of building a `Place` at input, once.
- **L3 (M) – empty path and default place as "no folder".** `navigate` checks `from.as_os_str().is_empty()`, `stash`
  checks `self.core.folder().as_os_str().is_empty()`, `show_folder` sets `Place::default()` to mean "no folder" while
  a search is shown. `Option<Place>` on the core.
- **L4 (S) – read errors and messages as text.** `loader::Msg::Done(Result<(), String>)` with `describe(&io::Error)
  -> String` on the worker, `Browsing::{error: Option<String>, message: Option<(String, bool)>, finish(Result<(),
  String>), fail(String)}`, `BrowsingMsg::Error(String)`, `Async::error(String)` from about ten workers
  (`e.to_string()`), `open_saved_search` failing with a message id, `run_search` setting a message for "not on a
  server". A `ReadError::{NotFound, Denied, NotResponding, NeedsLogin(Problem), BadAddress, ArchiveUnreadable(…),
  SavedSearchGone, SavedSearchOnServer, Io(io::Error)}` kept as the value; `empty_message` words it (U5, F45).
- **L5 (G, M) – the compare view's "file i is item i" invariant by position.** `ListInfo::compared_item(f: u32)` is
  `ItemIx::new(f)` with a `debug_assert`, `compare_select` indexes `result.files[i.as_usize()]` with item indices,
  `tag_view::all_tagged_items` takes the first `path_count()` items, `read_trash` pushes "entry k is item k". Typed
  maps (`ItemVec<FileIx>` / an index type that converts only through the view's table, F32).
- **L6 (S, G) – search hits keep their folders and matches as text.** `finding::Results { dirs: Vec<String> /* ""
  = the folder itself */, item_dir: ItemVec<u32>, matches: ItemVec<String> /* "12: text", "" = none */ }`,
  `search_worker::Batch::new_dirs` from `to_string_lossy`, the match formatted on the worker (`format!("{}: {}", line,
  snippet)`), `folder_of -> &str`, `match_of -> ""`; `Results::cut_dir` compares path keys by building
  `Path::new(&cut_key).strip_prefix(&folder_key)` and `to_string_lossy` (F7); `touched -> Vec<bool>` per folder index.
  `RelPath` (F35) with `is_root`, a `HitDir` id newtype, `Option<LineMatch>` (F56) formatted in the column.
- **L7 (O, K) – the search scope and "recursive" are two fields for one choice.** `FindState { scope: Scope,
  recursive: bool }`: `set_scope` forces `recursive` for `Folder`/`Subfolders` and keeps it only for `Contents`,
  `run_search` computes `recursive = scope != Scope::Contents || find.recursive()`, `set_find_recursive(bool)` maps to a
  scope, and `saved_scope: Option<(Scope, bool)>`, `set_query(scope, recursive, query)`, `ListEvent::SearchInNewTab {
  scope, recursive, query }` carry both. `Scope::{Folder, Names, Contents { subfolders: bool }}` (or
  `SearchScope`) as one value; `Finding::filter_text(fsn: bool) -> &str` with `""` for "no text".
- **L8 (S) – names as `String` for reselecting and renaming.** `Browsing::{reselect: Option<Vec<String>>,
  Unloaded::selected: Vec<String>}`, `FileList::reselect_names(Vec<String>)` (looked up in a `HashMap<&str, ItemIx>`),
  `Async::{ShowItem(PathBuf, String), Renamed { old: String, new: String }}`, `rename_in_results(folder, old: &str, new:
  &str)`, `RenameEditor::follow` by `listing.name(i) == name`, `ListRequest::Navigate { reselect: Option<Vec<String>>
  }`, `go_up` reselecting a drive in This PC by its whole root path as a "name", `kept_while_filtering ->
  HashSet<String>`, `carry_sizes` by `HashMap<&str, u64>`, `rename_sources -> (PathBuf, Vec<RenameSource>,
  HashSet<String>)`. `OsString`/`FileName` (F67) and a `PathKey` set for the name keys (F7).
- **L9 (S, G) – This PC's drives named by their root path, with labels by name text.** `loader::Msg::Labels(Vec<(String,
  String)>)`, `PlaceItems::labels: Vec<(String, String)>` and `display_name` matching `n == name`, `Unreachable::sync`
  joining "a drive's item is named by its whole root path"; `Places::children` (A2). This PC's listing should carry a
  typed `ThisPcItem { root: LocalPath, label: DriveName }` (P1, P8).
- **L10 (G) – cache keys as anonymous tuples, one alias with two meanings.** `cut::CutKey = (u64, u64, u64, usize)`,
  `summaries::SummaryKey = (u64, u64, u64, u64)` used as (load, shown, selection, deep) for the selection and as (load,
  epoch, shown, marks) for the compare totals, `Unreachable::key: (u64, u64, u64, usize)`, `PlaceItems::cloud:
  Option<(bool, u64)>`, `TypeGroups::stamp: (IndexStamp, usize, u64)`, `loader::Sorting = (SortOrder,
  FolderPlacement)`, `facts::MediaJob = (IndexStamp, Vec<(ItemIx, PathBuf, String)>)`, `compared::ChecksumRun = (u64,
  Control, Arc<AtomicUsize>, Vec<(usize, PathBuf)>)`, `SyncInputs::places: (&Places, u64)`. Named key structs per
  cache (`SelectionKey`, `CompareTotalsKey`, …) and `Built<K, V>` (V12) where it fits.
- **L11 (G, M) – tag masks as raw bits with `0` for "none or not read".** `TagMasks::mask_of -> TagMask` (`0` for
  "no tags" and for "not read yet"), `name(pos) -> ""` for an unknown position, `names_into` and
  `selection_tag_counts` walking the bits by hand (`trailing_zeros`, `rest &= rest - 1`), `TagStage::bit` with `0` = "a
  tag beyond the shown ones, nothing stays", `Annotations::tag_stage(tag: Option<&str>, …)` by the chip's tag *name*,
  `tag_masks() -> ItemVec<u64>`, `tag_ranks`, `TagRead::found: Vec<(ItemIx, String)>` with the stored text,
  `tagged() -> Vec<(String, String)>` and `Msg::SyncFolder(PathBuf, Vec<(String, String)>)` for the index. `TagSet`
  (F19, C44) with `iter()`, `Option<TagSet>` for "not read", `ItemTags` (C43), `TagId` for the chip.
- **L12 (O) – the trash listing reuses `modified` for the deletion time.** `loader::read_trash` writes `modified:
  e.deleted` and `attrs = if e.is_dir { ATTR_DIRECTORY } else { 0 }`, so the "Date deleted" column reads the modified
  field. The trash item's facts (deleted at, original place) stay on `TrashEntry`, and the column reads them from
  the list's `ItemSource::Trash` (L1).
- **L13 (S) – checksums as text, failures written into the value.** `compared::ComparedView::checksums:
  Vec<Option<String>>`, `AnnotationMsg::Checksum(u64, usize, String)` and `compute_checksums` storing
  `tf!("compare.checksum_failed", e)` as the checksum when hashing fails. `Checksum::{Value(Digest), Failed(io::Error)}`
  (F65) shown by the column.
- **L14 (O) – shortcuts and terminals implemented twice.** `list::links::{create_shortcuts, open_terminal}` and
  `app::item_actions::{create_shortcuts, open_in_terminal}` both build "name - Shortcut.lnk" / "Link to name" with
  `unique_name` and the `shell_links` capability, both open the terminal; the command table routes
  `Cmd::CreateShortcut` and `Cmd::OpenInTerminal` to `Owner::Items`, while `active_list::list_command` still forwards them
  to the list. One implementation (a `LinkKind::{ShellLink, Symlink}` from the platform with `link_name(target)`), one
  route.
- **L15 (G, M) – sentinels in the list's numbers.** `compare_select::ranks -> ItemVec<u32>` with `u32::MAX` = hidden,
  `ListInfo::built_stamp` with `hits: u32::MAX` once a search is done (V12), `duplicate_marks -> ItemVec<u64>` ("group
  index + 1, 0 for unique", F17), `FileList::new` releasing the icon id when `icon_id() != 0`,
  `places::sync_cloud` using version `0` while the monitor has not looked, `view::shown_view` falling back to registry
  position `0` with `unwrap_or_default()`. `Option`s and newtypes.
- **L16 (G, K) – the classic modes matched again in the list.** `canvas::paint_classic` and `rename::rename_rect` match
  `ModeId::DETAILS | LIST | TILES | _`, `columns::header_shown` and `grouping::Grouping::wants` test `mode() ==
  ModeId::DETAILS`, `rename_rect` reads the header column as `c.0 == Column::Name` and `(c.1, c.2)` (V7, V8, C24). A
  `ClassicMode` enum whose layout, rename rectangle and grouping rule are its methods.
- **L17 (G) – look state as two fields and a nested option.** `look::LookState { fixed: bool, aside: Option<Look> }`
  (a preset with the own look put aside) and `LookState::follow -> Option<Option<Look>>` (unchanged / only the saved look
  changed / show this look). `LookMode::{Own, Preset { aside: Look }}` and `LookChange::{None, SavedOnly, Show(Look)}`
  (V10).
- **L18 (G) – the list's events and requests carry generic values.** `ListEvent::{Navigated { from: PathBuf, to:
  PathBuf }, Shown(PathBuf), OpenInNewTab(PathBuf), NeedsLogin(PathBuf), RemoteEdited { local, remote: PathBuf },
  Transfer { read_only: bool, … }}`, `Async::{OpenFolder(PathBuf, bool /* new tab */), RemoteEdited(PathBuf, PathBuf),
  Changes(PathBuf, Vec<Change>)}`, `DragSource::drag_items -> (Vec<(PathBuf, bool)>, bool)`, `current_item -> Option<(PathBuf,
  bool)>`, `compare_selection -> (Vec<PathBuf>, Vec<PathBuf>)`, `hard_link_pairs -> (Vec<LinkPair>, usize)`,
  `selected_trash_ids -> Vec<OsString>` next to `selected_trash_originals -> Vec<PathBuf>` (parallel), and
  `view_cx` mapping every `ViewEvent` variant one to one to a `ListEvent`. `Place`, `Item { path, kind }` (C4),
  `Destination::{Here, NewTab}`, named result structs, one `SelectedTrash { id, original }`.
- **L19 (K) – place questions answered by kind tests in the list.** `tag_view::tags_writable` is `items_local() ||
  in_tag_view() || in_saved_search()`, `compare_view::can_compare_files` `items_local() || in_tag_view() ||
  in_compare_view() || in_saved_search()`, `in_tag_view` / `in_saved_search` / `in_compare_view` compare `*kind ==
  PlaceKind::Tag | Search` and `compare_job().is_some()`, `actions::open_items` treats an item as navigable when
  `is_dir()` or `is_archive_name(name) && !is_remote()`. Capabilities on `Place` (`items_have_real_paths`,
  `tags_writable`), and the item's kind (`ItemKind::Archive` decided at listing time, F11, F26).

#### Tabs (`tabs`)

- **TB1 (O) – the live tab carries its stored record.** `tabs::Tab::saved: TabState` is "the rest of the saved state
  this port does not model yet (sort, terminals): kept as it was"; the list's look is written into
  `tab.saved_mut().look`, terminals are restored from `tab.saved()`, `records::tab_state` copies `..tab.saved().clone()`
  and overwrites the modeled fields, and `tabs_from_states` clears `saved.split` by hand. The persistence record is
  the working type. The tab's own fields (look, terminal pane, split, C36), with `TabState` made only when saving.
- **TB2 (S, K) – tab paths parsed and re-parsed.** `Tab::{new, restored}(path: PathBuf)` and `Tab::set_path(PathBuf)`
  run `crate::archive::place(path)`; `drop_folder` calls `archive::takes_items(self.path())` on the path again;
  `records::compare_results` runs `PlaceKind::of(Path::new(&t.path), …)` on the stored text; `tab_state` writes
  `path.to_string_lossy()`; `tabs_from_states` drops tabs whose `path.to_string_lossy().trim().is_empty()`;
  `Tab::glyph` chooses by `is_jobs()`, `*kind == PlaceKind::Search`, `compare_job()` (A42). `Tab::set_place(Place)` and
  `TabState::place: Place` in memory (C1, F1).
- **TB3 (M) – parked shells as `Vec<u64>` with `0` = none.** `Tab::parked` ("one id per saved terminal (0: none)"),
  `TabHere::parked`. `Vec<Option<ParkedShellId>>`.
- **TB4 (M, K) – three id spaces folded into one `u64` by bit tags.** `bar_layout::chip_key(group_id)` hashes the group
  id and sets bit 63, `pair_key(left_id)` sets bit 62 on a tab id ("tab ids never reach bit 62"); `geometry::Item::key`,
  `TabBar::{hovered, scrolled_to}: Option<u64>`, `hover(key: u64, …)`, `Motion` keyed by it. A `BarItemKey::{Tab(TabId),
  Chip(GroupId), Pair(TabId)}` (A75).
- **TB5 (G) – drop units and requests as flags.** `geometry::Unit { group: Option<usize>, chip: bool, tab: Option<u64> }`
  encodes "plain tab / chip / group member / split view" in three fields; `drag::DropRequest { whole_group: bool, group:
  Option<GroupId> /* ignored for a whole group */, onto: Option<u64> /* `to` does not apply then */, half: Option<(u64,
  bool)> }`; `bar_layout::pair_in -> Option<bool>` (left half); `Drag::moved(…, window: (f32, f32))`; `TabBar::{incoming:
  Option<(f32, usize)>, spring: Option<(u64, f64)>, ghost_target_group -> Option<Option<&Group>>}`. `UnitKind` and
  `DropRequest::{Group { … }, Onto { … }, Between { … }}` enums, `Half`, small named structs.
- **TB6 (M, G) – group places with sentinels and tuples.** `group::Group::at: usize` with `usize::MAX` = "not placed"
  (`TabGroup::at: Option<usize>` becomes `unwrap_or(usize::MAX)`), `Group::name: String` with `""` = unnamed,
  `TabGroups::record_places(&[(usize, Option<u64>, bool)])`, `chip_widths` with `0.0` for a group without tabs,
  `records::tabs_from_states -> (Vec<Tab>, SplitViews, usize)` and split links as `(u64, u64, f32)`. `Option<GroupSlot>`,
  `Option<GroupName>`, `GroupPlace { at, after, empty }`, `SplitLink { left, right, ratio }`.
- **TB7 (G) – direction bools in the group use cases.** `Grouping::{reorder_group(id, up: bool), move_group(id, right:
  bool), put_empty_group(…, before: bool), join(…, unpin: bool)}`, `open_in_group(paths, id: Option<&GroupId> /* None =
  new group */)`, `TabBar::tab_width(pinned: bool)`. `Step`, `Side`, `GroupTarget::{Existing(GroupId), New}`.
- **TB8 (G) – `TabId` is a type alias.** `tabs::menu::TabId = u64` ("commands address tabs by id") is an alias, so
  `BarAction::{Refresh(u64), MoveToNewWindow { ids: Vec<u64> }, ConfirmClose(Vec<u64>, …)}`, `TabStrip::{position_of,
  move_tabs, take, insert(shown: Option<u64>), group_tab_ids}`, `GroupPlaces::{unit_ids, record, slot}`,
  `SplitViews::Pair { a: u64, b: u64 }`, `Tabs::{close_many, take_bundle, insert_bundle -> Vec<u64>, show_dropped,
  rejoin_if_back}` mix it freely with other `u64` numbers. A real `TabId` newtype (A19) made by the tab, and
  `TabCmd`/`BarAction` taking it.
- **TB9 (M, G) – split ratio as `f32` with `0 or less` = default.** `SplitViews::new(links: (u64, u64, f32))` replaces a
  ratio `<= 0.0` by `SPLIT_RATIO`, `set_ratio` clamps to `MIN_RATIO`, `Tabs::set_split_ratio(index, ratio: f32)`,
  `rejoin_if_back(…, ratio: f32)`. A `SplitRatio` value type (clamped on construction, `Default` = `SPLIT_RATIO`) and
  `Option<SplitRatio>` in the stored link.
- **TB10 (G) – sides of a pair as bools.** `Tabs::pair_with(a, b, b_left: bool)`, `rejoin_if_back(…, was_left: bool, …)`,
  `DropRequest::half: Option<(u64, bool)>`, `paint::pair_handle(…, focused_right: Option<bool>, …)` (mapped to `±1.0`),
  `TabCmd::{Pin(TabId, bool), ReorderGroup(GroupId, bool), MoveGroup(GroupId, bool)}`. `Half` (A20), `PinState`, `Step`.
- **TB11 (K, O) – the unnamed group is decided by `name.is_empty()` in four places with two fallbacks.**
  `menu::group_label` falls back to `tabs.unnamed_group`, `list_menu::entries` to `common.group`, `paint::chip_label`
  matches `(name.is_empty(), collapsed)`, `chip_width(label_empty: bool, …)`; `GroupNameEvent::Done { name: String }`
  hands the trimmed text on with `""` meaning "unnamed". `Option<GroupName>` (TB6) with `GroupName`'s display rule in
  one method.
- **TB12 (K) – the tab's icon chosen from five fields.** `paint::TabLook { loading: bool, shell: bool, glyph:
  Option<Icon>, icon: Option<Icon>, … }`, and `paint::tab` picks by an `if` chain in that order with the drawn folder
  glyph as the fallback; `active`, `hovered` and `drop_target` are three bools of which the painter takes the first
  that is set. A `TabIcon::{Loading, Shell, Glyph(Icon), Folder(Option<Icon>)}` and a `TabHighlight::{DropTarget,
  Active, Hovered, None}` made by the bar.
- **TB13 (O, M) – color knowledge in the tab painter.** `menu::rgb(Rgb) -> Rgba` packs the tuple fields by hand (and
  `group_name`, `list_menu`, `paint` import it from the tab *menu*), `paint::chip` computes the luma of `group.color.0
  … .2` with literal weights and picks `gpui::rgb(0x1A1A1A)` or white. `Rgb` (C45) with `to_rgba()` in the UI base and
  `is_light()` / `text_on()` on the color.
- **TB14 (M) – the first tab's folder falls back to `"/"`.** `TabStrip::new` opens `home_dir().unwrap_or_else(||
  PathBuf::from("/"))` when there are no tabs (a Linux root on Windows too). A `Place::home_or_this_pc()` (or the
  platform's start place) as the one default.
- **TB15 (G) – a group dialog's mode as a bool.** `GroupName::new(…, new: bool, …)`, `BarAction::NameGroup { group,
  new: bool }`, `TabCmd::OpenInGroup(paths, Option<GroupId>)` deriving `new = group.is_none()`. `GroupDialogMode::{Create,
  Rename}` (A56) and `GroupTarget::{Existing(GroupId), New}` (TB7).

#### Process services (`archive`, `compared`, `launch`, `glyphs`, `tag_index`, `remote_files`, `watch`, `network`, `window_list`, `windows`)

- **SV1 (S, K) – the app's archive facade answers from name text.** `archive::{is_archive_name(&str), is_extractable(&str)}`
  return `bool` from `ArchiveFormat::browsable(name)` / `from_name(name)` and every caller asks again later which
  format it was (F26); `place(PathBuf)`, `kind_of(&Path)`, `local_path(&Path)`, `require_local(&Path)` and
  `takes_items(folder: &Path)` (with `as_os_str().is_empty()` as "no folder") are the parse-at-every-use entry points
  that A42, L2 and TB2 call. With F1 these become methods of `Place`/`ItemPath`, and the format is decided once
  (`Option<ArchiveFormat>` on the item, F11).
- **SV2 (S, G) – nested archives walked as `/`-joined text.** `archive::resolve_nested` splits the inner path with
  `inner.split('/')`, rebuilds prefixes with `parts[..=k].join("/")`, calls `archive::extract(…, true, …)` (F29) and turns
  the first extract error into `format!("{name}: {e}")` (F30); `nested_cache(archive, inner: &str)` hashes the text with
  `(len, modified)`. `ArchivePath` (F25) with `components()`, `Existing::Replace`, a typed error, and `FileStamp` (F31).
- **SV3 (G) – job ids as bare `u64`.** `compared::REGISTRY: Mutex<Vec<(u64, Weak<…>)>>`, `register(id: u64, …)`, `get(id:
  u64)`, the compare view addressed as `::Compare:<id>` text (F1); the jobs view, `TabHere` and the tab records pass the
  same number. A `JobId` newtype from core's job queue (and `Place::Compare(JobId)`).
- **SV4 (S) – checksums for export as `(&str, &[Option<String>])`.** `compared::export_text(result, checksums:
  Option<(&str /* algorithm name */, &[Option<String>])>)` and `group_title(hash: &[u8; 32], …)` hex-encode at the
  caller. A `ChecksumAlgorithm` enum with its name and the `Checksum` of L13; `ContentHash` (F34) formats itself.
- **SV5 (M) – the config folder's parts named by literal.** `launch::{another_process_runs, wait_for_replaced}` both
  build `config_dir.join("peers")`; `launch::start_windows` repeats the `home_dir() … PathBuf::from("/")` fallback of
  TB14 and writes the folder with `to_string_lossy()` into `TabState::path` (C1). A `ConfigDir` value with
  `peers_dir()`, `session_file()`, … (core already has `Session::handoff_path(config_dir, pid)`: one type for all of
  them).
- **SV6 (S, G) – the tag index thread speaks stored text.** `tag_index::Msg::{SyncFolder(PathBuf, Vec<(String,
  String)>), Set(PathBuf, Option<String> /* stored value */), With(String /* tag name */, Sender<Vec<(PathBuf,
  String)>>), Under(PathBuf, Sender<Vec<(PathBuf, String)>>)}`, `items_with(tag: &str)`, `items_under -> Vec<(PathBuf,
  String)>`. The index's protocol in `ItemTags` (C43), `TagId` and `LocalPath`; the stored text exists only inside the
  index's load and save.
- **SV7 (S, K) – server copies take any path and re-parse it.** `remote_files::{preview_copy(&Path), open_copies(&[PathBuf]),
  disconnect(&Path) -> bool, open_path(&Path, …), materialize(&[PathBuf])}` each run `RemotePath::parse`, `kind_of`,
  `is_remote` or `split_archive_path` on the path text to decide what it is, and `materialize_with` groups archive items
  by `BTreeMap<PathBuf, Vec<String>>`. `ItemPath::{Local, Remote, InArchive}` (F6, F25) as the parameter, matched once.
- **SV8 (G) – a server copy as two loose paths.** `remote_files::Notify = Fn(PathBuf, PathBuf) -> bool` ("local, remote"),
  `Copies::orphans: Sender<(PathBuf, PathBuf)>`, `start(ask: fn(PathBuf, PathBuf, …))`, `Watched { local: PathBuf, remote:
  PathBuf }`, `windows::ask_upload(local, remote)`, `ListEvent::RemoteEdited { local, remote }` (L18). A `RemoteCopy {
  local: LocalPath, remote: RemotePath }` value.
- **SV9 (G) – file stamps as `(u64, SystemTime)` again.** `remote_files::Watched::{stamp, pending}: Option<(u64,
  SystemTime)>`, `stamp(path)`, `preview_copy` hashing `(meta.size, meta.modified)`. `FileStamp` (F31).
- **SV10 (M) – temporary areas named by literal.** `remote_files` uses `"remote-preview"`, `subfolder("remote")`,
  `subfolder("zip")`, `archive::nested_cache` `"nested"`. A `TempArea::{RemotePreview, RemoteOpen, Extracted, Nested}`
  enum in the platform's `temp` module that knows its folder name.
- **SV11 (S) – transfer and extract errors flattened to text for `io::Error`.** `remote_files::download` returns
  `io::Error::other(format!("{}: {}", e.path.display(), e.message))`, `materialize_with` and `archive::resolve_nested` do
  the same with extract errors, `archive::require_local` puts a translated sentence into an `io::Error`. A typed
  `MaterializeError { item, cause }` (F45, F30) worded where it is shown.
- **SV12 (O, G) – a folder's pending changes as a flag beside a set.** `watch::Dirty { entries: HashSet<OsString>, all:
  bool }` (`all` empties the set), and the settled `Changed::{Entries, All}` is turned into `Option<&[OsString]>` for
  `EveryChange(fn(&Path, Option<&[OsString]>, …))` and `windows::folder_changed`, then back into a decision by every
  window. `Pending::{Entries(HashSet<OsString>), All}` while collecting, and `&Changed` passed through to the windows.
  `Settled = (PathBuf, Vec<Listener>, Changed)`, `lists: Vec<(Listener, PathBuf)>`, `windows: Vec<(AnyWeakEntity,
  Vec<PathBuf>)>`: named structs, and the folders as `LocalPath` (they come in as one, `show(…, Option<&LocalPath>)`,
  and are turned into `PathBuf` at once).
- **SV13 (G, K) – network state as two bools and a share text.** `network::NetState { reachable: bool, connected: bool }`,
  `probe_all` deriving `connected` from `loc.kind != LocationKind::NetworkDrive { connected: false }` and probing
  `PathBuf::from(remote)` (the remembered share text as a path), `NetSnapshot::states: HashMap<PathBuf, NetState>`,
  `channel::<(PathBuf, bool)>`. A `NetState::{Connected { reachable }, Remembered { reachable }}` (A62, P7) keyed by
  `LocalPath`, and the remote share as a typed `NetworkSource` that knows how to be probed.
- **SV14 (S, K) – Wayland detected by comparing the compositor's name.** `window_list::init` sets `positions_known =
  cx.compositor_name() != "Wayland"`. A platform capability (`WindowSystem::tells_positions()`, or GPUI's own enum if it
  has one) instead of a string compare in the app.
- **SV15 (G) – screen geometry and peers as arrays, tuples and bare numbers.** `window_list::PeerWindow { pid: u32, rect:
  Option<[i32; 4]> /* x, y, width, height */ }`, `contains((f32, f32))`; `Process::{peer_at(p: (f32, f32)) -> Option<u32>,
  hover_peer(Option<(f32, f32)>, …), drop_on_peer(Option<(f32, f32)>, …), peer_of -> Option<u32>, take_from_peer(pid: u32,
  …, ids: Vec<u64>, …, x: f32)}`, `Windows::window_at -> Option<(AnyWindowHandle, f32)>`; `OtherWindows = Vec<(String,
  WindowRef, String)>` (label, id, title). `ScreenRect`, `ScreenPoint`, `Pid` (A7), `TabId` (A19), and an `OtherWindow {
  label, window, title }` struct.
- **SV16 (G) – a tab bundle's per-tab facts as parallel vectors.** `window_list::TabBundle { tabs: Vec<TabState>, here:
  Vec<TabHere> /* one entry per tab, or empty */ }`, `TabHere { compare_here: bool, parked: Vec<u64> /* 0: none */ }`
  (TB3), `TabBundle::single(path)` writing `to_string_lossy()`. A `Vec<MovingTab { state, here: Option<TabHere> }>`.

#### Drag and drop (`drop`)

- **DR1 (O, K) – where a drag comes from is three flags and an option.** `drop::Drag { prepared: Option<Prepared>,
  from_shelf: bool, external: bool, … }` (at most one applies), set through `FileDrag::fill(items, in_archive: bool,
  from_shelf: bool, …)` and `Drag::external`; `effect_into` and `shelf_target` test them one by one. A
  `DragOrigin::{List, Archive(Prepared), Shelf, External}` with the move-or-copy rule per variant.
- **DR2 (O) – folder flags as a parallel vector that may be empty.** `Drag { paths: Arc<[PathBuf]>, dirs: Vec<bool> /*
  filled for drags started in filemar */ }`, read back with `paths.zip(dirs.chain(repeat(false)))` in `shelf_target` and
  `external_payload`; `FileDrag::fill(items: Vec<(PathBuf, bool)>, …)` unzips the pairs it gets. `Arc<[Item]>` with
  `Item { path, kind }` (C4), the kind `Unknown` for external drags.
- **DR3 (M, G) – the drop target with an empty path for the shelf.** `drop::Target { folder: PathBuf, effect, to_shelf: bool
  }`, `shelf_target` making `folder: PathBuf::new()`, `over` using `unwrap_or_default()` for "no folder", and the badge
  matching `t.to_shelf`. `DropTarget::{Folder { folder: Place, effect }, Shelf, Refused}`.
- **DR4 (S, K) – the drop rule parses the folder and the items again.** `Drag::effect_into(folder: &Path, …)` asks
  `archive::takes_items(folder)`, `kind_of(folder).items_local()`, `local_path(first)`, `RemotePath::parse` twice in
  `same_server`, and the volume as a position in `Arc<Vec<PathBuf>>` (A4). With `Place`/`ItemPath` and `MountPoints` the
  rule asks typed values (`place.takes_items()`, `item.server() == folder.server()`, `mounts.volume_of`).
- **DR5 (S) – the extraction result as `Result<Vec<PathBuf>, String>`.** `drop::Copies::result`, `Extraction::{get, take}`
  store `e.to_string()` and map the `LocalPath`s from `materialize_with` back to `PathBuf`. `Result<Vec<LocalPath>,
  MaterializeError>` (SV11), matched by `Prepared` (A35).

#### Jobs view (`jobs`)

- **JB1 (G, M) – the jobs view keys rows by bare `u64` and builds element ids by arithmetic.** `jobs::row::Select =
  Fn(u64, …)`, `RowCtx::selected: Option<u64>`, `JobsView::{selected: Option<u64>, order: Vec<(u64, usize)>}`, the move
  buttons' element id `id * 2 + u64::from(up)` so the two buttons differ. `JobId` (SV3), an `ElementId` made from
  `(JobId, JobButton)` with a `JobButton::{MoveUp, MoveDown, StartNow, Pause, Resume, Cancel}` enum, and a `RowSlot {
  job, child }` for the keyboard order.
- **JB2 (K) – a task's state read from five accessors.** `jobs::row::{task_row, buttons}` decide icon, text, progress bar
  and buttons from `is_finished()`, `is_cancelled()`, `error_count()`, `is_waiting()`, `is_paused()` and
  `conflicts().pending()` (`match () { _ if !finished || cancelled => …, _ if errors > 0 => … }`); `JobsView::on_selected`
  re-derives "live" the same way. A `TaskPhase::{Waiting { held }, Running, Paused, Asking(Conflict), Finished(Ending)}`
  read once per row (see the `ops` findings), with the icon and the buttons per variant.
- **JB3 (G) – waiting jobs moved by a bool.** `Operations::move_waiting(id, up: bool)`, `can_move_waiting(id, up)`,
  `JobsView::key_down` passing `key == Some(Key::ArrowUp)`. `Step::{Up, Down}` (A47).
- **JB4 (M) – a finished record's facts with empty values as "none".** `jobs::row::record_row` tests
  `record.errors_text.is_empty()`, `record.bytes > 0`, and `compare_summary: Option<String>` beside `compare: Option<…>`
  ("older records keep only the summary"). See the `ops::history` findings.

#### Navigation bar (`nav`)

- **NV1 (K, O) – a place's display name decided in two functions of the address bar.** `nav::bar::address_text(folder:
  &Place, typed: bool)` and `nav::crumbs::Crumbs::rebuild` both match `PlaceKind::{ThisPc, Trash, Jobs, Compare(id)}` to
  pick the trash capability's name, `jobs.title`, `compare.tab_title`; `rebuild` adds `Tag | Search` by
  `kind.name_in(folder)` (F1). Tabs and the sidebar name places a third way (TB2, A42). One `Place::label()` (and a
  `typed_text()` for the editable form) on the place type, matched exhaustively.
- **NV2 (S, K) – crumbs carry a `PathBuf` and re-parse it for the drop flag.** `nav::crumbs::Crumb { path: PathBuf, drop:
  bool }`, with `drop = !PlaceKind::of(&acc, …).is_virtual()` per component; server crumbs build `RemotePath { path:
  "/".into() }` and split `remote.path.split('/')` by hand (F2), labelled with `remote.server.key()` (F3); the root of a
  Unix path is the literal `"/"`. `Crumb { place: Place, … }` with `place.takes_items()`, and `ServerPath::ancestors()`.
- **NV3 (S, M) – typed addresses compared with an English literal.** `nav::typed::expand` matches
  `text.eq_ignore_ascii_case("This PC")` next to the translated name, returns virtual places "as typed" with
  `PathBuf::from(text)`, uses `home_dir().unwrap_or_default()` (an empty path for `~` without a home). Part of the one
  address parser of A34/A53 that produces a `Place` or an `AddressProblem::{NoHome, …}`.
- **NV4 (S) – probe and picker results as text.** `nav::typed::Target::{File { name: String, … }, Missing(String)}`,
  `missing_note(messages: &[String])`, `nav::picker::Subfolders::{Ready(Arc<Vec<String>>), Failed(String)}`,
  `nav::complete::Completion::names: Option<Arc<Vec<String>>>`, `complete::split -> (PathBuf, String)`: folder names as
  lossy text and failures as finished sentences. `OsString` names (A33), `ReadError` (L4).
- **NV5 (G) – picker cache and the open picker as tuples.** `nav::picker::Picker::{last: Option<(PathBuf, bool,
  Subfolders)>, open: Option<(usize, PathBuf)>}`, `cached(folder, hidden: bool)`, `read_in_thread(folder, hidden: bool,
  …)`. Named structs (`OpenPicker { crumb, folder }`, A38) and `Hidden::{Show, Hide}` (F21); `remote_subfolders` tests
  `meta.attrs & ATTR_DIRECTORY != 0` (F11).
- **NV6 (G) – the address bar's note as text plus an error flag.** `nav::bar::Note { text, lines: Vec<String>, error: bool
  }`, `NavAction::{HistoryJump(bool, usize), Go(PathBuf), GoNewTab(PathBuf)}`. `Notice` level (A18), `HistoryDirection`
  (A44), `Place` and `Destination::{Here, NewTab}` (L18).

#### Search box and chips (`find`)

- **FN1 (S, M) – chip labels by table lookup and string surgery.** `find::chips::label_of(table, value)` searches the
  `(value, message id)` tables of A39 and returns `""` for a value that is not in them; the size chip's text is made by
  `label_of(&SIZES, q.min_size).replace(t("find.at_least"), "≥")` (a translated sentence rewritten by searching for
  another translated text); `age_chip(Age::Any)` returns `""`. `label()` and `chip_label()` methods on `Kind`, `MinSize`,
  `Age` (message ids per variant, exhaustive), no lookup and no rewriting.
- **FN2 (O) – the scope's command mapping beside the type.** `find::{placeholder, scope_command, command_scope}` map
  `Scope` to its placeholder, to its `Cmd` and back in three free functions. Methods on `Scope` (`command()`,
  `Scope::of(Cmd)`), together with L7's merged `SearchScope`.

#### File operations (`ops`)

- **OP1 (O, K) – a task's life is four optional fields.** `ops::task::Task { waiting: Option<Waiting>, job: Option<Job>,
  ended: Option<Ended>, control }`: "waiting", "running", "paused" and "finished" are combinations of them
  (`queue_state` derives a `QueueState` by `match` with guards, `is_paused` asks `waiting` first and the control
  second, `needs_poll` and `show_card_if_long` re-derive "running" as `!finished && !waiting`). Every reader repeats
  the derivation: `ops::card::{card, buttons, sub_line}`, `jobs::row::{task_row, buttons}` (JB2, the same code twice),
  `TaskList::{active, running, pausable, stalled, want_stalled_cards, summary}`, `JobRecord::of`. A `TaskStage::{Waiting(Waiting),
  Running(Job), Ended(Ended)}` owned by the task, with `phase() -> TaskPhase` (JB2) as the one answer the views match.
- **OP2 (G) – job ids are bare `u64` everywhere in `ops`.** `Operations::next_id: u64`, `with_task(id: u64, …)`,
  `TaskList::{find, can_move_waiting, move_waiting, expired -> Vec<u64>}`, `Waiting::{behind: Option<u64>, waits_for,
  wait_behind}`, `Handover::{undo: Vec<(WindowId, UndoEntry, u64)>, take_undo -> Vec<(UndoEntry, u64)>}`,
  `CardCtx::undo: Option<(u64, Undo)>`, `ShowDetails(fn(u64, …))`, `conflict::view(id: u64, …)`. `JobId` (SV3).
- **OP3 (O, G) – the queue plan matched back by position.** `Operations::schedule` builds `small: Vec<bool>`, the queue
  states and `ids: Vec<u64>` as parallel vectors over the tasks and reads `Verdict::Behind(j)` as an index into `ids`.
  `transfer::plan_queue` answering with `JobId`s (or a `QueueEntry { job, state, drives }` carrying the id), so no
  positions travel.
- **OP4 (O) – a waiting job's count is three fields.** `ops::queue::Waiting { count: Option<(Control, Receiver<Option<(u64,
  u64)>>)>, counted: Option<(u64, u64)>, count_done: bool }` encodes "not started / running / small (totals) / not small
  or failed". `CountState::{NotStarted, Running { stop, result }, Small(Totals), Large}` with `Totals` (F50); `held: bool`
  beside `behind: Option<u64>` is a `Hold::{Free { behind: Option<JobId> }, Held}`.
- **OP5 (O, S) – `JobSpec` mixes typed items and raw paths.** `ops::spec::JobSpec::Transfer { sources: Vec<ItemPath>, … }`
  is typed, while `Compress { sources: Vec<PathBuf>, target: PathBuf, level: Option<u32> }`, `Extract { archives:
  Vec<PathBuf>, target: Option<PathBuf> }`, `Links { names: Vec<String> /* empty: the source's name */ }`, `Compare {
  files, folders: Vec<PathBuf>, hidden: bool }`, `Restore { ids: Vec<OsString> }`, `Purge { ids: Option<Vec<OsString>>,
  names: Vec<PathBuf> }` keep text carriers; `counted_paths` and `drive_paths` parse them again (`LocalPath::of(p,
  &ItemRules)`, `PathBuf::from(&pair.local)`, `home_dir()` for the trash's drive). `LocalPath` / `ItemPath` fields,
  `CompressionLevel` (F28), `Option<FileName>` link names (F48), `TrashId` and `PurgeScope` (A72), `Hidden` (F21).
- **OP6 (K) – `ItemRules` is a second rule set that answers "always a real folder".** `ops::spec::ItemRules::is_real_folder`
  returns `true` so `ItemPath::of` and `Place::parent_of` never take an item for an archive entry ("items leave an
  archive as extracted copies before an operation gets them"). The operation should receive `ItemPath`/`LocalPath`
  from the caller, already resolved (F1, SV7), instead of re-parsing text under special rules.
- **OP7 (O) – two classifications of one job.** `JobSpec::kind() -> JobKind` and the icon `match` in `JobSpec::text` map the
  variants separately and disagree (`HardLinks` is `JobKind::Other` but `Icon::Compare`, `Restore` is `Other` but
  `Icon::Trash`); `Task::end` and `TaskList::expired` both test `kind == JobKind::Compare` for "the card holds the
  answer". `JobKind` (one enum with core's, F44) owning `icon()`, `keeps_card()`, `queues()`.
- **OP8 (S, M) – job names are message ids or English text.** `JobSpec::start` calls `Job::spawn("Compress", …)`,
  `Job::spawn("Links", …)`, `Job::spawn("rsync", …)` next to `Job::spawn(tr_mark!("ops.extract"), …)`; `text(trash:
  &'static str)` takes the trash *message id* as text (A12). A `JobKind`-derived thread name and the trash capability
  enum.
- **OP9 (S) – errors stored as finished text, twice.** `ops::task::Ended { errors_text: String /* "path: message" */,
  errors_shown: String /* "name · message" */ }`, `JobRecord::errors_text`, `TaskList::all_errors_text`, `shown_errors`;
  `Task::launch` makes `OpError { path: PathBuf::new(), message }` for "could not start" and `trash_jobs::purge` does the
  same with `e.to_string()`; `trash_jobs::restore` reports a missing item with `PathBuf::from(&ids[i])` (a trash *id*
  used as a path). Typed `OpError` (F45) kept on the record, formatted for the card and the clipboard by two
  `Display`-like functions; `Option<ItemPath>` (or an error kind without item) instead of the empty path.
- **OP10 (G) – nested option as the poll result.** `Task::poll -> Option<Option<UndoEntry>>` ("`Some` when it has just
  finished, with its undo step"). `Polled::{Continues, Ended { undo: Option<UndoEntry> }}`.
- **OP11 (G, M) – the history record with sentinels.** `ops::history::JobRecord { id: u64, ended: i64 /* Unix seconds, 0 on
  failure */, bytes: u64 /* 0: none shown */, errors_text: String /* empty: none */, compare: Option<SharedResult>,
  compare_summary: Option<SharedString> }`; `Ending` is derived from `error_count()` and `is_cancelled()` again.
  `Timestamp` (F12), `Option<Bytes>`, the typed errors of OP9, and a `CompareOutcome::{Kept(SharedResult), Summary(text)}`.
- **OP12 (G) – handover as tuple vectors.** `ops::handover::Handover { refused: Vec<(WindowId, String)>, moved:
  Vec<(PathBuf, PathBuf)>, changed: Vec<(u64, PathBuf)>, finished: u64 }`, `changed_since(seen: u64)`,
  `take_moved -> Vec<(PathBuf, PathBuf)>`. Named records (`Refused { window, reason }`, `Moved { from, to }` (F46),
  `Changed { after: FinishSeq, folder }`) and a `FinishSeq` newtype for the counter the lists keep.
- **OP13 (M, S) – the cut mark with an empty folder for "nothing cut".** `ops::clip::CutMark { folder: PathBuf /* empty:
  nothing */, names: HashSet<String>, version: u64 /* 0: never */ }`, `set(cut: Option<(PathBuf, Vec<String>)>)`.
  `Option<CutItems { folder: Place, names: HashSet<OsString> }>` and a version newtype.
- **OP14 (G) – renaming one item with two bools and name text.** `ops::rename::rename_item(folder, from, original: &str,
  new: &str, case_only: bool, on_server: bool)`. The item as `ItemPath` (the server case follows from it), names as
  `FileName` (F67), and `RenameKind::{CaseOnly, Full}`.
- **OP15 (S, G) – byte comparison of a conflict as `Result<bool, String>`.** `ops::task_conflicts::Compare::{Running(Control,
  Receiver<Result<bool, String>>), Done(Result<bool, String>)}`, the view matching `Ok(true)` / `Ok(false)`.
  `ByteVerdict` (A22) and a typed error.
- **OP16 (S, M) – durations and percentages formatted with literal units.** `ops::card::duration(secs: f64)` writes
  `"{secs} s"`, `"{} min"`, `"{} h {} min"`, `summary_line` and `TaskList::summary` write `"{} %"` and join with `" · "`;
  `time_left -> Option<f64>` (seconds as a float), `TaskProgress::rate(paused: bool) -> Option<f64>`. `Duration` values
  formatted through the translation catalog (units differ per language), a `Rate` (bytes per second) type.
- **OP17 (M) – the warning color as literals.** `ops::look::warn` picks `0xE8B44C` / `0x9D5D00` by `p.dark`
  (A67, TB13). A palette entry.

#### Navigation pane (`sidebar`)

- **SB1 (O, K) – the row is a bag of flags and options instead of a kind.** `sidebar::row::Row { path: PathBuf /* empty
  for action rows */, file: bool, sub: bool, tag: Option<Rgb>, saved_search: bool, place: Option<PlaceIcon>, cloud:
  Option<Box<CloudTag>>, action: Option<RowAction>, state: RowState, … }`: at most one of `file`, `tag`,
  `saved_search`, `action`, `cloud` applies, and every reader decides the kind by testing them (`Row::{is_virtual,
  open_action}`, A30, A61, `Tree::push_rows` with `!row.file`, the window's menus). `plain_row` / `action_row` fill the
  rest with defaults, and `Tree::push_rows` writes the full literal three times. A `RowKind::{Folder { place: Place,
  sub: bool }, FavoriteFile(LocalPath), Location(Location), Tag(TagId), SavedSearch(SavedSearchId), Cloud { place,
  tag: CloudTag }, Mount(DevicePath), Connect(ServerAddress), More { folder, hidden: usize }}` with `open_action()`,
  `icon()`, `drop_target()` and `menu()` per variant.
- **SB2 (S, G) – the pane's actions carry text and numbers.** `SideAction::{MoveSection(Section, isize /* -1, 1 */),
  HideSection(Section, bool), Reconnect(PathBuf, String /* share */), Mount(String /* device */), ConnectRemembered(String
  /* address */), ConnectServer(String, String), ForgetServer(String), SyncPair(String), EditPair(String),
  RemovePair(String)}` and `RowAction::{Mount(String), Connect(String)}`. `Step` (A47), `Visibility::{Shown, Hidden}`,
  `NetworkSource` (SV13), `DevicePath` (P16), `ServerAddress` (F4), `SyncPairId` (C19); the remembered login as a
  typed record (A57).
- **SB3 (S) – remembered servers parsed from text on every rebuild.** `sidebar::servers::rows` runs
  `ServerAddress::parse(&server.address)` for each stored server (dropping the unparsable ones silently),
  `address.remote(&server.user)` with `""` for "no user" (F4), compares `mount_key()` and `unc()` text lowercased with the
  locations' `remote` text to find mounted ones, and builds `RemotePath { path: "/".into() }`. Stored servers as parsed
  `ServerAddress` values (C21) and a `MountKey` comparison (F4).
- **SB4 (K) – provider rules spread over the cloud rows.** `sidebar::cloud::{arrange, group_accounts}` test `c.provider ==
  CloudProvider::Rsync` for sorting and `!matches!(c.provider, OneDrive | Rsync)` for grouping; `pair_rows` formats the
  tooltip `format!("{from} → {to}")` from the pair's text sides and `PathBuf::from(&pair.local)` (C1); `group_accounts`
  falls back to `account.unwrap_or_default()` (an empty name) and `parent.unwrap_or_default()`. `CloudProvider::{sorts_last(),
  groups_accounts()}`, `PairState { id: SyncPairId, sides: (LocalPath, RsyncRemote) }` formatted in the tooltip.
- **SB5 (K) – what a section is decided in three places.** `sidebar::pane::location_group(section)` maps sections to
  platform groups, `push_section` tests `matches!(section, Favorites | Tags | SavedSearches)` for "a list the user
  fills", `Sidebar::sync` matches `(section, locations, group)` combinations. Methods on core's `SidebarSection`
  (`source() -> SectionSource::{UserList(…), Locations(LocationGroup)}`) matched once.
- **SB6 (G) – the pane's cache key is a six-tuple.** `sidebar::pane::BuiltFrom = (u64, bool, u64, u64, u64, u64)`
  (settings version, locations known, network version, tree version, sync version, server hub version). A named
  `PaneInputs` struct (L10).
- **SB7 (S) – tags and saved searches become path text.** `pane::tag_rows` makes `Place::tag(&d.name).into_path()`,
  `saved_search_rows` `Place::saved_search(&s.name).into_path()`, `favorite_rows` `PathBuf::from(f.path())`; the row
  then carries a path that A61 parses back. `RowKind::Tag(TagId)` etc. (SB1, F1, A54).
- **SB8 (G) – the folder tree's bookkeeping as tuples.** `sidebar::tree::Tree { expanded: HashSet<(Section, PathBuf)>,
  children: HashMap<PathBuf, Option<Vec<OsString>>> /* None: being read */, reading: HashMap<PathBuf, u64> }`,
  `Wanted::changed: Option<(Vec<OsString>, Vec<OsString>)>` (changed names, known subfolders), `take_wanted -> (Vec<Wanted>,
  u64)`, `apply_read(…, batch: u64)`. `TreeKey { section, folder }`, `Subfolders::{Reading, Known(Vec<OsString>)}`,
  `ReadScope::{All, Changed { changed, known }}`, a `ReadBatch` newtype; `read_subfolders` / `merge_subfolders` test
  `attrs & (ATTR_REPARSE | ATTR_DIRECTORY) == ATTR_REPARSE` by hand (F11).

#### Shelf (`shelf`, `shelf_view`)

- **SH1 (G) – shelf items as `(PathBuf, bool)` pairs.** `shelf::add(items: Vec<(PathBuf, bool)>)`, `add_unknown` building
  the pairs on a worker, `ShelfView::drag_items: Vec<(PathBuf, bool)>`, `item_pair(&ShelfItem) -> (PathBuf, bool)`,
  `ShelfItem { path, dir: bool }`. `Item { path, kind }` (C4, DR2) end to end.
- **SH2 (S, K) – the shelf's transfer splits by path text.** `shelf::transfer(kind: OpKind, target: PathBuf, …)` takes any
  `OpKind` (delete and trash too), partitions the sources with `filemar_fs::server::is_remote` (F5), keeps refused items by
  comparing `case.path_key(k) == case.path_key(&i.path)` (A37); `shelf::accepts(folder: &Path)` and `check` (`!is_remote(p)`)
  re-parse; `ShelfWindow::{reveal(folder: PathBuf, name: Option<String>), target -> Option<PathBuf>}`. `TransferMode`
  (F47), `ItemPath` for the items, `Place` for the target, `FileName` for the name (A33).
- **SH3 (O) – check state as two flags.** `shelf::Status { running: bool, again: bool, seen_finished: Option<u64> }`.
  `Check::{Idle, Running { again: bool }}` and the `FinishSeq` of OP12.

#### rsync (`sync`)

- **SY1 (S, M) – the rsync program setting as text with `""` for "look it up".** `sync::Rsync { setting: String, program:
  Option<PathBuf>, version: Option<String> }`, `State::looking: Option<String>`, `rsync(setting: &str, …)`, `find` matching
  `setting.trim()` against `""`. A `RsyncProgram::{Auto, At(LocalPath)}` setting type compared by value.
- **SY2 (S) – failures as finished sentences.** `sync::start -> Result<(), String>` (message ids looked up on the spot,
  C18), `job::run_process -> Result<(), String>`, `job::dry_run -> Result<DryRun, String>`, `job::failure -> String` (it
  classifies ssh's refusal into "needs an SSH key" and else joins rsync's last lines). An `RsyncFailure::{NotFound,
  Looking, Missing, Spawn(io::Error), NeedsSshKey { host }, Exit { code, lines }}` made where rsync's output is read
  (the system boundary), worded where it is shown; `SyncRun` keeps the typed outcome (C19).
- **SY3 (S) – the remote side used as a path and split by hand.** `job::run` reports errors with `PathBuf::from(&pair.remote)`
  (an `user@host:/path` spec as a file path), `failure` finds the host with `pair.remote.split(':').next()`,
  `progress.set_current(Path::new(&pair.local))`; running pairs are `Vec<String>` ids and finished runs travel as
  `(String, SyncRun)`. `RsyncRemote` (C17) with `host()`, `SyncPairId`, and the error attached to the pair, not to a path.

#### Command bar and shared helpers (`toolbar`, and helpers repeated across modules)

- **TL1 (O) – "label  shortcut" built four times.** `toolbar::tooltip`, `nav::bar::tooltip`, `tabs::list_menu::tooltip` and
  `commands::with_shortcut` each format `format!("{label}  {s}")` from `keymap::shortcut_label`. One function on the
  command (`Command::tooltip(cx)`), used by all.
- **TL2 (O) – "a path's last part, or the whole path" written four times.** `shelf_view::footer::folder_name`,
  `drop::effect_label`, `ops::spec::file_name` and `filemar_ui_base::format::folder_title` each do `file_name().map_or_else(||
  to_string_lossy(), …)`. One display rule (`Place::label()`, NV1) for every caption.
- **TL3 (K) – a toolbar button's icon as two options.** `toolbar::Item { glyph: Option<Glyph>, image: Option<AnyElement> }`
  with `button` taking the glyph first. `ToolIcon::{Glyph(Glyph), Image(AnyElement)}`.

#### Self-update (`update`)

- **UP1 (S) – the skipped version compared as text.** `update::inner::Config::skipped: String`, `Updater::configure` copying
  `settings.updates.skipped_update`, `check_loop` testing `release.version.to_string() != skipped`, `Updater::skip`
  writing `release.version.to_string()`. `Option<Version>` in the settings (parsed at load) and compared as `Version`.
- **UP2 (S, K) – the OS decided by comparing its name in the app.** `update::inner::Inner::package_kind` uses
  `std::env::consts::OS == "windows"` to pick `PackageKind::Zip`. A platform answer (`Platform::default_package_kind()`),
  in line with "all OS-specific code lives in `filemar-platform`".
- **UP3 (S, G) – update sources and probes by label text.** `update::check::Source::{Codeberg, User(String)}` with
  `label()` returning `"Codeberg"` or the source text, `Probe(String, InFlight)`, `InFlight = Arc<Mutex<Vec<String>>>`
  (probes found by label equality), `run(user_sources: &[String], …)`, `fetch(source, target: &str, …)`,
  `fetch::{read_text(location: &str, …), signature_location(&str) -> String}` deciding "web or file" by `is_web`
  (C38). `UpdateSource::{Codeberg, Location(UpdateLocation)}` (C38) with `Eq` for the in-flight set, `Target` (C39).
- **UP4 (G) – download bookkeeping as tuples and numbers.** `update::state::State { download: Option<(u64, Control)>,
  next_download: u64, checked_at: Option<String> /* "14:32" */ }`, `start_download -> (u64, Control)`,
  `download::run(…, id: u64, …)`, `Updater::ready -> Option<(PathBuf, PathBuf)>`, `Phase::Failed { message: String }`,
  `install_failed(message: String)` (A69). `DownloadId`, `RunningDownload { id, control }`, a `Timestamp` for the
  check, `ReadyUpdate { program, new_program }`, typed `UpdateError` kept in the phase.

#### Icon cache (`icons`)

- **IC1 (M, K) – the cache key's kind lives in its low four bits.** `icons::key::{KIND_TYPE … KIND_PLACE}: u64` are ORed
  into a hash (`hash_key(kind, …)`), and `is_per_folder(key)` / `is_thumbnail(key)` test `key & 0xF`; `Pool::push` picks
  the thumbnail queue by that test, `Images` and `Request`/`Done` carry the bare `u64`. A `CacheKey(u64)` newtype with
  `kind() -> KeyKind` (an enum, still packed into the same 64 bits) and the per-kind questions as methods.
- **IC2 (M) – folder generations with `0` for "every folder".** `Icons::new_folder(old: u64)` ("0 for none"),
  `release(generation: u64)`, `Request::generation` and `Images::Slot::Pending(u64)` ("0: any folder"), the workers'
  `request.generation != 0 && !live.contains(…)`, `lookup(key, 0, …)` for type icons. `Scope::{Session, Folder(Generation)}`
  with a `Generation` newtype (L15 has the list's side of it).
- **IC3 (S, M) – file types and the plain folder as `(ext, dir)` with `""`.** `Icons::{type_icon(ext: &str, dir: bool, …),
  type_name(ext, dir)}`, `Job::{Type { ext: String, dir: bool }, TypeName { … }}`, `Job::Folder` asking
  `type_icon("", true, …)`, `ready_path_icon` hashing `("", true, px)` as "the plain folder", `program_icon` hashing
  `("program", program, px)` into the type key space. `FileType::{Folder, File(Option<Extension>)}` (A48) and a
  `KeyKind::Program`.
- **IC4 (G) – results and stamps as tuples.** `worker::Output::Image(Option<(Arc<RenderImage>, u32, u32)>)`,
  `render_image -> Option<(Arc<RenderImage>, u32, u32)>`, `Icons::thumbnail(…, stamp: (i64, u64), …)`, `Live =
  Arc<Mutex<HashSet<u64>>>`. A `Rendered { image, size: PixelSize }` and `FileStamp` (F31); `run_guarded` choosing the
  empty answer by `matches!(job, Job::TypeName { .. })` is `Job::empty_output()`.

#### Process level (`runner`)

- **RN1 (M, K) – tray menu entries as numbers with `0` as separator.** `runner::tray::{NEW_WINDOW: u32 = 1, EXIT: u32 = 2}`,
  `TraySpec::menu` built from `(u32, String)` pairs with `(0, String::new())` for the separator, and `on_tray` matching
  `TrayEvent::Menu(tray::NEW_WINDOW)` with a `_ => {}` arm. A `TrayCommand::{NewWindow, Exit}` enum and
  `TrayEntry::{Command(TrayCommand, label), Separator}`; the platform's tray answers with the app's command type (generic
  or mapped once at the boundary), so a new entry is checked by the compiler.
- **RN2 (S) – restart and install failures as text.** `runner::exit::await_start` returns `Option<String>` (exit status,
  I/O error or the translated "no answer"), `install_update_now` maps every error with `tf!` on the worker,
  `Updater::install_failed(text)`. A `StartFailure::{Exited(ExitStatus), Io(io::Error), NoAnswer}` and an
  `InstallError` worded on the updates page (UP4).
- **RN3 (G) – peer protocol with bare pids, tab ids and points.** `runner::peers::PeerRequest::{Hover { at: Option<(f32,
  f32)> }, Give { at: Option<(f32, f32)>, x: Option<f32>, … }, Take { ids: Vec<u64>, from: u32, x: f32, … }}`,
  `Peers::{hover: Option<u32>, send(pid: u32, …), give(pid: u32, request: PeerRequest /* only Give is meant */)}`,
  `peer_answers::set_hover(Option<(WindowHandle, f32, usize)>)`. `Pid`, `TabId`, `ScreenPoint` (SV15), and `give(pid,
  bundle, target: GiveTarget)` building its own request.
- **RN4 (G) – windows in the tray as a tuple list.** `runner::state::Runner::hidden: Vec<(WindowSession, Vec<TabHere>)>`,
  `take_hidden`, `hide(session, here)`; `outside::home_bundle` repeats the `home_dir() … "/"` fallback (TB14).
  A `ParkedWindow { session, here }` (SV16).

#### Embedded shells (`terminal`)

- **TM1 (S, M) – shells by id text, the folder as text in the session, an empty path as "no home".** `terminal::shell::Shell::id:
  String` ("" = the default shell, A65), `TermSession::create(shell_id: &str, …)`, `TabTerminals::save` writing
  `TerminalState { shell: shell.id().to_owned(), directory: shell.folder().to_string_lossy() }` and `restore` reading it
  back with `local_path(Path::new(&t.directory))` (C1); `shell::home_folder()` returns `LocalPath::default()` (empty)
  when there is no home ("the shell cannot start then"); `Shell::title` matches the emulator's title against `""`
  (T3). `ShellId` / `ShellChoice::{Default, Id(ShellId)}` (C13), `LocalPath` in `TerminalState`, `Option<LocalPath>`
  for the home, `Option<&str>` for the title.
- **TM2 (M) – parked shells keyed by a process-wide number with `0` = none.** `TermSession::id: u64` from
  `ids::next_number()` (F66), `parked::park -> u64` ("never 0"), `end_parked` filtering `id != 0`, `TabTerminals::{park ->
  Vec<u64>, restore(…, parked: &[u64] /* 0: none */)}` (TB3). `ParkedShellId` and `Option<ParkedShellId>`.
- **TM3 (G) – the terminal layout as four bools and a ratio clamped twice.** `terminal::tab::TabTerminals { below: bool,
  hidden: bool, shell_tab: bool, ratio: f32, … }` (`visible` combines them, `area::show` decides the strip by
  `shell_tab && sessions < 2`); `drag_to` clamps the ratio to `0.05..0.95`, `restore` to `0.1..0.9`. A
  `TerminalLayout::{ShellTab, Docked { placement: Placement::{Below, Beside}, hidden: bool, share: PaneShare }}` (C29)
  and one `PaneShare` value type with its bounds (TB9 is the same for split views).
- **TM4 (M) – selection granularity as `1`, `2`, `3`.** `terminal::view::Gesture::select_by: u8` ("1 = cells, 2 = words, 3 =
  lines"), `unit_at(…, by: u8)` matching `3 => …, 2 => …, _ => …`, `press` computing it from the click count;
  `Unit = ((u64, usize), (u64, usize))`, `cell_at -> (usize, usize)`, `last_cell: (usize, usize)` (T7, T8). `SelectBy::{Cell,
  Word, Line}` with `from_clicks(n)`, and the term crate's `CellPos`/`LinePos`.
- **TM5 (S, K) – key identity by name text.** `terminal::input::reserved` matches `ks.key.as_str()` against `"~" | "^" | "°"
  | "dead_circumflex"`; `map_key` turns a function key into `K::F(f.name()[1..].parse())` (the number cut out of the name
  `"F5"`); `KeyAction::Page(bool)`. Keys from `filemar_ui_base::keys::Key` with `function_number()` (T11) and a
  `Key::DeadCircumflex`-like variant (U4), `Page(Direction)`.
- **TM6 (M) – a palette identified by its address.** `terminal::colors::Colors::key: usize` is `p as *const Palette as usize`
  ("cached rows are rebuilt when it changes"). A palette id or version (`Palette::id()`), like A36's `DragId`.
- **TM7 (O) – a shell's end as two atomic flags.** `terminal::io::IoShared { exited: AtomicBool, failed: AtomicBool }` (`failed`
  implies `exited`), read as `ended()`, `failed()`, `exited() = ended && !failed`, `started() = tx.is_some() || failed`. A
  `ShellState::{Running, Exited, Failed}` in one `AtomicU8` with `TryFrom`.
- **TM8 (G) – cell attributes tested by hand in the painter.** `terminal::{colors::Colors::resolve, rows, element}` test
  `cell.attrs & Cell::BOLD != 0`, `INVERSE`, `DIM`, `HIDDEN`, `SPACER`, `WIDE`, `UNDERLINE`, `STRIKE`, `ITALIC`. The
  term crate's `Attrs` and `Width` (T1) used here.

#### Preview and quick look (`preview`)

- **PV1 (K, S) – the preview format decided by extension strings in five places.** `preview::load` keeps `TEXT_EXTENSIONS`
  (a list), `syntax_of(ext)` matches `"json" | "jsonc"` and `"md" | "markdown"`, `highlight::style_of(ext)` has its own
  list (with `cc`, `dart`, `scala`, `r`, `pl`, `nix`, `vue`, … that `TEXT_EXTENSIONS` lacks, so they are known code but
  not known text), `load_file` tests `ext == "zip"` (other browsable archives get a hex dump) and `"csv" | "tsv"` with
  the separator by `ext == "tsv"`, and `filemar_platform::is_image_ext(&ext)` asks a sixth table; the extension itself is
  `to_ascii_lowercase()` text with `""` for none. One `PreviewFormat::{Image, Archive(ArchiveFormat), Table(Separator),
  Text(Syntax), Other}` made once from the item's `FileType` (A48, F63 is the same pattern for media), so a new
  extension is added in one table and every format is matched exhaustively.
- **PV2 (S, K) – the load re-parses the path and answers in text.** `preview::load::load(path: &Path, is_dir: bool, native:
  bool)` asks `kind_of(path).is_remote()` and `local_path(path)` (SV7) and returns `Loaded::Message(String)` for every
  refusal and error (`preview.server_folder`, `server_file_too_large`, `archive_item`, `not_regular_file`,
  `cannot_read_file` with the error formatted in); `formats::{folder, zip, hex}` do the same. `ItemPath` (or the list's
  `Item`) as the input and a `NoPreview::{ServerFolder, ServerFileTooLarge, InArchive, NotAFile, Unreadable(io::Error),
  FolderEmpty}` worded by the body.
- **PV3 (G) – targets, requests and sizes as tuples.** `preview::model::Preview { target: Option<(PathBuf, bool)>,
  results: Receiver<(u64, Loaded)> }`, `Request { id: u64, path, is_dir: bool, native: bool }`, `set_target(Option<(PathBuf,
  bool)>)` on `Preview`, `PreviewPane` and `QuickLook` (A60), `Loaded::Image { size: (u32, u32), original: Option<(u32,
  u32)> }`, `image_dimensions -> Option<(u32, u32)>`, `ImageView::press: Option<(Point, Point, bool)>`, `read_text ->
  Option<(String, bool)>`, `limit_lines -> (String, bool)`, `formats::folder` collecting `(bool, String, u64)`. `Item {
  path, kind }` (C4), `RequestId`, `PixelSize { width, height }`, `TextRead { text, truncated }`, `PreviewSource::{System,
  Own}` for `native`.
- **PV4 (G) – listing entries in the preview test raw attributes.** `preview::formats::folder` tests `meta.attrs &
  ATTR_DIRECTORY != 0` and `& ATTR_HIDDEN == 0` (F11) and keeps names as lossy `String`; `zip` reads
  `ArchiveEntry::is_dir` (F24).

#### Dialogs (`dialogs`)

- **DL1 (S, K) – one "Disconnect" for two kinds, the server sent as path text.** `dialogs::disconnect::DisconnectEvent::{Disconnect(PathBuf),
  Forget(String /* address */)}`: network drives send their mount path, connected servers `RemotePath { server, path:
  "/".into() }.to_path()`, which `remote_files::disconnect` parses back (SV7); remembered servers show `s.user.is_empty()`
  as "remembered" (F4). `DisconnectTarget::{NetworkDrive(LocalPath), Server(Server)}` and `Forget(ServerAddress)`.
- **DL2 (O, K) – scheme knowledge in the connect dialog.** `dialogs::connect_server::supported` maps every `Scheme` to its
  protocol name ("SMB", "WebDAV", …), `render` appends `[Sftp, Ftp, Ftps]` to the platform's schemes ("filemar handles
  these itself"), `parsed` decides "filemar's own connection" by `address.remote("").is_none()` (F4); `parsed -> Result<ServerAddress,
  String>` turns the parse's message id into text; `host_key: Option<(String, String)>` (algorithm, fingerprint), `drive:
  Option<char>`, `letters: Option<Vec<char>>`, `error: Option<String>`. `Scheme::{protocol_name(), connector() ->
  Connector::{Filemar, System}}`, `AddressError` (F4), `HostKey { algorithm, fingerprint }` (the remote crate's `Problem`
  has these fields already), a `DriveLetter` newtype, a typed connect error.
- **DL3 (M, K) – "is this Windows" read from the drive-letter capability for example texts.** `connect_server::new`,
  `sync_pair::new` and `saved_search::dialog::new` choose their placeholder (`\\server\share`, `C:\Users\me\…`) by
  `free_drive_letters().is_some()`. A platform answer for the path style of examples (`PathStyle::native()` exists in core
  for copied paths) instead of a side effect of another capability.
- **DL4 (S) – a pattern checked as a type and handed on as text.** `dialogs::pattern_select` builds `NamePatterns::new(text)`
  to count matches, then emits `PatternEvent::Apply { pattern: String, select: bool }` with the raw text, which the receiver
  parses again. `Apply { patterns: NamePatterns, mode: SelectMode::{Select, Deselect} }`.
- **DL5 (S) – tags edited by name text.** `dialogs::tag_edit::TagEditEvent::Done { old: Option<String>, name: String, color }`,
  `taken: Vec<String>`, `problem -> Option<&'static str>` (C18, A63); the swatch row is the same code as
  `tabs::group_name::swatches`. `TagId` (C43), a `TagNameError`, one `widgets::controls::palette_swatches` used by both.
- **DL6 (G, M) – a saved session identified by `(name, saved time)`.** `dialogs::tab_sessions::SessionKey = (String, i64)`
  because `SavedTabSession` has no id, next to the position-addressed `SessionAction` (A72); `renaming: Option<(usize,
  Entity<TextInput>, Subscription)>`; `OpenMode::ReplaceConfirmed` encodes "the user answered the question" as a fourth way
  to open. A `TabSessionId` on the stored session, a `Renaming { session, field, _sub }` struct, and the confirmation as
  dialog state instead of an open mode.
- **DL7 (S, G) – dialogs that store text the user typed and validate it separately.** `dialogs::sync_pair::SyncPairDialog { id:
  String /* empty: new */, editing: bool, preview: Preview::Done(Result<DryRun, String>) }`, `preview_text -> Option<(String,
  bool)>`; `dialogs::saved_search::dialog` checks dates with `search::parse_date` and sizes with `text.parse::<u64>()`
  (`size -> Result<Option<SizeLimit>, ()>`) but stores the text (F54), uses `is_remote(Path::new(text))` (F5), and
  `choices::date_range -> (DateMode, u32, Period, &str, &str)`; `problem` / `name_problem` return message ids (C18). The
  dialogs build the typed records (C17, F54) once the input is valid, `DialogMode::{New, Edit}` (A56), a typed
  `SavedSearchProblem` / `SyncPairProblem`, and a `DateInput` struct instead of the five-tuple.
- **DL8 (S) – a tooltip packed into one string and split again.** `dialogs::disk_usage::DiskUsage::map` builds
  `format!("{name}\n{size}")` and `tooltip_box` splits it with `text.lines()` into its two parts. Pass a `MapTip { name,
  size }`.
- **DL9 (M, G) – usage nodes as `u32` with `0` = root.** `dialogs::disk_usage::DiskUsage::current: u32`, `header` walking
  `chain.last().filter(|&&i| i != 0)` and naming `node == 0` by the root path, `tree.nodes[node as usize]`;
  `dialogs::treemap::{Cell::node: u32, hit -> Option<(u32, Option<u32>)>, area: [f32; 4]}` (F58, F61, F62).
  `NodeId`, `Option<NodeId>` for the parent, a `Hit { node, folder: Option<NodeId> }`, `Rect`.
- **DL10 (G, O) – permission bits as a raw `u32` handled in the dialog.** `dialogs::properties::details::permissions` loops over
  shifts `6, 3, 0` and bits `4, 2, 1`, builds `rwxr-xr-x (755)` by hand and flips `mask` bits; `ModeChange { known: Option<u32>,
  running: bool, next: Option<u32> }`, `answer(Result<u32, ()>)`, `PageMsg::Mode(Result<u32, String>)`, `Page::{toggle_mode(mask:
  u32), mode_answered(Result<u32, String>)}`. A `UnixMode` value type (in fs or platform, beside `FileDetails::mode`) with
  `Class::{Owner, Group, Others}`, `Right::{Read, Write, Execute}`, `has`, `toggled` and `Display`; `ModeChange` as
  `Idle | Sending { next: Option<UnixMode> }`; a typed error.
- **DL11 (G, M) – properties progress, pages and hashes with flags and numbers.** `properties::msg::{Msg::Total(FolderSize, bool),
  PageMsg::Contents(FolderSize, bool), PageMsg::HashProgress(u64, u64), PageMsg::Hash(u64, io::Result<String>), PageMsg::Tags(String)},
  Msg::Page(u64, …)}`, `Items { volumes: bool, total: Option<(FolderSize, bool)> }` (A31), `PageFacts::contents: Option<(FolderSize,
  bool)>`, `Hash::{Done(String), Failed(String)}` with the pasted hash compared by `eq_ignore_ascii_case(&hex)`,
  `Properties::step(delta: isize)` counting positions "0 = summary, 1.. = items" with `isize`. `Counted::{Running(FolderSize),
  Done(FolderSize)}`, `HashRun` / `PageGeneration` newtypes, `Digest` (F65) parsed from the pasted text, `ItemTags` (C43),
  `PageId::{Summary, Item(usize)}`.
- **DL12 (O) – folder size arithmetic and drive space written by hand.** `properties::read::add(FolderSize, FolderSize)`,
  the same four sums in `facts::size_rows`, `read_all` summing `DiskSpace { total, free }` field by field, `allocated > 0`
  as "known" (F64). `impl Add for FolderSize` / `Sum`, `Add for DiskSpace`, `Option<u64>` for the allocated size.
- **DL13 (K, S) – the properties workers re-parse paths and attributes.** `properties::read::{stat, read_all, read_page}` call
  `RemotePath::parse`, `is_remote`, `local_path`, test `attrs & ATTR_DIRECTORY` / `ATTR_LINK`, take the extension three
  ways (`path.extension()`, `remote.name().rsplit_once('.')`, `""` for folders) for `type_name`, and `facts::item` lists
  attribute names from `(ATTR_*, message id)` pairs; `rows::tag_line` parses the stored tag text and looks colors up by
  name with `tags::gray()` as fallback (the third copy, A73). `ItemPath` input (SV7), `ItemKind`/`Attrs` (F11), `FileType`
  (IC3), `ItemTags` (C43).

#### Settings window (`prefs`)

- **PF1 (S, M) – settings rows identified by translated text.** `prefs::rows::Rows::toggle_found_by` makes the switch's element
  id `format!("toggle-{label}")` from the translated label, `pages::os_switch` `format!("os-{label}")`; the section anchor is a
  message id turned into text (`rows.set_anchor(d.anchor().map(t))` in `view::page_column`) and compared with each heading's
  text (`Rows::heading`: `self.anchor.heading == Some(title)`), `Rows::filter: &str` uses `""` for "not searching". Ids
  from the setting itself (a `SettingId` / the field accessor's name), the anchor as `SettingsSection` (A29), and
  `Option<SearchText>`.
- **PF2 (S) – a translated sentence completed by string replacement.** `prefs::pages::os_switch` builds the error with
  `error.replacen("{}", e, 1)` on a translated text (bypassing `tf!` and its placeholder check), like FN1's chip label.
  `tf!` with the message id.
- **PF3 (O) – lists of enum values and their labels written beside the enum.** `prefs::pages::THEMES: [Theme; 11]` with
  `theme_name(Theme)`, `prefs::files::view` listing `SortKey` and `GroupBy` values by hand, `prefs::files::column_label(Column)`
  next to `filemar_view::rows::header`'s own column label match (two label tables for one enum), the language choice
  built from `Language::all()` with `""` for "system" (I1). `Theme::ALL`, `SortKey::ALL`, `GroupBy::ALL` (like
  `Column::ALL`, `DateStyle::ALL`) and one `label()` per enum, used by the settings and the list.
- **PF4 (G) – two-way choices stored as `bool`.** `prefs::files::files` offers `search_new_tab` as `[(false, "Current tab"),
  (true, "New tab")]`, `view` offers `sort.descending` as `(false, …), (true, …)`, `shell` offers `terminal_below` as
  `[(true, "Below the list"), (false, "Right of the list")]`; the settings store the bools (C29). `SearchResultsIn::{CurrentTab,
  NewTab}`, `Direction` (F20), `Placement` (TM3).
- **PF5 (O, G) – four list editors addressed by position, each written again.** `prefs::custom`, `prefs::custom_shells`,
  `prefs::folder_apps` keep `FIELDS: [(&str, fn(&mut T) -> &mut String); n]` and edit `s.tools.custom_commands.get_mut(i)` by
  index ("Typed changes name commands by position: they land before positions shift", so every reorder must
  `flush_typed` first); `prefs::parts::{custom::Fields = (usize, Vec<Entity<TextInput>>, Vec<Subscription>), folder_apps::Fields
  = (usize, Vec<[Entity<TextInput>; 3]>, Vec<Subscription>)}`, `custom::deleted: Option<(usize, CustomCommand)>`,
  `favorites::entries::Op::{Move(usize, usize), Remove(usize), Edit(usize), Show(usize, bool)}`, `parts::saved::remove(index)`.
  Ids on the entries (`CustomCommandId`, A41; `ShellId`, C13; `FolderAppId`; `FavoriteId`; `SavedSearchId`), typed
  fields (`ProgramCall`, C11), and one generic `ListEditor<T: Identified>` with undo used by all of them.
- **PF6 (S) – custom command placeholders as text in the settings page.** `prefs::custom::PLACEHOLDERS: [(&str, &str); 6]`
  lists `{path}`, `{paths}`, `{name}`, `{nameNoExt}`, `{ext}`, `{folder}` with their meaning, separately from core's
  expansion (C11). Core's `Placeholder` enum (C11) with `token()` and `meaning()`, listed from `Placeholder::ALL`.
- **PF7 (G, S) – settings workers answer with `Result<bool, String>` and positional tuples.** `prefs::msg::Msg::{Autostart(Result<bool,
  String>), DefaultFm(Result<bool, String>)}`, `BackupDone::{Read(Box<Settings>, PathBuf, Vec<String> /* values not read */),
  Imported(Box<Settings>, PathBuf, PathBuf), Failed(String)}`, `FavoritesDone::{Exported(PathBuf, usize), Failed(String)}`,
  `parts::backup::Replace(Box<Settings>, PathBuf, Vec<String>)`, `message: Option<(String, bool)>` in backup and
  favorites; `parts::os_switch::OsSwitch { enabled: Option<bool>, error: Option<String>, failed: bool, wrap: fn(Result<bool,
  String>) -> Msg }`. Named records (`Imported { settings, from, kept_copy }`), the store's typed `Report` for dropped
  values (U6), `Notice` (A18), `Msg::Os(OsSetting::{Autostart, DefaultFileManager}, Result<bool, PlatformFailure>)`, and an
  `OsSwitchState::{Reading, Known(bool), Changing, Failed { known: Option<bool>, error }}`.
- **PF8 (S, K) – keys described as literals and classified by their name.** `prefs::shortcuts::other_keys` writes `"Alt |
  F10"`, `"Shift+F10"`, `"Tab"`, `"Esc"`, `"A … Z"`; `parts::shortcuts::is_typing_key` decides "types text" by
  `key.name().len() == 1 && is_ascii_alphanumeric`; `Editor::refused: Option<(Cmd, String)>`; `assign` writes
  `notation().unwrap_or_default()` (`""` = no shortcut, A13). Labels from `KeyboardShortcut`/`Key` (U4) and A14's `FixedKey`,
  `Key::types_text()`, a `Refusal::{TypingKey, Fixed(FixedKey)}` worded on the page, `Binding::{Default, None, Custom(…)}`.
- **PF9 (O) – tag names checked and swatches drawn in more places.** `prefs::parts::tags::TagsPage::commit` repeats the name
  check of `dialogs::tag_edit::problem` and `side_rename::check_rename` (`invalid_name(..).or(taken)`), keys its state by
  tag name (`names: HashMap<String, …>`, `problems`, `deleting: Option<String>`, `recolor(tag: &str)`), and `prefs::tags`
  and `prefs::groups` draw the palette swatch row a third and fourth time (DL5). One `TagName::validate(&list)` in core,
  `TagId` keys (C43), one swatch widget.
- **PF10 (O) – "Window n" labels and window lists built a third time.** `prefs::groups::{window_label, move_menu}` build
  `tf!("common.window", n + 1)` and `Vec<(WindowRef, String, String)>` as `window_list::Windows::{others,
  others_with_peers}` do (SV15). One `OtherWindow` list made by the window registry.
- **PF11 (M, K) – OS and paths in the settings pages.** `prefs::cloud_rsync::rows` uses `free_drive_letters().is_some()` as
  "Windows" to pick the help text (DL3), formats `format!("{} → {}", pair.local, pair.remote)` (SB4) and writes the rsync
  program as text (SY1); `prefs::cloud::Account { folders: Vec<String> }` and the account row's label indented with
  `format!("    {}", …)`; `prefs::backup` names `BEFORE_IMPORT = "settings.before-import.toml"` and
  `EXPORT_NAME`, `favorites::transfer` `"filemar-favorites.txt"` (A1, SV5); `prefs::files::sliders` uses the unit literal
  `" px"`; `updates::mb` formats megabytes itself next to `format::size_human`.
- **PF12 (M) – the views' setting choices by position with a sentinel.** `prefs::view_rows::ViewRows::choice(…, current:
  Option<usize>, options: &[&str], set: SetChoice)` maps `None` to `usize::MAX` and hands indices to the view crates
  (`filemar_view::settings_rows::SettingsRows`). A typed choice (`SettingsRows::choice<T: Choice>` with `T::ALL` and
  `label()`), so a view's enum is chosen by value.

#### Shared controls (`widgets`)

- **WG1 (S) – drop-downs and menu buttons identified by text keys.** `dropdown::DropdownSlot { open: Option<(SharedString,
  Entity<PopupMenu>, Subscription)> }` and `OpenMenu::menu_for(key: &str)` tell the open menu by a string the caller
  makes up: `"drive"`, `"date_mode"`, `"period"`, `if max { "max_unit" } else { "min_unit" }`, `"groups-window"`,
  `format!("move-{gid}")`, `format!("session-{i}")`, and in `prefs::rows` the *translated label* of the setting
  (`label.to_owned()`), so two settings with the same label share one menu. A generic `DropdownSlot<K: PartialEq + Clone>`
  keyed by each owner's own enum (`SavedSearchMenu::{MinUnit, MaxUnit, DateMode, Period}`, `GroupsMenu::{Window,
  Move(GroupId)}`, `SessionMenu::More(SessionId)`, `SettingId` in the settings); the element id is derived from the key.
- **WG2 (S) – selectable labels told apart by text ids.** `selectable::Selectable { active: Option<(SharedString,
  SharedString, Range<usize>)>, anchor: Option<usize> }`: the label id is a string (`"hash"`, the field names of the
  property rows, `format!("op-errors-{id}")`), the selection an anonymous triple, and `anchor` lives beside it although
  it only means something while `active` is set. `Selectable<K: PartialEq + Clone>` with the owner's label key
  (`PropertyField`, `OpErrorsOf(OpId)`), and `Option<Selection { label: K, text, range, anchor: Option<usize> }>`.
- **WG3 (S, K) – GPUI key contexts as string literals, tested by substring.** `"Button"`, `"Toggle"`, `"Dialog"`
  (`focus`), `"TextInput"` (`text_input::element`), `"Menu"`, `"Terminal"`, `"JobsView"`, `"Window"`, `"Sidebar"`,
  `"FileList"` are written where they are set; `focus::has_context(window, name: &str)` and `app::keyboard` (`c.contains(
  "TextInput")`) look them up again by text; `focus::Control` picks the context with `if self.kind == Kind::Button {
  BUTTON } else { TOGGLE }`. One `KeyContext` enum with `as_str()` (the GPUI boundary) and `KeyContext::is_active(window)`;
  `Kind::context()` on the control kind.
- **WG4 (K, G) – a menu entry is a bag of flags.** `menu::entry::MenuEntry::Item { checked: Option<bool>, partial: bool,
  enabled: bool, note: bool, bold: bool, indent: bool, current: bool, … }`: `note` is only valid with `enabled == false`,
  `partial` only with `checked == Some(false)` (`partly_checked` sets both), `current` and `checked` are two ways of
  marking one entry; the view hands the flags on as an anonymous `(bool, bool, bool, bool)` tuple (`row_of`), and
  `shallow_copy` copies every field by hand instead of `Clone`. A `Check::{None, Off, On, Partial}` mark column, an
  `ItemRole::{Action { enabled }, Note}`, an `Emphasis::{Normal, Default, Current}`, and `#[derive(Clone)]` on the entry
  (the actions are `Rc`).
- **WG5 (S, O) – the right column of a menu row is free text named "shortcut".** `MenuEntry::shortcut(text: Option<String>)`
  takes `keymap::shortcut_label(..)` output in nine places, a `find_box` scope shortcut, and in `app::navigator` a folder
  *path* (`path.to_string_lossy()`). A `Hint::{Shortcut(KeyboardShortcut), Path(LocalPath)}` (or `Place`) formatted when
  the row is drawn; `Command`'s entry builder adds the shortcut itself (TL1).
- **WG6 (G, K) – the menu's position in the menu tree as two bools; directions as bool.** `popup::PopupMenu { is_sub: bool,
  neighbors: bool }` (Right is passed on `if self.is_sub || self.neighbors`, Esc is decided by checking them in turn),
  `MenuEvent::Neighbor(bool)` (`true` = right). A `MenuRole::{Popup, BarMenu, Submenu { of_bar: bool }}` (or
  `Submenu(Box<MenuRole>)`) with the key rules as its methods, and `Neighbor(Side::{Left, Right})`.
- **WG7 (G) – direction and step flags of the small widgets.** `wheel_zoom::ctrl_wheel(step: impl Fn(bool, …))` (`true` =
  larger, A8/C29 `ZoomStep`), `focus::cycle(back: bool, …)` (→ `Direction` F20), `text_input::keys::KeyAction::Undo {
  redo: bool }` and `buffer::EditBuffer::undo(redo: bool)` (→ `HistoryStep::{Undo, Redo}`), `KeyAction::{Caret, Lines} {
  extend: bool }` (→ `CaretMove::{Move, Extend}`).
- **WG8 (G) – byte offsets and UTF-16 offsets are the same `usize`.** `text_input::buffer::EditBuffer` converts with
  `offset_from_utf16(usize) -> usize`, `offset_to_utf16`, `range_{to,from}_utf16(&Range<usize>)`; `compose(range,
  text, caret: Option<&Range<usize>>)` takes bytes and UTF-16 units in one signature, told apart only by the doc
  comment. `ByteOffset` and `Utf16Offset` newtypes (ranges of them), converted only in `ime` (the platform boundary).
- **WG9 (K, M) – a field's shape is `Option<Area>`, matched in six places; a reveal sentinel.** `TextInput { area:
  Option<Area> }` is checked in `paste` (line breaks), `index_at`, `apply` (`Lines` without area does nothing),
  `ime::bounds_for_range`, `ime::character_index_for_point`, `element::render`, and `area_element` takes it with
  `expect("a multi-line field")`; `Area::revealed: (usize, usize)` starts as `(usize::MAX, 0)` to mean "nothing revealed
  yet". A `Shape::{Line(Painted), Area(Area)}` with `index_at`, `bounds_for`, `clean_paste` as its methods, and
  `Option<Revealed { caret, len }>`.
- **WG10 (G) – the rename mode of a field is `Option<bool>`.** `TextInput { name_is_dir: Option<bool> }` and
  `set_name(name, is_dir: bool, …)` hand a bool on to `filemar_fs::path::rename_selection(text, is_dir, …)`. The item's
  kind (`ItemKind`, F11) as `Option<RenameOf>`; `rename_selection` takes the kind.
- **WG11 (G, S) – number widgets on raw `i64` with hand-made plural units.** `slider::Slider::new(value: i64, min, max,
  step, suffix)` and `set_suffixes(one, other)` choose the unit with `if value == 1` (bypassing `tn!` and the
  language's plural rules), `SliderEvent::Committed(i64)` and `number_field::NumberEvent::Changed(i64)` hand the caller
  a bare number that it converts back into the setting's type. A `Bounded` value type (`range`, `step`, `snap`) shared
  by both widgets, generic over the setting's newtype (`Pixels`, `RowCount`, `Days`, …), and the unit as a plural
  message id formatted with `tn!`.
- **WG12 (O) – choice rows as `(value, label)` tuples written by every caller.** `controls::radio_group`,
  `controls::chip_group` and `dropdown::choice_entries` take `&[(T, &str)]` / `&[(T, SharedString)]`, so each caller
  lists the enum's values and labels again (PF3); element ids are `format!("{id}-{i}")` from a text id and a position.
  A `Choice` trait (`ALL`, `label()`) on the enums, and `radio_group::<T: Choice>(value, on_pick)`.
- **WG13 (O) – color rules repeated in the controls.** The selection tint (`p.accent` with `a = 0.35`) is built in
  `selectable::label`, `text_input::element` and `text_input::area_element`; `menu::view::header` computes the luma
  of a chip color with literal weights and picks `0x1A1A1A` or white – the same rule as `tabs::paint::chip` (TB13),
  `filemar_view::marks` and `filemar-view-library`'s theme, each with its own threshold (0.65, 165/255, 0.6);
  `controls::{error_color, warn_color, good_color}` are three functions for one concept. `Palette::selection_tint()`,
  `Rgb::text_on()` once in the UI base, and a `Tone::{Error, Warning, Success}` with `color(p)`.

### filemar-view-timeline

Read completely (model, lib, sync, scan, frame, zoom, glide, axis, detail, input, list_view, paint, plaque, tips, spot,
live, scenery, fx, theme). The model (`TimeUnit`, `Skyline`, `Tower`, `Group`, `Run`) is clean; the findings are the
class rank, the index spaces, the orientation flag and the date source.

- **TI1 (M, K) – the stacking class is a `u8` rank decoded in three places.** `sync::class` makes `0` for folders
  (`tm::FOLDER_RANK`) and `position in FileClass::ALL + 1` for files; `detail::paint_segment_detail` decodes it again
  with `class.checked_sub(1).and_then(|k| FileClass::ALL.get(k))`; `paint`, `live` test `class == tm::FOLDER_RANK`;
  `theme::segment(rank)` matches the numbers `1 => code, 2 => documents, … 7 => binaries` with comments, so a new or
  reordered `FileClass` silently swaps colors. `Skyline::{classes, Run::class}`, `SkyColors::segments: [Rgba; 9]` and
  `paint_segment_detail((item, class): (ItemIx, u8))` carry the number. A `StackClass::{Folder, File(FileClass)}` with
  `Ord` (folders at the bottom), `color(dark)` as an exhaustive `match` on `FileClass`, and `is_picture()`.
- **TI2 (G) – three index spaces as `usize`/`u32`.** Rows of the shown list (`Skyline::order: Vec<u32>`,
  `weigh(Fn(u32))`, `row_under -> Option<usize>`), positions in the skyline's order (`Hit::Segment(usize)`, `Hit::Cut {
  pos }`, `Skyline::{position, segment_at, tower_of(pos: usize)}`, `spot.lit` and `recent.by_pos` indexed by position)
  and tower indices (`Hit::Gap(usize)`, `Hit::Cut { tower }`, `Effects::glow_tower: Option<usize>`, `stand(i: usize)`)
  are all bare integers, and the ranges are `(u32, u32)` pairs (`Tower::runs`, `Group::towers`). `Row` (V5), `SkyPos`
  and `TowerIx` newtypes with `Range<…>` fields.
- **TI3 (M) – `u32::MAX` = "not shown" in the item → position map.** `Order::item_pos: ItemVec<u32>` filled with
  `u32::MAX` and checked by `pos_of` with `filter(|&&p| p != u32::MAX)`. `ItemVec<Option<SkyPos>>`.
- **TI4 (G, K) – the orientation is a bool, branched in more than twenty places.** `TimelinePrefs::vertical: bool` (a
  stored setting), `Frame::vertical` chosen in `point`, `uv`, `along`, `start`, `end`, `sky_depth`, `Timeline::{offset,
  set_offset}`, `glide::show_tower` (scroll max), `input::{drag_scroll, wheel}` (scroll delta), the key map
  `match (Key::of(ks), vertical)`, gradient angles (`if f.vertical { 270.0 } else { 180.0 }`, `(180.0, 270.0)` vs
  `(90.0, 180.0)`) in `paint`, `fx` and `scenery`, the label placement in `axis` and `plaque`. The metro view already
  has an `Orientation`: one shared `Orientation::{Horizontal, Vertical}` stored in the settings, with `along(V2)`,
  `vec(along)`, `arrow_step(Key) -> Option<(Axis, Step)>`, `sky_angle()` on it, so `Frame` asks the type instead of
  branching.
- **TI5 (K) – the date shown is a `SortKey` narrowed with a fallback.** `Timeline::source -> SortKey` keeps
  `Created | Accessed | Changed` and maps everything else to `Modified`; `sync::time` matches the `SortKey` again to read
  the field, `status_line` maps the `SortKey` to a `Column` for the label, and `if t > 0 { t } else { it.modified }`
  replaces an unknown date (F12). The calendar view has `DateKind` for the same thing: `DateKind::of_sort(SortKey) ->
  Option<DateKind>`, `DateKind::column()`, the listing's `time(item, DateKind) -> Option<Timestamp>`.
- **TI6 (G, S) – Unix seconds as `i64` through the whole view.** `model::{fitting(first: i64, last: i64), shape(&[i64]),
  floor, next, label, count, is_rest}`, `Tower::start: i64`, `Hit::Label(i64, i64)`, `Scale::pending_anchor: Option<(i64,
  f32)>`, `Towers::{times: Vec<i64>, span: (i64, i64), sorted}`, `AxisLabels::labels: Vec<(Rect, i64, i64)>`,
  `live::{Fall, Flight}::time`, `PlaqueCache::key: Option<(i64, i64, u64)>`; `scenery::recent` computes "now" from
  `SystemTime` by hand next to `listing::unix_now()` in `tips`; `calendar::start_of_day` falls back to `0` (the epoch).
  `Timestamp` (F12) and a `TimeSpan { start, end }`.
- **TI7 (K) – a label's unit is recovered from its time range.** `Hit::Label(from, to)` carries two times;
  `plaque::summary` decides the unit with `if next_unit(from, unit) == to { unit } else { unit.coarser() }` and
  `paint_plaque` the "coarse" flag the same way. A `UnitSpan { start: Timestamp, unit: TimeUnit }` (end derived) carried
  by the label and the hit; `model::label(start, unit, major: bool, …)` takes a `LabelRow::{Minor, Major}`.
- **TI8 (G) – the time travel's kind as `bool`, `Option<bool>` and `f32` sign.** `sync::setup -> Option<bool>`
  (`Some(true)` new folder, `Some(false)` new unit), `pending_travel -> Option<bool>`, `Effects::pending: Option<bool>`
  merged with `new_folder || pending == Some(true)`, `travel(…, new_folder: bool, …)`, `Travel::strong: bool`,
  `.or(turned.then_some(false))`; `Streaks::dir: f32` and `rush(dir: f32, …)` use the sign for the direction. A
  `Travel::{NewFolder, NewUnit}` with `strength()`, and `Direction` (F20).
- **TI9 (G) – key moves as an `(i64, i64)` pair with sentinels.** `input::key_pressed` maps keys to `(along, across)`
  with `(i64::MIN / 2, 0)` for Home and `(i64::MAX / 2, 0)` for End, then branches on `across != 0`. A `TowerMove::{Along
  (isize), Across(isize), First, Last}`, made by the orientation (TI4).
- **TI10 (G) – a press's target spread over fields.** `input::Press { hit: Option<Hit>, on_bar: bool, command: bool,
  view: u64, placed: u64, … }`: `on_bar` and `hit` exclude each other, `view`/`placed` are raw stamps. A
  `PressOn::{ScrollBar, Hit(Hit), Sky}`, the view's `ViewStamp` and a `TowersBuild` newtype for `placed`.
- **TI11 (S, K) – the spotlight's kind as `folder: bool` plus an extension string.** `spot::SpotKey::Kind { folder:
  bool, ext: String, placed }` uses `String::new()` for folders and compares `ext.to_lowercase()` with
  `eq_ignore_ascii_case`. `SpotKind::{Folder, Extension(Ext)}` with a case-folded `Ext` value type (F11's item kind and
  the listing's extension).
- **TI12 (M, G) – packed tooltip keys and tuple caches.** `tips::mark_tip` packs `kind << 56 | (placed & 0xFF_FFFF) <<
  32 | i` with `kind` `1` (gap) or `2` (cut), and `list_view::tip` sends `("timeline_tip", key as usize)` (V13);
  `live::changes` finds renames with the anonymous key `(i64, u64, bool)` (time, size, folder); `live::Live::{grows:
  Vec<(ItemRef, f64)>, drop_hint: Option<(ItemRef, f64)>}`, `scenery::Recent::key: Option<(u64, i64)>`,
  `scan::ScanState` keyed by `(u64, u64)` (load, refresh) and `set_folders(key: (u64, u64))`, `Towers::items_built:
  Option<(ViewStamp, u64, SortKey)>`, `Scale::scaled_for: Option<(PathBuf, TimeUnit)>` (a folder as `PathBuf`, V3),
  `InputState::range: Option<(f32, f32)>`, `Stand::mark() -> (f32, f32)`, `Frame::{uv, lane_range}`,
  `scenery::paint_window((halo, corner): (bool, bool))`. A `TipId::{Gap(TowerIx), Cut(TowerIx)}`, an `ItemFingerprint
  { time, size, kind }`, named key structs (`ScanKey { load, refresh }`), `Place`, and `Span { lo, hi }` for lane
  ranges.
- **TI13 (S) – ids and literals shared by text.** `ViewId("timeline")`, `ModeId::new("Timeline")` with `part: 1`,
  `ViewCmd::new("timeline_vertical")` and the keymap key `"TimelineVertical"` (V1, V2); the tooltip and plaque separator
  `"  ·  "` written five times (MT8); `folder_color` converts the folder color by hand (`rgb.0 as f32 / 255.0`, C45);
  `SkyColors::on_segment` is a fourth luminance rule (WG13); `live::hash` and `fx::hash` are two different hash
  functions for the same purpose; `scan` calls `filemar_platform::current().dir_reader()` directly (LB5) and maps scanned
  folders back by name (`folder_nodes: HashMap<OsString, u32>`, a `NodeId` F58).

### filemar-view-fps

Read completely (model: room, layout, plan, ray, walk, weapon, settings; lib, level, steer, keys, input, act,
weapons, pack, live, panels, automap, hud, labels, art, pixels, render, world, paint, settings, list_view, theme).
`Opening`, `Cell`, `DoorKind`, `Weapon`, `Action`, `Overlay`, `Then` and `Placement` are good sum types; the findings are
the numbers and strings stored or passed beside them.

- **FP1 (M, K) – the zone of a file is a `u8` art index, decoded by three number tables.** `level::build_room` makes
  `(item, art::class_index(class) as u8)`, `model::layout::{Spot, Sign}::zone: u8`, `zone_order` counts in `[0u32; 256]`,
  `level` counts in `[0usize; 8]`; `labels::zone_name(zone)` matches `0 => documents, 1 => code, … 6 => programs`,
  `automap::zone_color(zone)` matches `0 … 6` to colors, `live::Ghost::art: u8`, `render::SpriteDraw::art: u8`,
  `art::Art::sprites: [Tex; 8]` and `pixels::SPRITES: [[&str; 16]; 8]` are ordered by the same index (V14), so a change
  of `FileClass` silently renames zones and recolors dots. `FileClass` itself as the zone, with `zone_name()`,
  `map_color()` and the sprite looked up by an exhaustive `match`.
- **FP2 (M) – room cells stored as `u16` with two sentinels.** `model::room::Room::cells: Vec<u16>` holds a door index,
  `WALL = u16::MAX` or `FLOOR = u16::MAX - 1`; `Room::set(x, y, v: u16)` is called with those constants by `layout`,
  `cell()` decodes them back into the `Cell` enum that already exists. `Vec<Cell>` with `Cell::Door(DoorIx)`.
- **FP3 (G) – door, wing and spot indices as `u16`/`usize` mixed.** `Cell::Door(u16)`, `Target::Door(u16)`,
  `render::Aim::Door(u16)`, `automap_click -> Option<u16>` (stored as `usize` in `hud.rows` and cast back),
  `Placement::Arrive(usize)`, `Level::{door_kind(d: usize), door_then(d: usize)}`, `aimed == Some(Target::Door(d as
  u16))`; wings are `u16` with `0` = the hall (`if self.wing == 0`, `wing as usize >= plan.wings.len()`), in
  `Opening::Wing(u16)`, `Then::Wing(u16)`, `Wing::{parent: Option<u16>, children: Vec<u16>}`, `Level::arrival ->
  Option<(u16, usize)>`; `Room::{door_of, spot_of} -> Option<usize>`; `render::Aim::Sprite(usize)` is an index into
  this frame's sorted sprite list. `DoorIx`, `WingId` (with `WingId::HALL`), `SpotIx` and `SpriteIx` newtypes.
- **FP4 (M) – panel buttons as `usize::MAX` sentinels in the row list.** `panels::{DROP_COPY = usize::MAX - 2,
  DROP_MOVE = usize::MAX - 1, LET_GO = usize::MAX}` share `hud::Hits::rows: Vec<(Rect, usize)>` with list rows and
  automap doors and are matched in `panel_click`. A `PanelHit::{Row(usize), Door(DoorIx), DropCopy, DropMove, LetGo}`.
- **FP5 (S) – key bindings stored and compared as GPUI key-name text.** `model::settings::FpsKeys` keeps fifteen
  `String` fields (`"w"`, `"tab"`, `"/"`, `"backspace"`); `action(key: &str)` compares `eq_ignore_ascii_case` on every
  key press and hard-codes `"up" | "down" | "left" | "right"`; `get`/`set` repeat the fifteen-arm match twice;
  `Weapon::of_key(key: &str)` parses `"1"`–`"4"`; `settings::keys` offers `filemar_ui_base::keys::BINDABLE: &[&str]` with
  `""` as "unbound"; `hud::key_label` makes the shown label by upper-casing the first character with a literal list of
  punctuation, and `panels` writes `"Shift+{key}"` and `"Del"` by hand. The ui-base `Key` (U4) parsed once at the
  settings boundary, `FpsKeys` as one `Key` per `Action` (an `Action`-indexed table), `Key::label()` for display,
  `Key::digit()` for the weapon keys.
- **FP6 (M, G) – held actions as a raw `u32` bit set.** `steer::Steering::held: u32` with `keys_bit(a) = 1 <<
  position in Action::ALL` (falling back to bit `31`), cleared with `held = 0` in six places and passed as `&mut u32`
  to `FpsHud::open`. An `ActionSet` (enum set) with `insert`, `remove`, `clear`, `contains`.
- **FP7 (M, G) – sprite looks as bit flags with an exclusive pair.** `render::{TAGGED = 1, AIMED = 2, HIDDEN = 4,
  RECENT = 8, OLD = 16}` in `SpriteDraw::look: u8`, tested with `look & X != 0` in `render`, `labels`, `live`
  (`look: render::OLD` for a ghost); `RECENT` and `OLD` exclude each other. A `SpriteLook { tagged, aimed, hidden, age:
  FileAge }` with `FileAge::{Recent, Normal, Old}`.
- **FP8 (K, M) – file age decided in three places from raw seconds.** `paint::build_draws` (`today - it.modified`
  against `RECENT_SECS`/`OLD_SECS`), `level::light` (`LIGHT_AGE: [(i64, f32); 3]` with `(0, 0.7)` as the catch-all row,
  indexed `ages[0]`, `ages[1]`, `ages[2]`) and the timeline's lit windows each compute "now" from `SystemTime` by hand.
  One `FileAge::of(modified: Timestamp, now)` (F12) and a typed `LightBand` table.
- **FP9 (G) – poses and door directions as tuples and integers.** `Room::spawn: (f32, f32, f32)`, `set_spawn`,
  `view_of -> (f32, f32, f32)`, `Glide { from: (f32, f32, f32), to }`, `Glide::at -> ((f32, f32, f32), bool)`,
  `Steering::walk_to((x, y, angle))`; `Door { nx: i32, ny: i32 }` (always one of four unit vectors, matched as
  `(1, _)`, `(-1, _)` in `automap` and tested `d.ny != 0`), `gallery_slots -> Vec<(i32, i32, i32, i32)>`,
  `file_slots -> Vec<(i32, i32)>`. A `Pose { x, y, angle }`, a `Facing::{North, South, East, West}` with `normal()` and
  `angle()`, a `CellPos { x, y }`.
- **FP10 (M) – room themes as `usize` constants.** `art::{THEMES = 5, STONE = 0, BRICK, TECH, WOOD, STEEL}`,
  `theme_of -> usize`, `Level::theme: usize`, `render::Scene::theme: usize` indexing `walls`, `floors`, `ceilings`;
  `Scene::weapon: Option<usize>` (a `Weapon::index`) indexing `Art::weapons: [Tex; 4]`; `tf::CROSSHAIR[match size {
  Small => 0, … }]`. A `RoomTheme` enum with its textures, `Weapon` used directly, `CrosshairSize::arm()`.
- **FP11 (G) – second tasks and drop modes as bools.** `fire_weapon(…, second: bool)`, `beam(second)`,
  `input::second_task -> bool`, `act::select(…, area: bool, …)`, `Pack::{pick_up(…, moving: bool), drop(…, moving:
  bool)}` turned into `OpKind` inside, the `DROP` command's `c.arg != 0` (keymap keys `"FpsDrop(false)"` /
  `"FpsDrop(true)"`, CA5), `Synced::new_folder: bool`, `Overlay` toggled by comparing `std::mem::discriminant`.
  `Task::{Primary, Second}`, `OpKind::{Copy, Move}` passed through, a typed command argument (V1).
- **FP12 (G, S) – folders as `PathBuf` and found again by name.** `Level::{folder: PathBuf, came_from:
  Option<PathBuf>}` (reset with `PathBuf::new()` as "no folder" in `enter`), `arrival` looks the subfolder up by
  `from.file_name()` against `os_name`; `Then::Enter(PathBuf)`; `Pack::inventory: Vec<PathBuf>` with `from_read_only:
  bool` beside it; `FpsHud::visited: Vec<PathBuf>` (depth by `components().count()`), `Hits::{crumbs, places}:
  Vec<(Rect, PathBuf)>`, `hud::chain` walks parents with `Place::parent_of(path, true, rules)` capped at 32. `Place`
  (F1, V3), `Option<Place>` for the shown folder, `ItemPath`s with their source place's capabilities.
- **FP13 (O) – the subfolder entry-count scan written twice.** `live::Counts::{scan, set, count}` and the timeline's
  `scan::{scan, set_folders, folder_count}` are the same code (one level deep, `Limits { levels: 1, … }`, names mapped
  to `u32` node indices, `NodeKind::Folder { read: true }`), each calling `filemar_platform::current().dir_reader()`
  directly (LB5). One `SubfolderCounts` part in `filemar-view` (keyed by `ItemIx` or `NamedRef`, F58 `NodeId`) used by
  both views.
- **FP14 (S, G) – text and tuples in the overlays.** `labels::label_colors -> (Rgba, Rgba, Rgba)`, `weapons::texts ->
  (&str, &str)`, `Arms::beam: Option<(f64, Then)>`, `FpsHud::toast: Option<(String, f64)>`, `input::Look::drag:
  Option<(V2, f32)>`, `live::Live::spawned: Vec<(u64, f64)>` (name hashes), `Level::built: Option<(ViewStamp, u64,
  u16)>` compared by `.0`, `.1`, `.2`; the separator `"  ·  "` (MT8); `model::settings::FpsSettings::{fov: u16,
  mouse_speed: u8}` with the range `1..=10` clamped again in `steer::turn_by` and the choices built as `(n,
  n.to_string())`; `ViewId("fps")`, `ModeId::new("Fps")`, `part: 1`, the commands' text ids (V1, V2); `act::leave_view`
  falls back with `back_to.filter(|&m| m != MODE).unwrap_or(ModeId::DETAILS)`. Named structs (`LabelColors`, `Toast`,
  `BuiltFor`), a `Fov` enum and a `MouseSpeed` bounded newtype.

### filemar-view-plat

Read completely (model: level, terrain, body, bell, house, kind, reach, sign, settings; lib, course, stacks, thumbs,
player, auto, camera, keys, input, act, backpack, trash, live, hud, panels, map, labels, bubble, render, sprites,
houses, ground, backdrop, bells, art, pixels, kind, paint, settings, list_view, theme). `Sign`, `FloorKind`, `Family`,
`Act`, `Overlay`, `Then`, `Problem` and `Style` are good sum types; the findings are the numbers, bit masks and text
beside them, and the code shared with the first-person view by copy.

- **PL1 (O) – the platformer and the first-person view share a dozen modules by copy.** `hud::{chain, key_label}`
  (fps: `hud::{chain, key_label}`, with different depth caps 64 and 32), the toast (`Option<(String, f64)>`), the visited
  folders (`visit`, `VISITED_MAX`), the breadcrumb painter (`paint_crumbs`, `" › "`), `labels::{plate, label_colors}`,
  the panel frame and the finder list panel (`panel_frame`, `paint_list`, `choose`, `STYLE: FinderStyle`), the
  carried files (`backpack::Backpack { carried: Vec<PathBuf>, from_read_only }` = fps `pack::Pack`), the drop buttons with
  `usize::MAX` sentinels (PL4 = FP4), the key bindings (`PlatKeys` = `FpsKeys`, PL5 = FP5), the held-action bit sets
  (`player::keys_bit` = `steer::keys_bit`), the settings rows for keys (`settings::keys` with `BINDABLE`), the age
  thresholds (`RECENT_SECS`, `OLD_SECS`), `rgb(Rgba) -> u32`, `Canvas { w, h, px }` with `bgra()` and `upload()`, the
  subfolder scan (FP13), `act::Leave` falling back to `ModeId::DETAILS`. One shared "explore view" kit in
  `filemar-view` (the views may not depend on each other): `KeyBindings<A>`, `ActionSet<A>`, `Carried`, `Breadcrumbs`,
  `Toast`, `Visited`, `Plate`, `PanelHit`, `FileAge`, `PixelCanvas`, `SubfolderCounts`, each written once with its types.
- **PL2 (M, K) – the picture of an item carries the domain kind, as numbers and colors.** `render::Pic::{File(u8),
  Critter(u32), Door, Gate, Portal, Loop}`: a file's kind is the art index of its `FileClass` (`Pic::File(class_index as
  u8)`), `thumbs::IMAGE: u8 = 2` is "the image class's art index" compared with `Pic::File(IMAGE)`; a critter's *kind*
  (empty file, broken link, duplicate) is only its color (`EMPTY_FILE`, `BROKEN_LINK`, `DUPLICATE` as `u32`); domain
  decisions read the picture (`act::drop` asks `stage.pic(h) == Pic::Gate` whether a house is locked, `bubble` picks
  the hint by `Pic::Critter(_)`); `map::kind_look(art: u8) -> (Rgba, u8)` matches `0 … 6` to colors and a shape number
  `0 square, 1 circle, 2 diamond`; `sprites::sprites() -> &[Tex; 8]` is ordered by the same index (V14, FP1). An
  `Exhibit::{File(FileClass), Problem(Problem::{EmptyFile, BrokenLink, Duplicate}), House(HouseKind::{Door, Gate, Portal,
  Loop})}` decided once from the item's facts, with `color()`, `sprite()`, `mark_shape() -> MarkShape` on it.
- **PL3 (M, G) – object looks as bit flags, a negative ring time and pose numbers.** `render::{TAGGED, AT, HIDDEN,
  RECENT, OLD, STACK}` in `ObjDraw::look: u8` (FP7), `ObjDraw::ring: f32` with `-1.0` = "hangs still"; the character's
  frame is a `usize` from `art::{STANDING = 0, BLINKING = 1, RUNNING = 2, IN_AIR = 6, INTERACTING = 7}` plus `walked %
  4`, `PlayerControl::pose: Option<(f64, bool)>` (`true` = tag pose). An `ObjLook` struct with `FileAge` (FP8),
  `Option<RingAge>`, and a `CharacterFrame::{Standing, Blinking, Running(u8), InAir, Interacting}` with its index into
  `Art::frames`.
- **PL4 (M) – panel rows mean three things through one `usize`.** `hud::Hits::rows: Vec<(Rect, usize)>` holds list rows,
  backpack buttons (`panels::{THROW_AWAY = usize::MAX - 3, DROP_COPY, DROP_MOVE, LET_GO = usize::MAX}`) and, in the
  overview, item indices (`item.as_usize()` decoded with `ItemIx::from_usize`). A `PanelHit::{Row(usize), Item(ItemIx),
  ThrowAway, DropCopy, DropMove, LetGo}` (FP4).
- **PL5 (S) – key bindings as text (FP5).** `model::settings::PlatKeys` with sixteen `String` fields, `get`/`set`
  matches written twice, `action(key: &str)` with `"left" | "right" | "up"` literals; `keys::key_pressed` decides
  type-ahead from `ks.key_char` text and the absence of an action.
- **PL6 (M, G) – size classes and sort groups as small integers.** `model::terrain::{CLASS_LIMITS: [u64; 4], TOP_CLASS:
  u8, class_of(bytes) -> u8}` (a second size-class table beside fs's `SIZE_GROUPS`), `Object::class: u8` (the pedestal
  height is `GROUND - f32::from(class)`); `model::sign::Sign::Ext(u16)` with `0` = "no extension" (matched as
  `Sign::Ext(0)` in `labels::sign_text`), `Sign::Size(u8)` as an index into `SIZE_GROUPS` (`SIZE_GROUPS[g as usize].1`),
  `Sign::NoDate` for dates before 1970 (F12); `Signer::new` decides "dated" by matching `SortKey` (TI5). A `SizeClass`
  enum with `pedestal_height()`, `Option<ExtId>`, fs's `SizeGroup` enum, `DateKind`.
- **PL7 (G) – directions as `f32`/`i8` and modes as bools.** `model::body::Input::dir: f32` (`-1`, `0`, `1`),
  `Body::facing: f32`, `Events::edge: i8` (tested `ev.edge > 0`, `< 0`), `reach::{traverse(dir: i8), Problem::{Stuck,
  Rung} { dir: i8 }}`, `render::Scene::facing: f32` (`flip = facing < 0.0`); `Act::{PickUp, Drop} { moving: bool }`
  (and the `DROP` command's `c.arg != 0` with keymap ids `"PlatDrop(false)"`/`"PlatDrop(true)"`), `Plat::show_part(…,
  at_end: bool, …)`, `auto::Goal::then_use: bool`, `trash::throw_away(…, from_backpack: bool, from_archive: bool)`,
  `model::level::Entry::{folder, hidden, fanned}: bool` (a folder entry ignores `size`, `count`, `fanned`). `Direction`
  (F20), `Option<Side>`, `OpKind`, `End::{Start, End}`, `Arrival::{Select, Use}`, and an `EntryKind::{House, File {
  size, count, fanned }}`.
- **PL8 (G) – index spaces and tuples in the course.** `Course::{part: usize, at: Option<usize>, house: Option<usize>}`
  (object and house indices), `pos / PART_ITEMS` computed in `lib::sync`, `warp_to_pos` and `stacks::build`;
  `course::BuiltFor = (ViewStamp, u64, usize, bool)` (its doc names five fields), read as `.0` and `.3` (`pic` asks
  `course.built.is_some_and(|b| b.3)` for the cleanup mode); `anchor -> Option<(usize, f32)>`, `fanned_range ->
  Option<(f32, f32)>`, `level::Level::secrets: Vec<(f32, f32)>`, `Body::takeoff: Option<(f32, f32)>`,
  `PlatCamera::{cam: Option<(f32, f32)>, transition: Option<(f64, Then)>}`, `iris -> (Option<f32>, bool)`,
  `FolderWatch::{groups: Vec<(usize, Sign)>, groups_for: Option<(u64, u64, u64)>}`, `drop_in -> (f32, f32)`,
  `PlatHud::rang: Option<(ItemRef, f64)>`, `typed: (String, f64)` with an empty string = no typing, `PlatCanvas::
  theme_for: Option<(u64, u64)>`. `PartIx` with `Part::of(Row)`, `ObjectIx`, `HouseIx`, a `BuiltFor` struct, `Span`,
  named records.
- **PL9 (M) – themes as `usize` with a hand-kept range table.** `art::THEMES: [Theme; 18]` and `FAMILIES: [(Family,
  usize, usize); 5]` (first index and count by hand), `theme_for -> usize`, `kind::theme_of -> usize`,
  `PlatCanvas::theme: usize`, `Art::{tiles, caves}` indexed by it, `map` reading `THEMES[theme_of(path)].top`;
  `Theme::cave: bool` checked before the family `match` in `backdrop::paint`. A `ThemeId { family, variant }` with
  `Family::themes()`, and the cave as a `Ground::{Surface, Cave}` of the theme.
- **PL10 (S, O) – results and refusals as translated text.** `Backpack::drop -> Result<String, String>`,
  `discard -> Option<String>`, `trash_checked -> Result<Option<String>, String>` (the refusal picked by `room.is_none()`),
  `with_undo(done: String)` appends `"  ·  "` and the shortcut text; `Backpack::drop(house: Option<(ItemIx, bool)>)` (a
  locked flag beside the item). `Dropped { count, into, kind }`, `DiscardRefusal::{Nothing, NoTrash, TooLarge,
  Archive}`, `Thrown { count, asked }` worded by the HUD; `house: Option<(ItemIx, HouseKind)>`.
- **PL11 (O, S) – file system work and name lookups inside the view.** `live::FolderWatch::scan` calls
  `std::fs::canonicalize` on link targets and `filemar_platform::current().dir_reader()` (LB5), `next_beside` tests raw
  `ATTR_DIRECTORY`/`ATTR_HIDDEN` bits (F11), sorts names as lower-cased `String`s and returns a `PathBuf`; findings are
  kept by name (`nodes: HashMap<OsString, u32>`, `broken`/`loops: HashSet<OsString>`) and `Node::DENIED` tested as a bit
  (MT7); `kind::content` detects a repository by `l.name(i) == ".git"` and the Downloads folder by comparing path keys
  with `LocationKind::Downloads`; `trash` asks `vcx.host().place_kind(p)` per path (V4) and sends with run `0`;
  `course::arrival` and `Course::{folder, came_from}` find the folder by `file_name()` (FP12); `stacks::Stacks` keeps four
  parallel maps (`stacks`, `stack_of`, `stack_first`, `stack_pos`) for one stack. Link and sibling checks as fs/platform
  services behind the host port, a `FolderMarker::Repository` from fs, `Place` and `NamedRef`s, and one `Stack { front,
  first, members: Vec<(ItemIx, Row)> }` with an index map.
- **PL12 (S, M) – ids, colors and times again.** `ViewId("plat")`, `ModeId::new("Platformer")`, `part: 1`, the command
  ids (V1, V2); `houses::house_draws` packs the folder color by hand (`c.0 as u32) << 16 …`, C45) and computes "now" from
  `SystemTime` (also `paint::build_draws`, FP8); `model::house::lit(newest: i64, now: i64)` treats `newest <= 0` as unknown
  (F12); `FolderWatch::newest -> i64`; `sprites::CANVAS: (usize, usize, usize, usize)`; `labels` writes `"0–9"`, `"#"`,
  `"←"`/`"↑"` and `bubble::UP = "↑"` as literals.

### filemar-view-scape

Read completely (model: scene, layout, fsn, behind, camera, view, project, math, route, steps, glide, found, map, sky;
lib, scene, sight, scan, states, picked, camera, arrive, input, fsn, looks, beams, road, trail, live, behind, map,
cones, shadow, ground, paint, paint::frame, paint::labels, theme, list_view). `Owner`, `Look`, `Step`, `BehindKind`,
`RoadStart`, `Arrival`, `MapUp`, `Body` and `DropHint` are good sum types; the findings are the integer ids inside them,
the mode flag and the tuple keys.

- **SC1 (K, G) – two views in one crate told apart by a `bool` in 59 places.** The landscape and the FSN view share
  `Scape`; which one runs is asked again and again with `vcx.core.mode() == FSN` (in `scene::sync`, `paint`,
  `paint::frame::color`, `paint::labels`, `input`, `arrive`, `beams`, `fsn`, `scan`, `list_view`) and passed on as
  `fsn: bool` (`camera::overview_pose(…, fsn)`, `input::hover_lines(…, fsn, …)`, `Placed::fsn`, `scan::ScanFor::fsn`,
  `SceneKey.4`). The differences (layout and scan limits, links entered, hinterland, picking roads or wires, click
  flies or selects, colors by age, info panel, hint text, light cones, rings, map) are one decision. A
  `ScapeMode::{Landscape, Fsn}` made once from the `ModeId` (exhaustive), with those differences as its methods (or a
  `ScapeRules` trait with two implementations).
- **SC2 (G, M) – blocks, roads, members, nodes and live entries as `u32`, with sentinels.** Block `0` is the shown
  folder (`route` loops `while b != 0`, `drop_target` falls back with `map_or(0, …)`, `block_of_path` returns `0`), a
  platform's boxes are `platform + 1 + i` (`model::steps`), `Hover<u32>`, `DropState<u32, …>`, `ScapeCanvas::{visible,
  labels, cones}: Vec<(u32, f32)>`; `NO_BLOCK = u32::MAX` in `Stage::node_blocks`; `live::LIVE_BASE = u32::MAX - 4 *
  LIVE_MAX` makes painting entries at or above it *live* blocks instead of scene blocks (`paint_blocks`, `paint_labels`,
  `cones` test `b >= LIVE_BASE`), and `Live::block(k)` decides sink or glide by `k >= sinks.len()`; roads and members
  are `u32`/`usize` (`leg -> Option<(u32, Vec<Vec3>)>`, `pick_way -> Option<(u32, usize)>`, `RoadState::way`,
  `travel(road: u32, member: usize)`), ranges `(u32, u32)` (`Road::{links, members}`, `Member::way`), `found::Found`
  uses `(NONE, NONE)` from fs. `BlockId` (with `BlockId::ROOT`), `PlatformId`, `RoadId`, `MemberIx`, `Option` instead of
  `NO_BLOCK`, a `PaintEntry::{Block(BlockId), Live(LiveIx)}`, a `Moving { kind: Sink | Glide, … }`.
- **SC3 (M) – `Owner` payloads are raw indices, `Behind(0)` is the parent.** `Owner::{Row(u32), Node(u32), Behind(u32)}`
  (V5 row, F58 node); `Behind(0)` means the parent folder and is matched as such in `beams`, `road::rebuilt`,
  `paint::labels`, `live::glide_path` (`i != 0`), `sight::block_of_path`, `behind::behind_drop` (`behind_path(0)`);
  `model::behind::Hinterland` keeps one `entries` vector with index `0` the parent, then `before`, `after` and the files
  by position arithmetic (`first_file = 1 + before + after`), the parent's `os_name` is `OsString::new()`, and `path(i)`
  matches `0 =>`. `Owner::{Row(Row), Node(NodeId), Parent, Sibling(SiblingIx), ParentFile(FileIx)}` and a `Hinterland {
  parent: BehindEntry, before, after, files }`.
- **SC4 (O, K) – a folder's content source re-decided by every layout method.** `model::layout::Dir { owner: Owner,
  node: Option<u32> }`; `Ctx::{files, flags, facts, more, subdirs, file_count}` and `fsn::own_size` each match `(dir.owner,
  dir.node, self.tree)` with a `_ => 0` / `_ => Vec::new()` fallback to tell "the shown items", "a scanned node" and "not
  scanned" apart. A `DirSource::{Shown, Scanned(NodeId), Unscanned}` decided once with those methods on it.
- **SC5 (G, M) – sizes, ages and flags with sentinels.** `scene::Group { size: Option<u64>, exact: bool }` and
  `layout::Facts { size, exact, modified }` (the FSN layout stores `exact: read`), `RootEntry::size` `0` = "not
  calculated", `RootEntry::modified` / `BehindEntry::modified` `0` = unknown and `patina(modified <= 0)` (F12);
  `Block::flags: u8` / `RootEntry::flags: u8` are `Node::{HIDDEN, LINK, DENIED, FOREIGN}` bits made from item bools in
  `scene::Shown::entry` and decoded by `if`-chains in `paint::frame::state` and `fsn::place` (`& (LINK | FOREIGN) != 0`
  for a dashed wire, MT7); `looks::State::tags: TagMask` with `0` = none and `PLAIN` (C43). A `FolderSize::{Unknown,
  Exact(u64), AtLeast(u64)}`, `Option<Timestamp>`, a `NodeFlags` set with `body()`, `material()`, `wire_style()`, and
  `TagSet`.
- **SC6 (G) – tuple keys compared field by field.** `SceneKey = (u64, IndexStamp, u64, usize, bool, u64)`, and
  `scene::sync` detects "only a prune changed" with `k.5 != key.5 && (k.0, k.1, k.2, k.3, k.4) == (key.0, …)`;
  `states::{cut_key, colors_key, masks_key}: Option<(u64, u64)>` with `cut.map_or(0, |c| c.version)`;
  `ScapeCanvas::daylight: Option<(i64, Daylight)>`; `Grown::Node(u32, u64)`, `DropHint::Node(u32, u64)`; `live::changes`
  finds renames with `(i64, u64, bool)` (TI12, the same code as the timeline's); `Live::block -> Option<(Aabb, Look, f32,
  f32)>`; `MapState::{shown: Option<(Rect, Rect, MapFrame)>, press: Option<(V2, f32)>}`, `MapState::drag ->
  Option<Option<Vec3>>` (V10); `ground::links(…, roads: (Option<u32>, Option<u32>), (trail, found, way), …)`;
  `picked::drop_target -> (Option<PathBuf>, Option<u32>)`; `glide::Glide::offsets: Vec<(Vec3, bool)>`; `model::sky::star
  -> (Vec3, f32, f32)`. A `SceneKey { view, index, tree, sized, mode, prune }` struct with `differs_only_in_prune()`,
  named records and enums (`MapDrag::{NotMine, Pending, Look(Vec3)}`).
- **SC7 (S, G) – folders as `PathBuf` and found again by path text.** `Placed::folder: PathBuf`, `FsnState::pruned:
  Vec<PathBuf>` resolved each build by `strip_prefix` + `sight::names` + name lookups (`pruned_owners`), `trail::Trail::steps:
  Vec<(PathBuf, PathBuf)>` with `parent()`/`starts_with` logic, `arrive::Pending::to: PathBuf` and `leaving` deciding by
  `to.parent() == folder.parent()` / `strip_prefix` both ways and `folder.as_os_str().is_empty()`, `sight::block_of_path`,
  `live::folders_changed`, `model::behind::read` (`folder.parent()`, names compared as lossy `String`s, raw
  `ATTR_DIRECTORY`/`ATTR_HIDDEN`, `FileClass::of_name`), `survey.name(Owner::Root)` via `to_str().unwrap_or("")`,
  `picked::paths -> Vec<(PathBuf, bool)>` (V3). `Place`/`LocalPath` (F1) with `relative_to`, `parent`, `is_below`, a
  `RelPath` of names, `Item { path, kind }`.
- **SC8 (S, G) – keys, queries and directions as text and bools.** `input::KeysHeld(u8)` maps `"w" | "s" | "a" | "d" | "q"
  | "e"` key text to bits; `beams::Beams { query: String, prefix: bool }` from `vcx.find_query() -> Option<(&str, bool)>`
  (MT6's `Query`), `next_match(…, forward: bool)` fed by the `MATCH` command's `c.arg != 0` (keymap ids `"FsnMatch(true)"`,
  `"FsnMatch(false)"`, and `"fsn_prune"` etc. shared with metro by equal strings, MT5), `Picked::pick_node(…, toggle:
  bool)`, `steps::sibling(…, next: bool)`, `ViewCommands::zoom(larger: bool)` mapped to `dolly(±1.0)`; `Rig { flight,
  travel, birds_eye: bool, moved: bool }` keeps a flight and a ride that exclude each other in two options. A `WalkKey`
  enum from `Key`, `Query::{TypeAhead, Filter}`, `Direction` (F20), `Camera` motion as `Motion::{Still, Flight, Ride}`.
- **SC9 (O) – positional text panels and repeated helpers.** `paint::labels::describe(…, out: &mut [String; 4])` and
  `behind::describe_behind` fill lines by index (`out[0]` kind/size, `out[1]` total, `out[2]` not shown, `out[3]`
  path); `ScapeColors::file(class)` indexes `files: [Rgba; FileClass::ALL.len()]` by `class as usize` (V14); `pp(P2)`
  and `fill` are written in `paint`, `map`, `cones`, `shadow`, `ground`; `model::project::P2 = [f32; 2]` beside ui-base's
  `V2`; `lib::unix_now` is another copy of "now" (FP8); `scan` calls `filemar_platform::current().dir_reader()` (LB5);
  `ViewId("scape")`, `ModeId::new("Landscape" | "Fsn")` (V1, V2). An `InfoPanel { kind, total, hidden, path }`, an
  exhaustive `match` for class colors, one `P2`/`V2`.
