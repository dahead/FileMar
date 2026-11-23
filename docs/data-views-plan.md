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

Steps 1 (icicle) and 2 (treemap) are done: core `space` (`Spans`, `node_of`, `folder_colors`, `icicle`, `treemap`),
the list's `list/space/` (shared scan, focus and glide in `mod.rs`, `pick.rs`, `input.rs`, `paint.rs` dispatching to
`icicle.rs` and `treemap.rs`) and `theme/space.rs`. The treemap's nested layout is core's own; the Disk usage dialog
keeps its layout for now.

Notes for the sunburst (step 3), worked out but not built:

- Rings come from `space::icicle::layout` with `width = 2π` and `min` = 1° in radians: a bar's `x0..x1` is its angle
  range (measured from 12 o'clock clockwise), its level its ring, the tail the gray rest arc. The icicle's glide
  (window and top row) then also zooms the sunburst.
- Ring position `q = depth(base) + level − top`; with the ring width `w` and the center disc's radius equal to `w`,
  a ring spans `max(0, q·w) .. (q+1)·w`, so `q = 0` is the center disc and fractional `q` slides rings in a glide.
  `w = r_max / (rings + 1)`, five rings.
- Arcs are filled with `Painter::polygon` (outer arc, then inner arc back, about one point per 2°); hits get the arc
  (`r0, r1, a0, a1`) beside a bounding rectangle, and `Space::hit` tests arcs in polar coordinates around the chart's
  center. The tooltip rectangle is the hit under the pointer.
- Names are horizontal at an arc's middle where they fit (horizontal room about `|len·cos a| + |w·sin a|`); the rest
  only in the tooltip and the side list.
- The side list right of the chart (fixed share of the width) lists the children of the folder whose arc was hovered
  last (reset to the focus when the focus changes; hovering the list itself does not change it), with a color swatch,
  name, size bar and size; its rows are hits too, so selection, context menu, drag and drop work on them.
- Ctrl+wheel and the wheel do nothing in the sunburst and the treemap; only the icicle zooms along its rows.
