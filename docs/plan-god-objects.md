# Plan: views as crates, no god objects

Written 2026-12-01 at `156f9512`; replaces the earlier version of this file (`git show 156f9512:docs/plan-god-objects.md`),
whose steps are taken over below. Nothing of it is implemented yet. Each step starts only after the user's go.

## 1. Goal and rules

- **No god objects.** A type holds one responsibility; a type that only composes (holds parts, routes calls) may hold
  many parts but no part logic. The `fn` count per type is reported as an indicator, not a limit.
- **Behavior behind interfaces.** Rust has no class inheritance; what inheritance gives elsewhere is done with
  traits: small role traits with default methods, combined into a supertrait (interface inheritance), trait objects
  where the set of implementations is open (views), generics where it is closed and hot. State is shared by
  composition (a view holds a `Header`), never by reaching into another type's fields.
- **Dependencies point down.** A port (trait) lives in the crate that calls it; the app implements it (dependency
  inversion, as `filemar-fs`'s file system port already does).
- **A new view is one crate, one registration line, its texts in the `.po` catalogs.** Nothing outside its crate
  names it.
- **Performance targets of CLAUDE.md hold after every step** (frames < 4 ms, cached tab switch < 1 ms, filter per
  keystroke < 5 ms, first rows < 10 ms at 100k items).

## 2. Findings (measured at `156f9512`)

### God objects

| Type | Size | What is wrong |
|------|------|---------------|
| `FileList` (`list/mod.rs`) | 292 `fn` in 46 files | model, renderer, input handler, view container, rename editor and command target at once; holds the 8 drawn views' states as typed fields (`ViewStates`) and the `RenameEditor` |
| `ListView` (`list/view.rs`) | 30 methods | one interface for painting, input, drag and drop, commands, status, zoom, filtering, rename and tooltips |
| `ListInfo` (`list/list_info.rs`) | 38 `fn` | the views' read window onto the list's parts, with view-specific reads (`timeline_unit`, `beam_query`) |
| `app/active_list.rs` | 90 `Cmd::` arms | maps ~30 list commands onto concrete `FileList` methods, with mode checks |
| `Settings` (`filemar-core`) | 68 fields | view options lie loose beside app options (`timeline_vertical`, `metro_*`, `calendar_date`, `fsn_map`, `fps`, `plat`) |
| `ViewMode` (`filemar-core/src/kinds.rs`) | 16 variants | every view is a variant in core; 348 uses |
| `ListCore` (`list/core/list_core.rs`) | 11 fields | the list's data (`folder`, `content`, `shown`, `sel`, `deep`, the worker link) beside its presentation (`mode`, `viewport`, `pointer`, `focus`, `palette`) |
| `LookState` / `Look` (`list/look.rs`, `filemar-core/src/folder_view.rs`) | 7 fields | the folder's look holds the classic view's `zoom`, `columns`, `widths` and the timeline's `timeline_unit` as fields beside the list's `sort` and `group_by` |
| `Plat`, `Scape`, `Fps`, `Metro` (view states) | 132, 122, 97, 94 `fn` | the big views are god objects of their own: their parts exist as fields, but the logic sits on the state |

### How the 8 drawn views (23,900 lines, 124 files) hang on the app crate

| Coupling | Extent |
|----------|--------|
| `Context<FileList>` passed through every view call | 232 places; used for 144 `cx.notify()`, 29 `cx.emit(ListEvent)`, 2 timers (fps/plat toasts), 3 `cx.entity()` (icon waits) |
| `Shared::get(cx).settings()` | 49 places |
| `Icons` global, `paint::IconCtx`, `paint::icon` | timeline, metro, library, plat |
| `ViewMsg` | one enum naming every view's worker messages, sent through the list's `Async` channel |
| `ViewKind`, `ViewStates`, `empty!` | `FileList` knows every view type; a view is registered in 7 places |
| `impl FileList` in view folders | 6 files (`is_landscape`, `is_fsn`, `is_timeline`, `is_metro`, `is_plat`, an empty one, `paint_metro_board*`) |
| `views.classic.header` outside the classic code | `canvas`, `columns`, `columns/auto`, `details`, `pointer`, `rename`, `annotations/media`, `metro/board` (writes it) |
| classic modules used by views | `details`, `layout`, `canvas::Frame`, `paint::IconCtx`, `scroll::BAR` (mostly metro's departures board) |
| view → view | metro → `scape::NodeTags` (3), plat → `fps::art` (8) |
| other app modules | `commands::Cmd`, `keymap::shortcut_label`, `archive`, `tag_index`, `ops::clip::CutMark`, `trace` |
| base modules | `theme`, `anim`, `keys`, `format`, `worker`, `geom`, `text::Painter`: nearly free of app dependencies (theme → `worker::run_app`, worker → `notice`, `trace`) |

`ListCore` (selection, viewport, pointer, shown order, content) is what the views change; it depends on
`receive::Async` (the whole list's channel), `loader::Wake`, `remote_files`, `archive`, `icons`, `scroll`, `pointer`,
`deep` and `built`.

The rename editor lives in `FileList` and is touched in 13 list files (browsing, finding, canvas, keys, pointer,
show, stamp, metro's board).

### Illogical code

1. **The classic view is no view**: `paint_view` branches on `ViewKind::Classic`, `ClassicState::paint` is empty
   ("never called"), its mouse is the list's own rows.
2. **Exhaustive matches with arms that cannot happen** (`canvas.rs`, `grid.rs`, `rename.rs`: 16 `ViewMode::` each).
3. **Metro borrows the classic header** and `paint_view` paints the board as a second special case.
4. **Borrow workarounds** (`details.rs` `mem::take`s the header out of `views.classic`).
5. **Mode checks outside the views** (`keys.rs`, `finding/filtering.rs`, `look.rs`, `app/delete.rs`,
   `app/active_list.rs`).
6. **GPUI's context as a back reference**: views get `Context<FileList>` to notify, emit and reach globals.

## 3. Target design

### 3.1 Crates

```
filemar-i18n ← filemar-fs ← filemar-scenes ← filemar-core ← filemar-platform
                                                  ↑
filemar-ui-base    gpui; anim, theme (palettes, metrics, mix), keys, format, worker, trace, notice,
                   geom, text::Painter
      ↑
filemar-view       the view framework: ListCore and its parts, the role traits and ListView, ViewCx,
                   the ports (ViewHost, ListFacts), ViewSpec/ModeId/ViewCmd, ViewMsg, view parts,
                   ScanJob/ScanSlot, NodeTags, art, the rows component
      ↑
filemar-view-{classic, scape, timeline, metro, fps, plat, space, calendar, library}
      ↑
filemar            the app: registers the specs, implements the ports, owns FileList and ListPane
```

Each view crate holds its theme module (`theme/timeline.rs` → `filemar-view-timeline`). Texts stay in
`filemar-i18n`'s catalogs (one place for translators). The views never depend on each other.

### 3.2 Roles and ownership

| Type | Crate | Role (pattern) |
|------|-------|----------------|
| `FileList` | app | the model: folder, listing, browsing, finding, annotations, the `ListModel`, the folder's look as data, the pump of the list's workers. Composes its parts and routes calls to them (mediator); no rendering, no view state, no rename field |
| `ListPane` | app | one per tab: renders, takes mouse and keyboard, holds `Entity<FileList>`, the `ViewState`, the `ViewHost`, the `RenameEditor` and the pump of the views' workers; lends the list's model and its own view state to the shown view for each call |
| `ViewHost` | `filemar-view` | the views' states as `Box<dyn ListView>`, made on first use from the registry (lazy initialization); routes calls to the shown view, broadcasts list changes to the made ones (observer) |
| `RenameEditor` | app | the inline rename field; asks the shown view where the field goes (`ViewRename`), hands the result to `FileList` as an operation |
| `ListModel` | `filemar-view` | the list's data, owned by `FileList`: folder (place), content, shown order, selection, deep selection |
| `ViewState` | `filemar-view` | the presentation, owned by `ListPane`: shown mode, viewport, pointer, focus, palette of the last render, the views' worker link |
| `ViewCx` | `filemar-view` | one view call's context: the model, the view state, the read port, the host port, the effects queue |
| each view state | its crate | implements the role traits; the composition root of its parts (as `FileList`): the logic lives in the parts, the state only routes; its own `Header` where it shows rows |

`ListCore` (11 fields) is split in two, because data and presentation have different owners and lifetimes: a second
pane on the same list (a later split view) would share the `ListModel` and have its own `ViewState`. A view call
borrows both (`ViewMut { model: &mut ListModel, state: &mut ViewState, .. }`); the type state of §4 stays
(`ViewRead` borrows both shared).

The **big views follow the same rule as `FileList`**: `Plat` (132 `fn`), `Scape` (122), `Fps` (97) and `Metro` (94)
already hold their parts as fields (camera, world, scan, board, …), but their methods sit on the state. In its crate
each state implements the role traits as short forwards to its parts; a part gets what it needs as arguments, never
the whole state. Target per state: ≤ 40 `fn`.

The window keeps talking to the list through `FileList` (model) and `ListPane` (presentation); the 77 app files that
name `FileList` today read the model.

### 3.3 The view interface: role traits and one supertrait

`ListView` (30 methods) is split by role (interface segregation). Each role trait has default methods for a view
that does not care; `ListView` is their supertrait, implemented by a blanket impl, so a view implements only the
roles it uses:

```rust
pub trait ViewPaint {                       // a frame
    fn advance(&mut self, vcx: &mut ViewMut<'_>, frame: &FrameIn, cx: &mut App) -> FrameInfo { .. }
    fn paint(&mut self, vcx: &mut ViewMut<'_>, frame: &FrameIn, window: &mut Window, cx: &mut App);
}
pub trait ViewMouse { fn press_to(..) -> PressTo { .. } fn mouse_down(..) {} fn wheel(..) -> bool { false } .. }
pub trait ViewKeys { fn key_down(..) -> KeyUse { KeyUse::ListKeys } fn type_ahead(..) -> bool { false } .. }
pub trait ViewDrop { fn drag_over(..) -> DragOver { .. } fn drag_left(..) -> bool { false } }
pub trait ViewCommands { fn run(&mut self, vcx, cmd: ViewCmd) -> bool { false } fn state(..) -> CmdState { .. } }
pub trait ViewLife { fn enter(..) {} fn leave(..) {} fn on_change(..) {} fn receive(.., msg: ViewMsg) {} }
pub trait ViewQueries {                      // replaces the mode checks outside the views
    fn keeps_list_keys(&self) -> bool { true }
    fn filter_scope(&self) -> FilterScope { FilterScope::Shown }
    fn picked(&self, vcx: &ViewRead<'_>) -> Vec<Picked> { Vec::new() }
    fn status(&self, vcx: &ViewRead<'_>) -> Option<String> { None }
    fn tip(&self, vcx: &ViewRead<'_>) -> Option<ViewTip> { None }
    ..
}
pub trait ViewRename { fn rename_rect(&self, vcx: &ViewRead<'_>, item: ItemIx) -> Option<Rect>; }

pub trait ListView: ViewPaint + ViewMouse + ViewKeys + ViewDrop + ViewCommands + ViewLife + ViewQueries + ViewRename {}
impl<T> ListView for T where T: ViewPaint + ViewMouse + ViewKeys + ViewDrop + ViewCommands + ViewLife + ViewQueries + ViewRename {}
```

No view takes `Context<FileList>`. The effects go through the `ViewCx` and run after the call (command pattern, a
queue of requests, as the window's `WindowRequest`s):

```rust
impl ViewMut<'_> {
    pub fn notify(&mut self);                         // repaint after the call
    pub fn emit(&mut self, event: ViewEvent);         // context menu, open in new tab, opened, transfer, trash, Alt used
    pub fn request(&mut self, request: ListRequest);  // navigate, go up, open selected/picked, set mode, rebuild
    pub fn repaint_after(&mut self, wait: Duration);  // a toast that goes away by itself
    pub fn change_settings(&mut self, f: impl FnOnce(&mut ViewSettings) + 'static);
    pub fn send(&self) -> ViewSender;                 // the view's own worker messages
}
```

`&mut App` and `&mut Window` stay only where GPUI needs them to paint (the text system, images, cursor styles).

### 3.4 The ports (dependency inversion)

```rust
/// What the list knows besides the core, read-only (today's `ListInfo`); the app implements it.
pub trait ListFacts {
    fn display_name(&self, core: &ListCore, item: ItemIx) -> &str;
    fn item_path(&self, core: &ListCore, item: ItemIx) -> PathBuf;
    fn fade(&self, core: &ListCore, item: ItemIx, it: &FileItem) -> f32;
    fn tag_mask(&self, item: ItemIx) -> TagMask;
    fn find_query(&self) -> Option<(&str, bool)>;
    ..
}

/// What a view needs from the app; the app implements it once (`app/view_host.rs`).
pub trait ViewHostPort {
    fn settings<'a>(&self, cx: &'a App) -> &'a Settings;
    fn icons(&self) -> &dyn ItemIcons;                // icon, thumbnail, wake on arrival
    fn shortcut_label(&self, cmd: CmdId, cx: &App) -> Option<String>;
    fn cut_marks(&self, cx: &App) -> Option<CutMarks>;
    fn tags_under(&self, root: &Path) -> NodeTags;
    ..
}
```

`ListFacts` is split further where a part grows (`FindFacts`, `MarkFacts`) instead of growing one trait.

### 3.5 Registration (plugin registry)

```rust
pub struct ViewSpec {
    pub id: ViewId,                         // "timeline"
    pub modes: &'static [ModeSpec],         // ModeId, text id, toolbar icon, order in menus and settings
    pub commands: &'static [ViewCmdSpec],   // ViewCmd, text id, default shortcut, toggle or action
    pub settings: Option<SettingsSpec>,     // its section of the settings (load, default, save)
    pub make: fn() -> Box<dyn ListView>,
}

// app/views.rs, the only list of views:
pub(crate) fn registry() -> ViewRegistry {
    ViewRegistry::new([
        filemar_view_classic::SPEC,
        filemar_view_scape::SPEC,
        filemar_view_timeline::SPEC,
        ..
    ])
}
```

- **`ModeId`** (a newtype over an interned string) replaces `ViewMode`. It is stored with the same names serde
  writes today (`"Details"`, `"Landscape"`, …), so `settings.toml` and the folder looks load unchanged; an unknown id
  falls back to `Details`.
- **`ViewCmd`**: a view's own commands come from its spec; the command table adds them as `Cmd::View(ViewCmd)`, so
  menus, shortcuts, the palette and the keymap overrides cover them without a variant per view in the app.
- **`ViewSettings`**: `Settings` gets a `views` table, one section per view id, which only that view reads and
  changes. No migration (decision 12): the loose fields go, an old file loses them on the next save.

### 3.6 Items: one interface for what a command acts on

Today an item command finds its items in four ways: the list's selection (with the deep selection), a view's picks
(`ListView::picks` / `picked` / `picked_folder_count`, `list/picks.rs`), the navigation pane's row (`app/items.rs`
`picked`), and special cases by mode (`app/delete.rs` asks `is_plat()` and runs `Cmd::PlatThrowAway`). Ten app files
read `picked` or `selected_paths` (`context_menu`, `delete`, `item_actions`, `ops_commands`, `tagging`,
`transfer_to`, `compare_files`, `active_list`, `items`, `part`).

Target: every command on items goes through one interface, whoever holds the items:

```rust
/// What an item command acts on, the same type for every source.
pub struct Targets { pub items: Vec<Target>, pub folder: PathBuf, pub source: TargetSource }
pub struct Target { pub path: PathBuf, pub folder: bool, pub item: Option<ItemRef> }

/// The commands on items (command objects; one enum for every source).
pub enum ItemOp { Open, OpenInNewTab, OpenLocation, Delete { permanent: bool }, Cut, Copy, CopyPath(PathFormat),
                  Rename, Properties, Tag(TagOp), Compress, Extract, Compare, .. }

/// A holder of items: the shown view (role trait of `ListView`) and the navigation pane implement it.
pub trait ItemTargets {
    /// The items a command acts on; a view's default is the list's selection with the deep selection.
    fn targets(&self, vcx: &ViewRead<'_>) -> Targets;
    /// A holder may run an op its own way (the platformer throws away into the trash, asking first);
    /// `Unhandled` leaves it to the app's generic operation.
    fn run_op(&mut self, vcx: &mut ViewMut<'_>, op: &ItemOp, targets: &Targets) -> OpUse { OpUse::Unhandled }
    /// Whether the op applies to these targets (menus, palette, toolbar).
    fn op_state(&self, op: &ItemOp, targets: &Targets) -> OpState { OpState::Default }
}
```

The window asks the active holder (pane row or list pane) for `targets`, then `run_op` (chain of responsibility:
holder first, generic operation second). No app code asks a mode or a view type; `picks`, `picked`,
`picked_folder_count`, `has_picked`, `picked_items`, `picked_folders`, `ListRequest::OpenPicked` and
`app/items.rs`' two paths go.

### 3.7 The classic view

"Classic" are the five Explorer views: Details, List, Tiles, Medium icons, Large icons (`ViewMode::Details` …
`LargeIcons`). Today they are no view: `FileList` paints them itself (`canvas.rs` `paint_classic`, `details.rs`,
`grid.rs`, `paint.rs`, `columns*`, `scroll.rs`), its pointer code is their mouse (`pointer.rs`), the column header
lives in `ViewStates::classic`, the columns and widths of the folder's look in `LookState`.

After the plan:

- **Rows component** (`filemar-view`, `rows/`): what draws items as rows or a grid and finds them under the pointer:
  `RowsLayout` (details / list / tiles / grid geometry), `Header` (columns, widths, auto widths, sort marks), group
  heads, icons and names with the item's marks (`ListFacts`), the band, the empty message, the scroll bar. It knows no
  view; it gets a `RowsCx` (core, facts, the header it paints).
- **`filemar-view-classic`**: `ClassicState { header: Header, mode: ClassicMode, .. }` implements the role traits with
  the rows component: `paint`, the mouse (click, band, column drag and resize, the drag of the selection), type-ahead
  on rows, `rename_rect` = the Name column of the item's row, its commands (`SizeColumnsToFit`, `GroupBy`) and its
  settings section (columns of the default look). `ClassicMode` is its own enum of the five modes, so its matches
  have no arms for other views.
- **What stays in `FileList`**: the listing, sort and filter order, the selection in the model, grouping data, the
  folder's look as data (3.8); the classic view's section of it (columns, widths, zoom) is read and changed only by
  the classic view, through its `ViewLook`.
- **Metro** uses the same rows component with its own `Header` for its departures board.

### 3.8 The folder's look: shared part and one section per view

Today `Look` (`filemar-core`) and `LookState` (`list/look.rs`) hold the classic view's `zoom`, `columns`, `widths`
and the timeline's `timeline_unit` as fields beside what every view shares. Target:

```rust
// filemar-core: what the list keeps for every view, plus opaque sections that core does not read.
pub struct Look {
    pub view: ModeId,
    pub sort: SortOrder,
    pub group_by: GroupBy,
    pub views: BTreeMap<String, toml::Table>,   // view id -> that view's section, e.g. "classic", "timeline"
}

// filemar-view: a view's typed section, as `ViewSettings` for the settings (3.5).
pub trait ViewLook: Default + Serialize + DeserializeOwned { const VIEW: ViewId; }
```

- The classic view's `ClassicLook { zoom, columns, widths }` and the timeline's `TimelineLook { unit }` are their
  crates' types; a view reads its section through `ListFacts::look_sections` and changes it through
  `ListRequest::EditLook`, so `LookState` keeps sections it never parses. The browsing rule (another folder drops
  the unit) is the timeline's spec flag `folder_look`.
- No migration (decision 12): saved looks in the old form load with their sections' defaults; the stored mode
  names stay (3.5).

### 3.9 Adding a view afterwards

1. `crates/filemar-view-<name>/` depending on `filemar-view` and `filemar-ui-base` (and `filemar-scenes` for a scene
   model): its state implements the role traits it needs; its `SPEC` names its modes, commands and settings.
2. One line in `app/views.rs`.
3. Its texts in `en.po` and `de.po` (`filemar-i18n -- update`).

## 4. Patterns used

| Pattern | Where | Why |
|---------|-------|-----|
| Role traits + supertrait with blanket impl | `ListView` | small interfaces with defaults; a view implements only what it uses |
| Strategy / trait objects | `Box<dyn ListView>` in `ViewHost` | the set of views is open |
| Plugin registry | `ViewSpec`, `ViewRegistry` | one registration per view; toolbar, settings, commands read it |
| Lazy initialization | `ViewHost` slots | a tab that never showed a view holds none of its state |
| Dependency inversion (ports) | `ListFacts`, `ViewHostPort`, `ItemIcons` | views know no app type; the app adapts |
| Command / request queue | `ListRequest`, `ViewEvent`, effects of `ViewCx` | a view call never re-enters the list; effects run afterwards in order |
| Observer | `ListChange` from `FileList` to `ViewHost` | views learn of folder changes without the model knowing them |
| Mediator | `FileList::with_part`, `ListPane` | composition roots route calls; parts never call each other directly |
| Composition over shared fields | `Header` in classic and metro, the rows component | no view borrows another's state |
| Composition root, logic in parts | `FileList`, every view state (`Plat`, `Scape`, `Fps`, `Metro`, …) | the state routes, its parts do the work; no new god object below the list |
| Separation of model and presentation | `ListModel` (in `FileList`) / `ViewState` (in `ListPane`) | data and its display have different owners; a second pane can show the same model |
| Opaque extension sections | `Look::views`, `Settings::views` | core stores what only a view reads; a new view adds no field to core |
| Newtype ids | `ViewId`, `ModeId`, `ViewCmd`, `ItemIx` | stable, typed ids instead of enums every crate must extend |
| Type state where a borrow decides | `ViewMut` / `ViewRead` over `ListModel` and `ViewState` (kept) | reading calls cannot change the list |

## 5. Steps

One commit per step; before each `cargo fmt`, `cargo clippy --workspace --all-targets` without warnings,
`filemar-i18n -- check`, `cargo build`. After each step: the touched god objects' `fn` count in the commit message,
this file's item marked done with the commit.

### A. Base crate (low risk)

- [x] A1 `filemar-ui-base`: `anim`, `theme` (palettes, metrics, mix, rgb, the system theme; not the views' themes),
  `keys`, `format`, `worker`, `trace`, `notice`, `list/geom`, `list/text`. The app re-exports them for this step only.
- [x] A2 The re-exports go; the app imports `filemar_ui_base::…`.

### B. Views free of `FileList`, still in the app (medium risk)

- [x] B1 Effects through `ViewCx` (3.3): `notify`, `emit(ViewEvent)`, `repaint_after`; the core knows the list's entity
  id for icon waits; the view traits take `&mut App`. Helpers that took `cx` only to notify lose it.
- [x] B2 `ViewHostPort` and `ItemIcons` (3.4); the views stop naming `crate::shared`, `crate::icons`, `crate::ops`,
  `crate::tag_index`, `crate::commands::keymap`, `crate::archive`.
- [x] B3 `ListInfo` becomes the `ListFacts` port; `timeline_unit` moves into the timeline's state (still saved through
  the folder look's field until C5), `beam_query` becomes `find_query`.
- [x] B4 `ViewMsg` becomes `Box<dyn Any + Send>` addressed by `ViewId`; each view downcasts its own. The views get a
  `ViewLink` (sender + wake) for their messages, apart from the list's `Sender<Async>`; until E2 its pump is still
  `FileList`'s, then it moves to `ListPane`.
- [x] B5 `ListView` split into role traits (3.3); the mode checks become `ViewQueries` (`keeps_list_keys`,
  `filter_scope`); `is_landscape`, `is_fsn`, `is_timeline`, `is_metro`, `is_plat` and the 6 `impl FileList` in view
  folders go; `TimelineVertical`, `MetroVertical`, `CalendarDate` are answered by the views.
- [x] B5b Items through `ItemTargets` (3.6): `Targets`, `ItemOp`, `run_op`; the navigation pane implements it too; the
  ten app files that read `picked` / `selected_paths` act on `Targets`; the platformer's throw-away is its `run_op`
  for `Delete`. Behavior: delete, cut, copy, open and the other item commands act on the picks of every view that
  picks (scape, metro, space, calendar), as they already do for open.
- [x] B6 The rows component (`list/rows/`): layout, `Header`, auto widths, group heads, band, empty message, scroll bar
  out of `canvas.rs`, `details.rs`, `grid.rs`, `paint.rs`, `columns*`, over a `RowsCx` (core, `ListFacts`, the header
  it paints). The `mem::take` in `details.rs` goes. Measure. Done as `RowsCx { vcx: ViewMut, facts: RowFacts, header,
  groups }`; the header answers the pointer as `HeaderUse`. The measurement on the user's hardware is still open.
- [x] B7 Metro owns its `Header` and paints its board with the rows component in its own `paint`; `paint_metro_board*`
  leave `FileList`, `paint_view` loses its metro branch.

### C. The view framework crate (medium risk)

- [x] C1 `filemar-view`: `ListCore` and its parts, the role traits, `ViewCx`, the ports, `view_parts`,
  `ScanJob`/`ScanSlot`, `Lazy`, `NodeTags`, `art` (from fps, shared with plat), the rows component. What the core
  needs of the app (`remote_files`, `archive` place parsing, the icon generation) goes through the ports or stays in
  `FileList`. Done with: the list's worker channel (`WorkerLink`) out of `ListCore` into `FileList` (the core keeps
  the views' `ViewLink`), opening files as `ListRequest::OpenFiles`, `set_folder` taking a parsed `Place`; the views'
  commands as `ViewCmd` ids (`commands/view_cmds.rs` maps `Cmd` onto them until C4); the item marks (`marks`), the
  item painting (`paint`), `Icon`/`ItemAt`/`LocalItem` (`icon`) and the pointer's and deep selection's state in the
  crate, their `impl FileList` parts in the app.
- [x] C2 `ViewSpec` and `ViewRegistry` (3.5); `ViewKind`, `ViewStates`' matches and `empty!` go; `app/toolbar.rs`,
  `prefs/files.rs` and `commands/table.rs` read the registry.
  Done as `filemar_view::registry`: `ViewSpec { id, modes: [ModeSpec], make, empty }` per view (`SPEC` in each view
  module, the classic views' `CLASSIC` in `view_states.rs`), `app/views.rs` installs the one `ViewRegistry` at the
  start (read through `registry()`, as `filemar_platform::current()`); a list's views live in `ViewSlots` (boxed,
  made on first use; `Lazy`/`Empty` went). The classic views keep their typed state beside the slots until E4, and
  the timeline's unit is reached by a downcast until C5. The settings' default view lists the modes in menu order.
- [x] C3 `ModeId` replaces `ViewMode` (same stored names, no file change). Done as a `&'static str` newtype in
  `filemar-core/src/kinds.rs` (ids read from files interned); core names only the five classic modes (icon sizes,
  zoom), each view module its own (`scape::LANDSCAPE`, `plat::MODE`, …); matches on all drawn modes became `_`.
  `Settings::map_modes` turns a mode no view shows into Details on load and import (`registry().known`).
- [x] C4 `ViewCmd` from the specs; `Cmd::View(ViewCmd)`; the app's view-specific `Cmd` variants go. Done as
  `Cmd::ForView(ViewCmd)` (`Cmd::View` stays the mode switch, its keymap ids `View(Details)` unchanged): each view's
  `SPEC.commands` lists `ViewCmdSpec`s (label, submenu, shortcut, aliases such as F3, action / check / setting toggle,
  works on items, context menu places); the command table, the aliases, `acts_on_items` and the context menus read
  them, the keymap stores each under its old name (`spec.key`: `FsnPrune`, `PlatDrop(true)`).
- [x] C5 `ViewSettings` and `ViewLook` (3.5, 3.8): one section per view in the settings and in the folder's look; no
  migration (decision 12). Done as `filemar_core::view_sections`: `ViewSections` (view id -> `toml::Table`; equality,
  cloning and the stored form are the tables') with a cache of the parsed sections, so `Section<T>::get` (a view's
  typed handle, `const PREFS: Section<TimelinePrefs>`) costs a lookup and a downcast in paint code; `change` writes
  the table back and leaves a section at its defaults out of the file. `Settings::views` replaces
  `timeline_vertical`, `metro_vertical`, `metro_board_width`, `calendar_date`, `fsn_map`, `fps` and `plat`
  (`TimelinePrefs`, `MetroPrefs`, `CalendarPrefs`, `ScapePrefs`, `FpsSettings`, `PlatSettings`); setting toggles
  are `get` + `flip` (`setting_toggle!(PREFS, vertical)`). `Look` is `view`, `sort`, `group_by` and `views`:
  `ClassicLook { zoom, columns, widths }` (`folder_view::CLASSIC`, in core until E4, as the classic defaults in
  `Settings`) and the timeline's `TimelineLook { unit }`. `LookState` keeps the sections unread; a view reads its
  own through `ListFacts::look_sections` and changes it with `ListRequest::EditLook`. Instead of the timeline
  reacting to a folder change, `ViewSpec::folder_look` marks a section that belongs to the folder: browsing on to a
  folder without a saved look drops it. The timeline's `saved_unit` and the downcasts of C2 (`made_as`) went.

### D. One crate per drawn view (low risk each, moves only)

calendar → library → space → timeline → metro → scape → fps → plat, one commit each, each with its theme module.

- [x] D-calendar `filemar-view-calendar` (its theme as `theme.rs`); the file classes' colors (`class_color`,
  `class_colors`, shared by calendar, library, space and scape) moved from `theme/scape.rs` into
  `filemar_view::class_color`, so no view reaches another's theme.
- [x] D-library `filemar-view-library`; `ViewSpec::deep` (`DeepUse`: drops, keeps or makes the selection below the
  folder) replaces the app's two checks for the library's mode (`set_mode` keeping the deep selection, the status
  bar's link to the view that made it, `ViewRegistry::deep_maker`).
- [x] D-space `filemar-view-space`.
- [x] D-timeline `filemar-view-timeline`.
- [x] D-metro `filemar-view-metro`; it reads `NodeTags` from `filemar_view::node_tags`, no longer through scape.
- [x] D-scape `filemar-view-scape`; `ViewSpec::stays_on_browse` replaces the app's check for the landscape and FSN
  modes when a folder's saved look is taken (`load_look`).
- [x] D-fps `filemar-view-fps`. The views' settings rows (3.5's `SettingsSpec`): `filemar_view::settings_rows`
  (`SettingsRows`: section, help, toggle, choice over the settings' view sections; `ViewSpec::settings`), drawn by
  `prefs/view_rows.rs` with the dialog's `Rows`; `prefs/fps.rs` and `prefs/plat.rs` became the views' own
  `settings.rs`, so the settings dialog names no view.
- [x] D-plat `filemar-view-plat`. The app's `theme` module and `list/view.rs`' re-exports of the role traits went;
  the app names the drawn views only in `app/views.rs`.
- [x] D-metro-b `Metro` composes and routes: 123 → 38 `fn` (26 of them the role traits). New parts: `Camera`
  (`camera.rs`: fit, clamp, zoom, pan, reveal, wheel over the area and the map's bounds it is given) and the frame's
  geometry `Geo` (`geo.rs`: a read-only view over plan, camera, travel and area: station places, radii, bounds, hit
  tests; `travel.rs` adds the ghosts and "YOU"'s way); painting reads a `Scene` (`paint.rs`) of the parts.
  Selection and folding moved onto `StationItems`, cut, colors, tags and the search onto `States` and `Search`, the
  board's paint and mouse onto `Board`, the scan's start and the watcher's graft into free functions over the
  slot. Largest file 321 lines.
- [x] D-fps-b `Fps` is the composition root of its parts: 119 → 32 `fn` (97 → 10 inherent: `sync`, `teleport_to`,
  `then`, `use_aimed`, `parent`, `leave_view`, `fire_weapon`, `beam`, `panel_key`, `panel_click`; the rest are the
  role traits' short routes). The logic moved into the parts: `Level` (`level.rs`: the room, its sync and wings,
  what is aimed at, where doors lead; tells the player's `Placement`), `Steering` (`steer.rs`: walking, gliding,
  looking, placing), `Arms` (weapons), `FpsCanvas` (the frame's draws and labels), `Pack` (`pack.rs`: the
  inventory), `FpsHud` (toast, status bar, panels, automap) and `Live`/`Counts`; the room's theme and light moved
  from the canvas into `Level`. Largest file 329 lines (`render.rs`).
- [x] D-plat-b `Plat` is the composition root of its parts, 151 → 36 `fn` (18 inherent: `sync`, `rebuild`,
  `show_part`, `warp_to_pos`, the `act` dispatcher with its moves, the key map and the two frame halves; 18 role
  trait fns). New parts: `Course` (`course.rs`: the level and where the character is), `PlayerControl`
  (`player.rs`: body, keys, type-ahead, click-to-move), `PlatCamera` (`camera.rs`: camera and door transition),
  `PlatCanvas` (`paint.rs`), `PlatHud` (`hud.rs`, `panels.rs`, `map.rs`), `Backpack` (`backpack.rs`, `trash.rs`),
  `Exhibits` (`stacks.rs`, `thumbs.rs`), `FolderWatch` (`live.rs`); `Stage` (`stage!`) is the borrowed read bundle
  a frame and the hit tests use; keys, clicks, panels and commands end in an `Act`. Largest file 376 lines
  (`act.rs`). A frame is measured by the main session afterwards.
- [x] D-scape-b `Scape` composes its parts: 147 → 39 `fn` (121 → 13 inherent, the rest the role traits' short
  forwards). Parts with their own methods: `Stage` (scene, indexes, picking), `Rig` (camera motion), `Placed`,
  `Survey` (scan, hinterland), `Picked`, `ScapeCanvas`; the read-only `Sight` (scene and scan together) and the
  per-frame painter `paint::Frame`; `RoadState`, `Beams`, `Trail`, `Live`, `MapState`, `States` and `FsnState` do
  their own work. Largest file 377 lines. The frame is measured afterwards in the main session.
- [x] D measured (release, gles2 headless sway, `~/filemar-bench/run-view.sh`, 3 runs each, arrow keys held):
  frame (`list paint`) median before (`36a203ef`) → after (`d74d436a`): platformer in a folder of 50 files
  0.855 → 0.837 ms, landscape at 100k items 0.454 → 0.473 ms (runs 0.43–0.51 before, 0.47–0.52 after: noise).
  The landscape's spikes over 4 ms (max 5.4 ms before, 5.8 ms after) were there before the refactoring.

A move is not only a move: in its crate each state becomes the composition root of its parts (3.2). For the four big
ones this is a step of its own after the move (D-metro-b, D-scape-b, D-fps-b, D-plat-b: methods into the parts,
≤ 40 `fn` on the state, `fn` counts before and after in the commit message); a frame is measured after D-scape-b and
D-plat-b.

### E. `ListPane`: presentation out of `FileList` (high risk: rendering and input)

- [x] E1 `ListPane` entity: render (`show.rs`), the canvas, `view_mouse::listen`, keys; the tab holds it. Done as
  `list/pane.rs`: the pane is the tab's GPUI view (`TabContent::pane`, made with the list); it builds the element,
  tracks the list's focus, registers the key listeners and, after the list painted, the mouse listeners, and routes
  both to `FileList`. The list tells it what goes over the canvas (`FileList::overlays`: origin, focus, tooltip,
  rename field); `FileList` is no `Render` any more. Its paint, keys and view mouse stay on `FileList` until E2b
  moves the view state.
- E2 `ViewHost` moves from `FileList` into `ListPane`, with `with_views`, `broadcast`, `leave_views`. Calls go one
  way, pane → list; list changes reach the views synchronously through the port `ListViews`, and the pump of the
  views' worker messages (`ViewLink`, B4) moves into the pane; `FileList`'s pump keeps only the list's workers
  (listing, icons, sizes, search, watcher). Design and steps E2.1–E2.4 below.
- E2b `ListCore` is split (3.2): `ListModel` (folder, content, shown, sel, deep, the list's worker link) stays in
  `FileList`; `ViewState` (mode, viewport, pointer, focus, palette, the views' link) goes into `ListPane`. `ViewMut`
  / `ViewRead` borrow both; `Parts` stays on the model. Measure a frame (one more borrow per view call). Design and
  steps E2b.1–E2b.2 below (the mode stays in the model: decision 13, open).
- E3 `RenameEditor` moves into `ListPane`, with the rename parts of the 13 files; `FileList` keeps the rename
  operation only.
- E4 The classic view becomes `filemar-view-classic` (3.7): `ClassicState` owns its `Header`, paints with the rows
  component, its mouse is the rows' hit test (`pointer.rs`' row part moves there), its `rename_rect` is the Name
  column; the non-classic arms in `canvas.rs`, `grid.rs`, `rename.rs` go (`ClassicMode` only). `paint_view` has no
  special case. Measure.

#### E2 design (2026-12-02, after E1; waits for the user's go)

The goal stays: the views' states leave `FileList` and live in the `ListPane` entity (decisions 1, 3, 11), E2b and
E3 follow. Measured at `f05dd785`, three things decide how:

- **List changes, in order.** `Leaving` (before the folder changes), `Applied` (watcher changes merged, before the
  shown order is rebuilt) and `FoldersChanged` reach every made view *synchronously*, and the views read the list
  in that moment: scape's `leaving` reads the folder being left (`arrive.rs:41`), plat's `removed_draws` and metro's
  `grafted` read the removed items still in the listing. A GPUI event (`cx.emit`) arrives only after the list
  changed (and after the arena may be compacted), and `ListChange<'_>` only borrows its data. So "the list emits
  `ListChange`, the pane forwards it" (the first wording of E2) cannot keep this order and is dropped.
- **The list asks the views while it works**: `rebuild_view` asks `kept_while_filtering`, the filter
  `filter_scope`, type-ahead `marks_type_ahead`, `request_media` the classic header; besides, the presentation
  calls (`paint`, keys, mouse, `zoom`, `rename_rect`, `row_at`, `context_anchor`, `targets`/`run_view_op`,
  `chrome_stamp`'s `hash_status`, drop target, view commands, status text) start in `FileList` today.
- **Borrowing.** A view call needs `&mut` of the list's core and of the view state at once. If both entities could
  start such a call, one would update the other while being updated itself: GPUI panics at run time.

Rejected: shared `Rc<RefCell<ViewStates>>` (run-time panics instead of compile errors, against the GPUI rules) and
keeping the views as a part of the list's entity (gives up the goal).

**The rule: one direction, pane → list.** The list holds no handle of its pane and calls no view. Only the pane
calls views, and every call that involves both leases the pane first and the list inside it
(`self.list.update(cx, |l, cx| ..)` in a method of the pane). The two `&mut` are then fields of two different
entities, the borrow checker checks them, and no path can lease the pane twice because the list cannot reach it.

1. **The pane holds the views.** `ViewStates`, `with_views` / `read_views` / `with_view` / `read_view`,
   `broadcast`, `leave_views`, the views' side of `switch_mode` (`mark_left`, `enter`) and `view_receive` move into
   `list/pane/`. `with_views` makes the `ViewCx` from the list's core and `ListInfo` inside `list.update`, runs the
   view, emits the view's events as `ListEvent` from the list's context (the window's subscriptions stay as they
   are), runs its requests on the list and asks its repaints.
2. **The list asks no view (pull becomes push).** What the list's own work needs from the shown view, the view puts
   into the list through its `ViewCx` when it changes: the folders kept while filtering (scape's beams), the filter
   scope (timeline), whether type-ahead marks (static per view: a `ViewSpec` flag); the pane tells the list which
   media facts the classic header shows. `kept_while_filtering`, `filter_scope` and `marks_type_ahead` leave
   `ListView` (`filemar-view`; scape and timeline adapt). `chrome_stamp` gets a pane half: the window hashes the
   list's stamp and the shown view's `hash_status` through the pane.
3. **List changes stay synchronous through a port.** `ListViews` (a trait in `list/`, the caller's side; the pane's
   view states implement it): `changed(core, info, change, cx)` and `mode_switched(from, to, enter, core, info)`,
   each returning the view's requests and effects. The list's operations that change the folder, the items or the
   mode take `views: &mut dyn ListViews` and call it at exactly the points where `broadcast` / `switch_mode` run
   today, with their own core: `show_folder`, `navigate`, `go_up`, `refresh*`, `apply_changes`, `files_changed`,
   `receive`, `sync_settings` / `sync_look` / `apply_look_changes`, `set_mode`, `open_selected*`, `run_requests` and
   their callers (the full list with its count goes into the commit message). Order and "where the gone items
   stood" stay exactly as they are; the requests of a nested view call run afterwards with the same port.
4. **The list's own entry points that reach the views become the pane's.** The foreground task that wakes on the
   workers is the pane's: it drains the views' channel (`ViewLink`, now the pane's, decision 11) and calls
   `FileList::receive(views)` for the list's channel (which stays the list's: listing, icons, sizes, search,
   watcher). The settings observer is the pane's (`sync_look` may switch the mode). Timers that only repaint or
   rebuild the shown order (filter delay, type-ahead expiry, `repaint_after`) stay in the list: after 2 they reach
   no view.
5. **The window goes through the pane where views are involved.** `TabContent::pane` is the door for every call
   that may change the folder, the items or the mode (navigate, refresh, go up, file changes, search start, mode,
   look) and for every question only a view answers (the 43 reads: zoom, view commands, item targets of picks,
   context anchor, hit test, status, drop target, the classic header's columns). Calls that touch only the model
   (selection, compare marks, find text) stay on `Entity<FileList>`. F1/F2 later shape these two doors; E2 only
   moves the calls.

Steps (each builds, clippy-clean, committed and pushed on its own; manual checks in the headless sway session):

- [x] E2.1 Pull becomes push (2): the list still owns the views; behavior unchanged. Check: filter in the landscape
  keeps the beams' folders, timeline filter scope, type-ahead marks expire. Done as: `ViewSpec::marks_type_ahead`
  and `ViewSpec::filter_marks` (the modes whose view marks the filter's matches: FSN), read through the registry by
  mode; the landscape hands its scan's tree to the list as `ListRequest::KeepWhileFiltering(KeptFolders { mode,
  keep: Rc<dyn FolderKeep> })` (set with a new tree, cleared on a new folder), which the list's `Finding` asks with
  the filter's text; the details view's paint tells `request_media` whether it shows a media column.
  `filter_scope`, `marks_type_ahead`, `kept_while_filtering` and `FilterScope` left `ViewQueries`.
- [x] E2.2 The pane becomes the door (4, 5) while the views are still in the list: the pane owns the worker task and
  the settings observer, the window's view-related calls go through pane methods that forward to the list. Pure
  routing; the inventory of moved calls goes into the commit message. Done as `list/pane/`: `ListPane::make` makes
  the list in its pane (the pump's wake, the foreground task and the settings observer are the pane's; the list's
  `Pump` keeps only the channels), `door.rs` forwards the 26 changes (`navigate`, `show_folder`, `go_up`,
  `files_changed`, the find box, mode, look, zoom, view commands, `run_view_op`, …) and answers the 15 view
  questions through `ShownList` (the list through `Deref`, plus `targets`, `context_anchor`, `status_text`,
  `chrome_stamp`, …); the column menu is the pane's. Those 41 `FileList` methods are `pub(in crate::list)`, so the
  window can only reach them through the pane (`WinRead::active_pane`, `target_pane`, `all_panes`,
  `Workspace::pane_of`, `Tabs::shown_panes`).
- [x] E2.3 The views move (1, 3): `ViewStates` into the pane, the `ListViews` port, the list's signatures take it.
  `FileList` has no `views` field any more. Check: scape's camera flies out of the left folder, plat and metro
  animate removed items after a watcher batch, metro/timeline follow `FoldersChanged`, every view's `enter`/`leave`.
  Measure: frame (details, icons, timeline, landscape), watcher batch of 1,000 changes, filter per keystroke.
  Done with one deviation: the port is the concrete `&mut ViewStates` (no `ListViews` trait; the list's only
  caller is its pane, a trait would add dispatch and no second implementation). 98 `FileList` functions take it
  (list in the commit message); `ListPane::with_list` leases the list with the pane's views. The element's drag
  and drop listeners (`pane/drop.rs`, `impl DragSource for ListPane`) and the search's pause timer
  (`set_find_text` returns the pause, the pane runs `poll_find`) moved into the pane, since both reach the views.
- [x] E2.4 The views' pump in the pane (decision 11): `ViewEnvelope`s go straight to the pane's views; `FileList`'s
  pump holds only the list's workers. Done as: `ListPane::make` makes the views' channel and hands its `ViewLink`
  to `FileList::new` (the views' workers start in the list's `ListCore`); the pane keeps the receiver and, after
  the list's results, gives each envelope to `FileList::view_receive` with its views. Both share the one wake.

#### E2b design (2026-12-02, after E2.4; waits for the user's go)

`ListCore` (`filemar-view/src/core/list_core.rs`, 12 fields) splits into the list's data and the pane's
presentation. Measured at `7ccc080c`:

- **The views read both halves everywhere.** In the view crates 593 lines read the model through `vcx.core`
  (content, listing, shown, sel, deep, parts, folder, place) and 263 the presentation (viewport, pointer, mode,
  palette, focus, view sender, list id); 108 lines name `ListCore` (signatures of view parts and helpers that take
  `&mut ListCore` / `&ListCore`).
- **The model's own work reaches the presentation in 129 lines**, in about 25 functions of `list/`. Most are
  scroll requests: `scroll_mut().to_item` (show the cursor item after selecting duplicates, a pattern, a
  difference, a filter, a mode or zoom change, a reselect), `reset_to` (search results, a new folder, history),
  `after_load` (the memory budget's restore after an unload), `set_keyboard_focus`; besides the scroll offset kept
  in the history and by the budget (`stash`, `unload`), `take_listing` dropping `to_item`, `start_loading` resetting
  the pointer, `window.focus(core.focus())` (filter, rename) and the palette `overlays` sets. Of those functions,
  `select_duplicates`, `select_by_pattern`, `go_to_difference`, `focus_items` and `begin_rename` are called by the
  window on `Entity<FileList>`, `unload` by the memory budget (`budget::enforce`, over `WeakEntity<FileList>`); the
  others are reached from the pane already (navigation, receive, keys, look, paint, drag).
- **The mode is the model's.** It is the view field of the folder's look (`Look::view`), saved per folder and per
  tab, and the model's work depends on it: grouping only in details, which modes mark the filter's matches,
  type-ahead marks, the kept folders' mode, the chrome stamp, the classic header's columns, `load_look` /
  `apply_look_changes` / `set_mode` / `current_look`. The window reads it as `list.read(cx).mode()` (4 places). A
  second pane on the same list (a later split view) shows the same look. So the mode stays in `ListModel`
  (decision 13, a deviation from 3.2), and `switch_mode` stays the list's, as now with the pane's views.

Rejected: a queue of scroll requests in the model that the pane copies into its `ViewState` before each paint (a
second copy of the same state; `take_listing` must drop a stale `to_item` at once, not at the next paint, or it
names another item); a mirror of the scroll offset in the model (two owners of one value).

**Design.**

1. `filemar-view`: `ListModel` (folder, mode, content, shown, sel, deep, the list's id for icon waits) and
   `ViewState` (viewport, pointer, focus, palette, the views' `ViewLink`) replace `ListCore`. A view call borrows
   both through `CoreMut<'a> { pub model: &'a mut ListModel, pub state: &'a mut ViewState }` and `CoreRef<'a>`
   (shared, `Copy`), which keep every accessor `ListCore` has (`viewport_mut()`, `content()`, `parts()`,
   `view_stamp()`, `cursor_anchor()`, …) as one-line forwards. `ViewMut = ViewCx<'a, CoreMut<'a>>`, `ViewRead =
   ViewCx<'a, CoreRef<'a>>`. So the 856 lines that read `vcx.core.x()` stay as they are; the 108 that name
   `ListCore` take `&mut CoreMut<'_>` or `CoreRef<'_>` (a read-only helper called from a mutable context gets
   `core.as_ref()`). The public fields allow disjoint borrows of model and state, which `ListCore` could not.
   `Parts` stays on `ListModel`.
2. The app: `FileList` holds `model: ListModel`; the pane holds `ViewState` beside `ViewStates` in one port
   `Presentation { states: ViewStates, state: ViewState }`, which replaces `&mut ViewStates` in the list's 98
   signatures (mechanical; `views.view_mut(..)` becomes `views.states.view_mut(..)`). `with_views` / `read_views`
   build the `CoreMut` from `self.model` and `views.state` and hand the view `views.states`, as today.
3. The ~25 model functions that reach the presentation take `&mut Presentation` (or `&ViewState` to read), as the
   E2.3 functions take the views; their callers pass it along. The five window calls among them go through the
   pane's door (`door.rs`), like the 26 changes of E2.2; `list.read(cx).focus_handle()` (2 places) becomes the
   pane's. The memory budget registers the pane instead of the list and unloads through `ListPane::with_list`.
   `after_load` (a restore once the listing is read, kept across the unload) leaves `ScrollState` for `Browsing`;
   when the listing arrives the list hands it to `state.scroll_mut().reset_to` as now.
4. The list's paths that touch only the model (selection, compare marks, find text, sizes, the stamp's model half)
   stay on `Entity<FileList>`.

Steps (each builds, clippy-clean, committed; manual checks in the headless sway session):

- [ ] E2b.1 The types split, the owner stays: `ListModel`, `ViewState`, `CoreMut` / `CoreRef` in `filemar-view`,
  `ViewCx` over them, the view crates' signatures adapt; `FileList` still holds both halves (`model`, `state`) and
  builds the `CoreMut` from its own fields. No behavior change. Measure a frame (details, icons, timeline,
  landscape) against `7ccc080c`.
- [ ] E2b.2 `ViewState` moves into the pane (2–4): `Presentation`, the ~25 functions and their callers (the list
  with its count into the commit message), the five window calls and the focus handle through the pane, the budget
  over the pane, `after_load` into `Browsing`. Check: scroll position after back/forward and after a budget unload,
  scroll to the cursor after select duplicates / select by pattern / next difference / filter Enter / mode and zoom
  change, the focus ring after keyboard navigation, the filter's Enter focusing the list, rename starting in view,
  hover and rubber band after a reload. Measure: frame, cached folder switch, filter per keystroke.

E3 then moves the rename field into the pane the same way.

### F. The list's two doors (medium risk)

- F1 `FileList::read() -> ListRead<'_>`: place predicates, core reads, the parts' read APIs; the ~60 one-line
  forwards (`is_remote`, `in_trash`, `has_selection`, …) go.
- F2 `ListCommands`: `target(cmd) -> Option<&dyn CommandTarget>` (the shown view first, then the parts, as the
  window's `commands::Owner`), `run` / `enabled` / `checked`; `app/active_list.rs` keeps only what needs the window
  (dialogs, clipboard formats, favorites); `actions.rs`, `links.rs`, `picks.rs`, `compare_select.rs`, `trash.rs` move
  into the parts that own their commands.

### G. Part logic out of `FileList` (risk rises top to bottom)

- G1 `ListCx` and `FileList::with_part(at, cx, |part, lcx| ..)`, as the window's `with_part` (the mechanism of
  R11): parts get the core, the read facts without themselves, and a request queue.
- G2 `Finding` (filter, search, live results) – measure filter per keystroke.
- G3 `Annotations` (tags, compare, folder sizes, media, summary, colors).
- G4 `LookState` (shared look plus the views' sections, 3.8).
- G5 `Browsing` with `receive.rs` – measure first rows, refresh, watcher batch, cached switch.
- G6 Scan state of scape, timeline, fps and plat onto `ScanSlot` (as metro, space and calendar do).
- G7 `FileList` in `mod.rs` only (parts, `with_part`, pump, `read`, commands, requests); final count.

### H. Window leftovers (low risk)

- H1 `Root`'s parts reached directly in `focus.rs` and `layout.rs` go through `with_part`; `compare.rs`' progress
  task gets a window-bound call.
- H2 `Shells` and `TabMoves` become functions (no state).
- H3 `WinRead::tabs()` returns `Option<&Tabs>` instead of panicking. `WinRead` is the read-only view of the
  window a part gets in `with_part`; its `tabs` field is `None` only when the workspace itself is called (it lends
  out its own tabs and reads them directly), and `tabs()` then panics (`app/part.rs:144`, the only `expect` of the
  app that a wrong call can reach). The 107 callers handle `None` (most with `let Some(..) else { return }`).

## 6. Order, risk, measurement

A → B → C → D → E → F → G → H. B before C because the crate boundary only compiles once the views are free of the
app; B6/B7 before C because metro's board needs the rows component below it; E after D because the pane hosts
views it no longer knows by type; F and G after E because the classic paint is the biggest reader of the parts.

Measure (release build, 100k items, user's Linux hardware, `~/filemar-bench`) before B1, after B6, after E2b, after E4 and
after G5: frame while scrolling in details, icons, timeline and landscape; sort; first rows; cached tab switch;
filter per keystroke. Expected cost of the design: one extra entity update per view call (pane → list) and a
downcast per worker message; both are to be shown below measurement noise. High-risk steps (B6, E1–E4 with E2b, G5) name the
manual checks of the test plan (`git show 87835ce3:docs/test-plan.md`) in their commit message.

## 7. Decisions (2026-12-01, by the user)

1. One crate per view; view states and the rename editor out of `FileList`.
2. Views registered by spec with string mode ids, their own commands and their own settings sections.
3. `ListPane` is its own entity per tab.
4. `NodeTags` and `art` in `filemar-view`.
5. The classic view becomes a crate in this plan (E4, 3.7).
6. `WinRead::tabs()` returns `Option` (H3).
7. Every handling of items, delete included, goes through one interface (`ItemTargets`, 3.6, B5b).
8. `ListCore` is split into `ListModel` (in `FileList`) and `ViewState` (in `ListPane`) (3.2, E2b).
9. The big view states are composition roots of their parts, as `FileList` (3.2, D).
10. The folder's look keeps one section per view; core holds no view's fields (3.8, C5).
11. The views' worker messages have their own pump in `ListPane` (E2).
12. (2026-12-02) No migration of settings or saved looks: filemar has no productive users yet (3.5, 3.8, C5).

Open (proposed 2026-12-02, waits for the user):

13. The shown mode stays in `ListModel`, not in `ViewState` (a deviation from 8 and 3.2): it is the folder look's
    view, saved per folder and per tab, the model's own work depends on it, and a second pane on the same list shows
    the same look (E2b design).

The project's other open decisions are in `docs/todo.md`, "Decisions for the user".
