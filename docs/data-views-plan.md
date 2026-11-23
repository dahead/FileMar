# Plan: five data views (icicle, treemap, sunburst, calendar, library)

Five new views of the list, each a `ViewMode` of its own with a View menu entry, a command, a toolbar View button
entry and a choice in Settings → View → Default view, so the View menu then lists sixteen views. The user chose all
of them on 2026-11-23, with the decisions below.

| View | `ViewMode` | English / German name | Answers |
|---|---|---|---|
| Icicle | `Icicle` | Icicle / Eiszapfen | Where does the space go, with names readable? |
| Treemap | `Treemap` | Treemap / Kacheldiagramm | Where does the space go, at a glance? |
| Sunburst | `Sunburst` | Sunburst / Ringdiagramm | Where does the space go, as rings? |
| Calendar | `Calendar` | Calendar heatmap / Kalender | When was something changed here? |
| Library | `Library` | Library / Bibliothek | What lies in this folder and its subfolders? |

## Principles

1. **A file manager first.** Selection, context menu, drag and drop, rename, type-ahead and every command work as in
   every view; what is drawn stands for real items.
2. **Live, nothing saved.** Every scan runs on a worker when the view comes in or the folder changes, is cancelled
   when another starts and is never written to disk (the user rejected saved scans for good). The watcher's changes
   reach the shown level at once; deeper changes wait for a refresh (F5).
3. **Never blocks.** The window stays usable while a scan runs: the view shows its running totals and can be left,
   browsed away from or refreshed at any time. Server folders, search results and virtual folders show only the
   list's items (no scan).
4. **Performance.** One flat tree in arenas (core), layouts into reused buffers, only what is in view painted,
   frames < 4 ms on 100,000 files, no I/O on the UI thread.
5. **Functional animation.** Zooming into a folder and back glides (~200 ms, ease-out, interruptible); nothing moves
   while idle; reduced motion jumps.
6. **Colors from the theme.** File classes (core `scape::class::FileClass`) and folder colors give the hues, the
   palette the ground and text; no magic numbers in widgets, all sizes in `theme::metrics` or a view module of
   `theme`.

## The three space views (icicle, treemap, sunburst)

They share one **size scan** of the tab's folder (the "root" of the view): core `disk_usage::scan` (complete
recursive sizes, every folder, the 24 largest files per folder and the rest summed up in one "smaller files" node),
started when one of the three views comes in and kept while the user switches between them, so switching is
instant. Folders of other file systems are counted as a folder and not entered (as Disk usage does). While the scan
runs, the view shows the running totals ("Scanning … 12.4 GB in 80,123 files", about five times a second).

Common behavior:

- **Focus folder.** The view shows one folder (its "focus") and everything below it down to a level limit; a double
  click on a folder (or Enter) zooms into it *and* browses the tab there, Backspace / Alt+↑ zooms out and browses
  up. Inside the scanned root the zoom glides and reuses the scan; above the root a new scan starts.
- **Click** selects an item (Ctrl toggles, Shift adds); items in the tab's folder are the list's own selection,
  deeper ones are *picked* items as in the landscape (Open, Open in new tab, Open file location, Copy path, Copy name,
  drag).
- **Hover** lights the item and its ancestors, a tooltip shows path, size, share of the parent and of the focus, file
  count.
- **Text** never drawn where it does not fit; truncated in the middle with the extension kept.
- **Color** by file class for files, folders tinted by their largest class blended toward the ground the deeper
  they are; a filemar folder color overrides and is inherited. "Smaller files" are gray and hatched.
- **Status bar:** "Scanning … 12.4 GB in 80,123 files", then "24.1 GB in 120,000 files".

### Icicle

The user's favorite for readability: one **row per level**, the focus folder as the full-width top row, its children
side by side below it, each **as wide as its size**, and so on downward (a flame graph upside down). Names stand
horizontally inside the bars, with the size right-aligned where it fits. Rows are 24 px; as many levels as fit the
height (at least 6). Bars narrower than 2 px are not drawn but summed into a gray tail at the end of their parent.
Ctrl+wheel zooms horizontally around the pointer, dragging pans, so narrow bars can be read without changing the
focus.

### Treemap

Squarified layout (as in Tools → Disk usage, the layout moved to core so both use it): **areas are sizes**, folders
nest with a name strip at the top and a cushion-like shading per level so the nesting reads, files are flat tiles with
their names centered where they fit. Three levels below the focus, deeper ones as plain areas. Click a folder's name
strip to select it, a double click zooms.

### Sunburst

The focus is the **center disc** (its name and size in it), each level a **ring** further out, every item an arc
whose angle is its size (Filelight, DaisyDisk, Baobab). Five rings; arcs under 1° are summed into a gray rest arc.
Names are written along arcs that are long enough (tangential, not rotated past upright) and otherwise only in the
tooltip and the legend: a **list beside the chart** (right, resizable like the metro map's departures board) shows the
hovered or selected folder's children with size bars, so labels never have to be squeezed in.

## Calendar heatmap

A GitHub-contribution-style grid: **one square per day**, columns are weeks (Monday first, as the locale's first
weekday), rows the weekdays, months labeled above, one block per year from the newest year down, the color getting
stronger with the number of files changed that day (five steps of the accent color, zero is the empty ground color).

- **Files counted:** everything in the folder **and its subfolders**, read by a worker scan (core `calendar`, new): one
  compact table of files (folder index, name in an arena, size, the three dates), counts per day for each date.
- **Date:** switchable between **Date modified** (default), **Date created** and **Date accessed**, as three radio
  commands in the View menu, the context menu of the empty ground and the palette; switching recounts from the table
  without a new scan. A date the file system does not record falls back to the date modified.
- **Click a day** (or a range with Shift, a week by its column head, a month by its label): the files of that day
  appear in a **list beside the calendar** (like the metro map's departures board: name, folder below the root, time,
  size), where they can be selected, opened, dragged and given the context menu. A double click on a file there
  opens it, on its folder name browses there.
- **Hover** shows a tooltip with the date and "12 files, 34 MB".
- Keyboard: arrows move the day cursor, Shift extends, Enter shows the day's files, Home/End jump to the first and
  last day with files, Page Up/Down a month.

## Library

Files are **books**, folders are **shelves**: a bookcase that scrolls vertically.

- **Shelves:** the folder's own files fill the first shelf (labeled with the folder's name); then **one shelf per
  subfolder**, labeled with its name and item count on a brass plate at its left end.
- **Books:** standing upright; the **spine's thickness is the size** (logarithmic, 6 to 40 px), its height by kind
  (paperback documents, tall image and video volumes, wide archive boxes are not books but cartons), its color by file
  class with the folder color as the shelf's paint; the name runs up the spine where the spine is thick enough, else in
  the tooltip. E-books (`.epub`, `.mobi`, `.azw3`, `.pdf`) show their cover thumbnail on a face-out book at the shelf's
  start where the thumbnailer can make one.
- **One shelf width per subfolder:** a subfolder's shelf shows at most one shelf width of books, then a **"+N more"
  end piece**; a double click on the shelf label or the end piece enters the folder.
- **Lazy, never blocking:** subfolder contents are read on a worker only when the shelf scrolls into view; until
  then the shelf shows only its name and item count (from the list). Slow or network volumes never block the view; a
  shelf that is still reading shows a calm placeholder row of book outlines.
- **Sub-subfolders** appear as **closed archive boxes** at the end of their shelf; a double click enters them. No
  deeper expansion.
- **Empty subfolders** show an empty labeled shelf.
- **Drag and drop:** dragging books onto another shelf moves them into that subfolder (Ctrl copies, as everywhere),
  through the normal file operations, so it is undoable; while dragging, the target shelf lights up.
- **Selection may span several shelves.** Books on subfolder shelves are selected together with the list's own
  items (a cross-folder selection of paths kept by the tab). Every command works on all of them. When switching to a
  classic view, the selection is kept: the list shows its own selected items, and the status bar adds "and 5 selected
  in subfolders" (a click on it switches back to the library); browsing elsewhere or a plain click lets those go.
- Keyboard: arrows move along the books and from shelf to shelf, Enter opens, type-ahead finds a book by name on
  any loaded shelf.

## Steps

1. **Icicle** with the shared size scan (`list/space/`: scan state, focus, picking, tooltip, status; `list/icicle/`),
   the commands, i18n (en, de), settings default view.
2. **Treemap**: the squarified layout moved to core (`disk_usage::squarify`, the Disk usage dialog uses it too), the
   view in `list/treemap/`.
3. **Sunburst** with its side list, `list/sunburst/`.
4. **Calendar**: core `calendar` scan and day counts, the date setting and its commands, the view with its day list,
   `list/calendar/`.
5. **Library**: lazy shelf reading, books and boxes, the cross-folder selection kept in the classic views, drag
   between shelves, `list/library/`.

Each step builds on Linux and is checked with `cargo clippy --workspace --all-targets` and the platform crate's
Windows cross check, then committed and pushed on its own.

## Status (2026-11-23)

All five steps are done: core `space` (`Spans`, `node_of`, `folder_colors`, `icicle`, `treemap`), the list's `list/space/` (shared scan, focus and glide in `mod.rs`, `pick.rs`,
`input.rs`, `paint.rs` dispatching to `icicle.rs`, `treemap.rs` and `sunburst.rs` with its side list in
`sun_list.rs`) and `theme/space.rs`; core `calendar` (`days`, `scan`), `list/calendar/` and `theme/calendar.rs`;
core `library`, `list/library/`, the selection below the folder in `list/deep.rs` and `theme/library.rs`.
The treemap's nested layout is core's own; the Disk usage dialog keeps its layout for now.

How the library was built:

- maynard got `Window::with_rotated_text` (glyphs turned on the GPU through the mono sprites' transformation, which
  the WGSL and HLSL shaders already clip correctly; no subpixel antialiasing for turned glyphs, and `ShapedLine`
  no longer culls them by their upright bounds), so names run up the spines (`Painter::line_up`).
- Core `library`: `Volume::of` (paperback, tall for images and videos, carton for archives, face-out e-book for
  EPUB, MOBI, AZW3 and PDF, box for a folder; `FileClass` now knows `mobi` and `azw3`), `spine` (6 to 40 px from
  1 KB to 10 GB, logarithmic), `Shelf` (a subfolder read into a core `Listing`, sorted on the worker with the tab's
  sort order, e-books first and boxes last), `read_shelf` (stops when cancelled), `fill` (how many volumes one width
  takes with room for the end piece) and `rows` (the first shelf's volumes broken into boards).
- Measured with a throwaway program: `/usr/lib` (4,412 items) read and sorted as a shelf in 11 ms.
- The bookcase is a column of boards of one height (128 px): the first shelf's boards (the folder's own files,
  wrapped), then one board per subfolder. Only the boards in view are laid out each frame; the first shelf's row
  breaks are cached by items and width.
- Shelves in view are read by at most four workers at once; one that leaves the view while read is cancelled. A
  refresh, a sort change, an operation that changed a subfolder (`library_folders_changed`) or a watcher update of
  it marks its shelf stale: it stays shown and is read again once in view. Past 400 read shelves the ones seen
  longest ago are dropped. A shelf being read shows a row of book outlines; one that cannot be read says so (the
  plate's tooltip has the error).
- The list has no item count of a subfolder, so a plate shows "…" until its shelf is read, then the count.
- Server folders, search results and virtual folders put every item on the first shelf (folders as boxes).
- The selection below the folder (`list/deep.rs`): folder → name → (folder flag, size), with a version for the
  bars. `has_selection`, `selected_count`, `selected_items`, `selected_paths`, `selected_names`,
  `selected_folder_paths`, `selected_paths_as` and the selection summary include it; Open opens it (one folder is
  browsed into). Rename and Rename multiple are off while it holds anything. It goes with a plain click in a
  classic view, Select none, browsing to another folder or switching to a drawn view other than the library; after
  file operations the selected items in changed folders are looked for on a worker and the gone ones leave, as do
  those a re-read shelf no longer holds. The status bar shows "5 selected in subfolders"; a click on it switches
  to the library.
- Clicks: a selected piece keeps the selection for a drag and is selected alone on release without a drag; Shift
  selects a range, across shelves in the bookcase's order. Keys: ←/→ along the pieces and onto the
  next board, ↑/↓ the nearest piece on the board above or below, Page Up/Down a page of boards, Home/End, Ctrl
  moves only the keyboard, Ctrl+Space toggles; type-ahead looks through the first shelf, the plates and the books
  placed on read shelves.
- A drop goes into a box or a plate's folder, else the folder of the shelf under the pointer (the shelf lights
  up), else the shown folder.

How the calendar was built:

- Core `calendar::Table`: folders (parent, name) and files (folder, name in one string arena, size, the three dates,
  48 bytes each) with the names on disk kept beside where they are not Unicode; `scan::KEEP` = 1,000,000 files, past
  it the days are still counted (`complete` false) and the selected days' files are read by `scan::scan_range`.
  Created and accessed fall back to modified where they are 0. Folders of other file systems are not entered.
- `days::Day` is chrono's `num_days_from_ce`, Monday first (`weekday`), a year's grid `cell` / `day_at` / `weeks`
  (53 or 54 columns). `DayCache` caches the local day per UTC quarter hour (every modern offset and clock change is
  whole quarter hours): one hash lookup per date instead of time zone conversions.
- `DayCounts` per date: sorted days with files and bytes, the years with files (only those are shown, newest
  first), color steps by the fifths of the days' counts. Days after today are drawn fainter.
- The list follows the keyboard's day at once (arrows, Shift extends, Page Up/Down a month, Home/End): Enter does
  not show the day's files as first planned but opens the selected rows like everywhere. Moving into a year without
  files jumps to the nearest shown year.
- The day list's rows: class swatch (no file icons), name, date in the user's format, folder below the root, size;
  root files are the list's items (found through the list's `NameIndex`), deeper ones picks. A drop anywhere on the
  calendar goes into the tab's folder. Weekday labels Mon/Wed/Fri; month labels are the first three letters of the
  language's month names.
- Measured with a throwaway program: `/usr` (269,000 files) scanned in 3.7 s with the portable reader, a month's
  138,000 files found and sorted in 1.3 ms.

How the sunburst was built:

- Rings come from `space::icicle::layout` with `width = 2π` and `min` = 1° in radians: a bar's `x0..x1` is its angle
  range (clockwise from 12 o'clock), its level its ring, the tail the gray rest arc. The icicle's glide (window and
  top row) also zooms the sunburst; the sunburst resets the window to the focus's span every frame, so it never zooms
  along its rings (Ctrl+Plus/Minus only zoom the icicle now).
- Ring position `q = depth(base) + level − top`, ring width `w = r_max / (rings + 1)`, a ring spans
  `max(0, q·w) .. (q+1)·w`: `q = 0` is the center disc, fractional `q` slides rings in a glide.
- Arcs are `Painter::polygon`s (one point per 2°); a `Hit` carries its arc (`sunburst::Sector`) beside its bounding
  box, and `Space::hit` tests arcs in polar coordinates around `Space::center`. The tooltip goes over the hit under
  the pointer (for every space view).
- Names stand horizontally at an arc's middle where a line box fits the arc taken as a straight band (chord long, ring
  thick) tilted by its angle; the center disc shows the focus's name and size.
- The side list (30 % of the width, 220–380 px, left out below 260 px of chart) lists the children of the folder
  **last clicked** in the chart (a file's own folder; arrow keys move it too), reset to the focus when the focus
  changes. Not the hovered one as first planned: the pointer crosses other arcs on its way to the list. Its rows are
  hits (head row level 0, children level 1), hovering a row lights its arc, and the wheel scrolls the list by the
  user's lines per notch. The wheel does nothing over the chart.

## Implementation notes (from the first session)

### Where a new view plugs in

Every place that lists the views or dispatches on them, as done for `Icicle` and `Treemap`:

- `filemar-core/src/settings.rs`: the `ViewMode` variant, and the arms of `icon_size` / `set_icon_size` (0 / nothing
  for drawn views); `filemar-core/src/zoom.rs`: `sizes` (no zoom steps).
- `list/canvas.rs`: the paint dispatch at the start of `paint` and the `Layout::grid` arm; `list/grid.rs` and
  `list/rename.rs`: the grid arms; `rename.rs` also the view's own rename rectangle.
- `app/toolbar.rs` `VIEW_MENU` and `commands/table.rs` (both lists in the same order: the View button is exactly the
  start of the View menu), `prefs/files.rs` (Default view choices).
- `list/look.rs`: `set_mode` (a hook when the view comes in) and `zoom` (Ctrl+Plus/Minus).
- `list/keys.rs` `key_down` (the view's keys first; Enter and Backspace bubble to the commands and `go_up`),
  `list/pointer.rs` `row_at` (`None` for views with their own mouse handling).
- `list/show.rs`: the tooltip overlay (`space_tip` beside `metro_tip`), `area_origin`, and `StatusText::view` (renamed
  from `timeline`; `app/layout.rs` shows it) for what a view says in the status bar.
- `list/drag.rs`: `drop_target` / `find_drop_target` / `drag_left` (the view's drop node joins the "changed" tuple).
- `list/scape/picked.rs`: `has_picked`, `picked_items`, `picked_folders` (picked items of a drawn view; a pick only
  counts while the list has no selection). `list/ops_api.rs` `drag_items` drags the picked items when there are some.
- `list/actions.rs` `context_anchor` (the keyboard's context menu), `list/nav.rs` (`refresh` → `space_refreshed`, the
  watcher's `apply_changes` → `space_changes`), `list/receive.rs` (an `Async` variant and its dispatch).
- A drawn view registers its own window mouse listeners while it paints (`list/space/input.rs` `listen`, like the
  metro map); the classic views' listeners are only registered by their own paint.
- i18n: `cmd.<view>` in the command table, then `cargo run -p filemar-i18n -- update` and the texts in `en.po` and
  `de.po`. Reused ids: `disk.scanning_files`, `disk.size_in_files`, `disk.smaller_files`; new: `space.files`
  (plural), `space.share_of`. Percentages go through `format::decimal` (locale's decimal mark).

### Limits and constraints met

- `list/mod.rs` gave its events (`events.rs`) and folder colors (`colors.rs`) away and has about 480 lines; the
  library adds its field there.
- The painter (`list/text.rs`) turns text only upward (`line_up`, for book spines); names on arcs stay horizontal.
- The painter offers `rect`, `gradient` (angle in degrees, 0 up), `stroke`, `outlined`, `polygon` (any shape,
  tessellated), `polyline`, `circle_*`, `image`, `shape`, `text`, `name_line_in` (shortened in the middle, cached),
  `clipped`. Text sizes: `Size::Body`, `Small`, `Map`, `MapTitle`.
- filemar is never started here: core layouts were checked with a throwaway program in the session's scratchpad
  (its own `Cargo.toml` with `filemar-core` as path dependency, a copy of `rust-toolchain.toml`, `CARGO_TARGET_DIR`
  under `target/` and removed afterwards). The views themselves still need the user's look on real hardware.

### Building blocks to reuse

- Colors: `theme::scape::class_color(class, dark)` (the landscape's class hues), `theme::space::SpaceColors`
  (folder yellow `hsla(0.115, 0.72, …)`, smaller files gray, accent selection, hover veil, text on a fill by its
  lightness), `widgets::controls::rgb` for folder colors.
- `list/space/`: `Space::hit` / `rect_of` over the last frame's `hits`, `space_select` / `space_selected` /
  picks / `space_tip_text` / `node_name`, the focus glide (`Space::current`, `set_focus`), and `paint.rs` as the
  shared frame start and end (sync, items, hover, tooltip, waiting text, listeners).
- The metro map's departures board (`list/metro/board.rs`, about 300 lines) is the model for a side list with its
  own scrolling, selection and divider; the sunburst's side list and the calendar's day list can start simpler.
- File dates: `ItemMeta` (from a `DirReader`) has `modified`, `created`, `accessed` (0 = unknown). Local day
  boundaries: core `timeline::calendar` (`floor`, `next` with `TimeUnit::Days`, labels). The timeline takes its date
  from the sort column (`timeline_source`); the calendar gets its own setting instead, with three radio commands
  whose checked state goes into `app/list_glue.rs` like `Cmd::MetroVertical`.
- `FileClass::of` counts `epub`, `mobi`, `azw3` and `pdf` as documents.

### Fixed gaps (second session, 2026-11-23)

- A change the watcher sees in the tab's folder patches that level on a worker from the list's items (core
  `space::patch::patch_level`, `calendar::patch::patch_root`): subfolders keep their scanned contents by name, new
  ones are scanned on their own, gone ones leave; the calendar keeps its picked rows (found again by path) and the
  day list's scroll for the same days. A calendar table that did not keep every file is walked again instead.
- A folder of zero bytes no longer lays out degenerate: its children share it equally, and children of zero bytes
  in a folder with bytes get a sliver at its end (`Spans::new`); the treemap divides an empty folder equally too.
- The gray tail of the narrowest children has a tooltip: how many items it stands for, their size and files.
- In search results the flat chart knows the list item of each node (node `k` is the `k`-th item by size), so same
  names from different folders stay apart, and paths and drops use the item's real folder.
- A library shelf that arrives read in an older sort order is shown and read again in the new one.
- Shift+click in the library selects across shelves in the bookcase's order (on the shelves between, the volumes
  standing on their boards; an unread shelf has none yet).

### Known gaps left

- The Disk usage dialog keeps its own nested treemap layout instead of core `space::treemap` (the user's choice).
- The README gets the new views once the user has seen the library.
- The watcher sees only the shown folder: changes made outside filemar inside a subfolder wait for a refresh (F5),
  in the space views, the calendar and the library alike.
- Covers come only where the platform's thumbnailer makes one for the e-book (else a plain cover with its title).
