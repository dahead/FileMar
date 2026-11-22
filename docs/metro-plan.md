# Plan: the metro map view

A new 2D view of the list, `ViewMode::Metro` ("Metro map", German "Liniennetz"), that draws the folder tree like a
transit network map: every folder is a **station**, the way from a folder to its subfolders is a **line**, each
region of the tree has its own line color, and a **"you are here"** marker shows the tab's folder. Reading a line from
top to bottom reads a path (`/` → `home` → `sysadmin` → `projects`); branching lines are sibling folders. The model
is the reference image the user gave (a light dotted ground, thick colored lines with 45° bends, white stations with a
colored ring, the top station as a larger interchange, names next to the stations, an orange "YOU" tag), drawn in the
flat, calm look of the game Mini Metro, which the user named as the visual goal.

## Look (like Mini Metro)

- **Flat and calm:** a plain warm paper-colored ground (dark theme: a dark slate ground), no shadows, gradients, glows
  or halos; the dots of the reference image only as a very faint grid that disappears when zoomed out.
- **Lines:** thick, all of one width, saturated flat colors from a small palette, octilinear with generously rounded
  bends; a line's end carries a short crossbar (a terminus cap), and where several lines would leave a station side by
  side they run as parallel bands with a small gap.
- **Stations:** white (dark theme: the ground color) with a thick dark outline, the same for every line; an
  interchange is a larger rounded station with a thicker outline. No content color in the fill: the fill is free for
  the selection's accent color.
- **Text:** few, small, quiet labels in the UI font, no boxes behind them; the "YOU" tag is a flat orange rounded tag.
- **Motion:** "YOU"'s travel is shown as a small carriage (a rounded rectangle in the line's color) running along the
  lines to the new station; new stations pop in with a short scale, lines draw themselves out from their parent.
  Never while idle, reduced motion jumps.
- Only the look is taken from the game: no game mechanics, no assets, no passenger shapes.

## Principles

1. **Down is deeper, sideways is siblings.** Never anything else, so every line reads as a path.
2. **A clean map.** Only names as text; lines of equal width, octilinear (0°, 45°, 90°) with rounded bends, no
   crossings. What does not fit is folded, not squeezed.
3. **A fixed place.** The layout follows only from the tree and the tab's sort order (and the folders-first setting
   for the order of siblings); selection, filter, search and the camera never move a station.
4. **The map stays while you travel.** Browsing inside the map moves the "you are here" marker along the lines
   instead of drawing a new map, so the user sees where they went.
5. **A file manager first.** Selection, context menu, drag and drop, rename and every command work as in every view;
   the files of the tab's folder are on the departures board.

## Encoding

| Object | Attribute | Shown as |
|---|---|---|
| Folder | itself | station: a white circle with a thick dark outline, standing on its line |
| Folder | parent and child | line segment from the parent station down to the child station |
| Folder | two or more shown subfolders | interchange: a larger station with a dark ring (like `/` in the image) |
| Folder | no shown subfolders | terminus: the line ends at its station with a short crossbar |
| Top of the map | the anchor folder | interchange with its name above it |
| Tab's folder | where the tab is | flat orange "YOU" tag (i18n, German "HIER") next to its station |
| Region of the tree | each subfolder of the top station | one line color; deeper branches keep it |
| Folder | filemar folder color | that color for its line and everything below it (inherited) |
| Folder | more subfolders than shown | a short dashed spur ending in a gray "+n" station |
| Way | from the top to "YOU" | full color, all other lines slightly muted (no glow) |
| Way | traveled in this tab | the line's thin white center stripe, as on a map's highlighted route |

States beyond the reference image, in the same style:

| State | Shown as |
|---|---|
| selected | station filled with the accent color |
| cursor (keyboard) | focus ring around the station |
| under the pointer | station and its name brighter, tooltip with name, item count, size and date |
| cut | dashed ring |
| hidden | station and line segment translucent |
| link | hollow ring without fill, the segment to it dashed |
| no access | gray station with a red rim, crossed out like a closed station |
| another file system, server | the segment to it dashed in gray (another network), not entered |
| tags | small dots in the tag colors after the name, as in the details view |

## Layout

```
                      ( / )                       top station: interchange, name above
                    ╱   │   ╲
                  ╱     │     ╲
         home  ●        │       ●  etc            level 1: one line color per folder
               │        ● var
     sysadmin  ●        │                         labels point away from the map's middle
               │      [YOU]
     projects  ●        ●  log                    a line read downwards is a path
```

- **Orientation:** left to right (default: siblings stack like rows, so real folder trees stay compact), or top-down
  as in the image as a setting ("Vertical metro map" in the View menu and the palette, enabled in this view, like
  the timeline's "Vertical timeline"). The layout is computed once in level/sibling coordinates and only mapped to
  the screen per orientation; the keys follow it (in left to right, → goes deeper and ↑/↓ are siblings), labels
  stand below the stations in left to right.
- **Grid:** stations stand on rows (one per folder level) and columns. Rows have a fixed pitch from
  `theme::metrics`; a column is as wide as the labels standing in it need (up to a maximum, longer names are
  shortened in the middle, keeping the extension, as everywhere in filemar).
- **Main line:** of a folder's shown subfolders the one with the largest subtree (most folders below it; ties by the
  sort order) is its main child and stands straight below it, so the long ways run as straight lines. The other
  children keep the sort order to its left and right.
- **Packing:** subtrees are placed side by side with contours (Reingold–Tilford on the column grid): a subtree only
  takes the columns on the rows it really reaches, so a short branch can stand below a long neighbor's side. One
  pass over the tree, O(n).
- **Routing:** a straight child is a vertical segment. Any other child leaves its parent with a short vertical stub,
  runs horizontally on a track halfway between the two rows (no station ever stands there), bends 45° into the
  child's column and enters the child vertically; bends are rounded with a radius from `theme::metrics`. Children
  occupy contiguous column ranges below their parent and the tracks of different parents lie between different
  rows, so lines never cross.
- **Labels** stand to the side that points away from the top station's column (left for the left half, right for the
  right half, as `home` and `etc` in the image); the top station's name stands above it.
- **Folding:** a station shows at most 12 subfolders (a constant in `theme::metro`); the rest go into one "+n" station
  at the end of a dashed spur. Clicking it unfolds them, the layout glides to the new places (functional animation);
  folding again (the same commands as the FSN view's prune and unprune) folds the selected stations' subfolders.
  Unfolded and folded stations are kept per tab.
- **Camera:** the map comes in fitted to the view (the top station at the top) and never smaller than a minimum zoom,
  so a big map scrolls instead of shrinking to dots. The wheel scrolls up and down, Shift+wheel sideways, Ctrl+wheel
  zooms around the pointer (like the zoom of every view); dragging the free ground pans. The station of "YOU" is
  always scrolled into view after navigating.
- The layout is computed once per scan result and fold change, never per frame; label widths are measured once per
  layout.

## The anchor (top of the map)

- When the view is switched on, the tab's folder becomes the **anchor**, the top station of the map.
- Navigating to a folder **inside the map** (double click on a station, the address bar, back and forward, a link)
  keeps the map and moves "YOU" along the lines to the new station: up to the common ancestor, then down, about 250
  ms, ease-out, a carriage running the way and the trail stripe drawn behind it. Reduced motion jumps.
- Navigating to the anchor's parent makes the parent the new anchor: the old map becomes one of its lines.
- Navigating anywhere else makes that folder the new anchor (a new map).
- The anchor is kept per tab (not saved with a folder's view).

## Departures board (the files)

- A panel along the right edge of the view, styled like a departures board: its title is the tab's folder ("YOU"),
  its rows are the list's own items in the list's order (sort, the folders-first setting, filter and hidden items
  apply), with icon, name and size.
- The rows are painted with the details view's row painter in a narrow column set, so selection, the cursor,
  rename (F2), drag and drop, icons, thumbnails, tags, cut items and the alternating row colors work as in the
  details view.
- The tab's subfolders are both stations below "YOU" and rows on the board: they are the same list items, so
  selecting one selects both.
- Its width comes from `theme::metrics`; the divider can be dragged and the width is a setting. A view narrower than a
  minimum leaves the board out (the list's files stay reachable by switching the view).

## Interaction

- **Click** on a station selects it (a subfolder of the tab's folder is a list item; any other station is picked like
  the FSN view's scanned items, so open, open in a new tab or window and copying its path work); Ctrl and Shift add
  as in every view.
- **Double click** goes there (the tab navigates, recorded in its history; inside the map "YOU" travels, else the
  map changes its anchor). On "+n" it unfolds.
- **Middle click** opens the station in a new tab, **right click** opens filemar's context menu.
- **Keys:** ↓ to the main child, ↑ to the parent station, ←/→ to the neighboring siblings, Page Down / Page Up along
  the line to its terminus or to the top, Home to the top station, Enter goes there, Alt+↑ is the parent folder as
  everywhere, type-ahead jumps to the next station whose name starts with the typed text. Tab moves between map and
  board.
- Hover shows the tooltip (name, items, size, newest change) after the usual tooltip delay.

## Scan

- The anchor's subtree is scanned on a worker with core `scape::scan` (breadth first, parallel batches, links and
  other file systems not entered), with limits fitting a map: 6 levels, 1,500 folders in total, 100 subfolders per
  folder (the map shows 12 of them before "+n"), no files kept, only each folder's entry count and size summed for
  the tooltip. Started when the anchor changes or after a refresh, cancelled when the tab leaves.
- Server folders, archives, search results and virtual folders are not scanned: the map shows the anchor and its
  subfolders from the list only.
- No scan database: every map is scanned live (the user rejected saved scan files).

## Search

- The filter and type-ahead move nothing: stations that neither match nor lead to a match fade and lose their names,
  matching stations get the accent ring, the lines from the top to the matches keep their full color. Matching runs
  on the names the scan stores in lowercase.
- Next and previous match (the FSN view's commands, Ctrl+G and Ctrl+Shift+G) jump "YOU"'s view and the selection to
  the next matching station in the tree's order.

## Live changes

- The watcher's changes of the tab's folder arrive as in every view: a new subfolder's station grows out of its line,
  a deleted one shrinks away (functional animation), the layout glides. Deeper changes are picked up by the next scan
  (refresh, or when the anchor changes).

## In filemar

- `ViewMode::Metro` with a command in the View menu, the View button of the command bar and the palette; the fold
  and match commands are enabled in this view too. Texts as i18n ids with `en.po` and `de.po` (view name, "YOU",
  "+n" with `tn!`, departures board title, tooltip lines).
- Core `metro/` (pure logic, no UI): `layout.rs` (main children, contour packing, columns, label sides), `route.rs`
  (octilinear tracks with bends, the way between two stations for "YOU"'s travel), `lines.rs` (line colors per region,
  folding). Input is the scan's `Tree`, the label widths and the fold set; output is flat vectors of stations and
  segments, no per-node allocation.
- Binary `list/metro/`: `mod.rs`, `scan.rs`, `paint.rs` (ground dots, lines, stations, labels, "YOU"), `input.rs`
  (mouse, keys, camera), `travel.rs` (the marker's travel and the gliding layout through `anim`), `board.rs` (the
  departures board). Every file below 600 lines.
- `theme::metro`: line palette and ground color per theme (light and dark), station, outline, line and cap sizes,
  row pitch, column limits, the fold limit, the travel duration. Colors only from the palette, sizes only from metrics.
- Setting `metro_vertical` (default off) with the command `Cmd::MetroVertical`, like `timeline_vertical`.
- Painting with the list's `Painter` (`polyline` for lines, `circle_filled` and `circle_stroke` for stations, shaped
  labels); only rows inside the viewport are painted (stations bucketed by row), point buffers reused between frames.
- Animation only for "YOU"'s travel, folding and live changes; never while idle; reduced motion jumps to the end.
- Performance targets as everywhere: layout of 1,500 stations below 2 ms, frames below 4 ms, filter per keystroke
  below 5 ms, no I/O on the UI thread. Numbers only from the user's Linux hardware.

## Steps

1. **Frame:** mode and command, scan, layout with main lines, packing and routing, stations, lines, labels, colors,
   "YOU", camera. The user judges the look on Linux.
2. **Use:** selection, hover tooltip, double click with the anchor rules and "YOU"'s travel, keys, context menu,
   middle click, folding with "+n".
3. **Departures board.**
4. **States and search:** cut, hidden, links, no access, other file systems, tags, folder colors; fading,
   highlighted routes, next and previous match.
5. **Live changes.**

## Decisions of the user (2026-11-22)

1. **Anchor:** the map stays while the tab browses inside it and "YOU" travels.
2. **Files:** the departures board.
3. **Above the anchor:** nothing.
4. **Orientation:** left to right by default (top-down is about four times as wide for real folder trees), top-down
   as a setting.
5. **Line colors:** one color per subfolder of the top station, a folder color winning.
6. **Look:** flat and calm like Mini Metro (only the look, no game elements).
