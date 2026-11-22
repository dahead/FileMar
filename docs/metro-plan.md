# Plan: the metro map view

A new 2D view of the list, `ViewMode::Metro` ("Metro map", German "Liniennetz"), that draws the folder tree like a
transit network map: every folder is a **station**, the way from a folder to its subfolders is a **line**, each
region of the tree has its own line color, and a **"you are here"** marker shows the tab's folder. Reading a line from
top to bottom reads a path (`/` → `home` → `sysadmin` → `projects`); branching lines are sibling folders. The model
is the reference image the user gave: a light dotted ground, thick flat-colored lines running straight from station to
station, white stations ringed in their line's color, the top station ringed in ink with its name above, bold names
beside the stations, the tab's station filled orange with a soft halo under an orange "YOU" tag. The user named the
flat look of the game Mini Metro as the mood (only the look, no game elements). A first version that drew every
scanned folder with octilinear tracks, pills, crossbars and muted lines (commit a5cb3af) was rejected as looking
nothing like the image.

## Look (as in the reference image)

- **Ground:** plain warm paper (`#F5F0E6`) with a faint dot grid that disappears when zoomed out; dark themes get a
  deep navy night with the same dots, ink turning light.
- **Lines:** thick (10 px at zoom 1), all of one width, flat colors (orange, teal, ink, then red, blue, purple,
  yellow, green), running straight from a station to each child: the main child straight on, the others at an angle.
- **Stations:** white circles ringed in their line's color; the top a larger circle ringed in ink. No crossbars, no
  pills, no muted lines.
- **Text:** bold names (15 px, the top's 19 px) in ink beside the stations; a small gray "+n" after the top's and the
  tab's name counts the subfolders not shown.
- **"YOU":** the tab's station filled orange with a white ring and a soft orange halo, an orange rounded tag with a
  pointer above it.
- **Motion:** "YOU"'s travel along the lines; new stations pop in with a short scale. Never while idle, reduced
  motion jumps.

## Principles

1. **Down is deeper, sideways is siblings.** Never anything else, so every line reads as a path.
2. **A clean map.** A route map, not the whole tree: few stations, only names as text, lines of equal width running
   straight from station to station, no crossings. What does not fit is left out and counted, not squeezed.
3. **A fixed place.** The layout follows only from the tree, the tab's sort order and where "YOU" is; selection,
   filter, search and the camera never move a station.
4. **The map stays while you travel.** Browsing inside the map moves the "you are here" marker along the lines
   instead of drawing a new map, so the user sees where they went.
5. **A file manager first.** Selection, context menu, drag and drop, rename and every command work as in every view;
   the files of the tab's folder are on the departures board.

## Encoding

| Object | Attribute | Shown as |
|---|---|---|
| Folder | itself | station: a white circle ringed in its line's color |
| Folder | parent and child | a straight line from the parent station to the child station |
| Top of the map | the anchor folder | a larger station ringed in ink, its name above it |
| Line | each subfolder of the top station | one line color; it runs on down its folder's biggest subfolder |
| Tab's folder | where the tab is | station filled orange with a halo, "YOU" tag (i18n, German "HIER") above it |
| Way | from the top to "YOU" | always shown: it branches off the line where it leaves the biggest subfolders |
| Tab's folder | its subfolders | shown as stations fanning out below "YOU" (where one can go next) |
| Folder | subfolders not shown | a gray "+n" after the name of the top and of "YOU" |
| Folder | filemar folder color | that color for its line and everything below it (inherited) |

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
                      ( / )                       top station, name above
                    ╱   │   ╲
                  ╱     │     ╲
         home  ●        │       ●  etc            level 1: one line color per folder
               │        ● var
     sysadmin  ●        │                         names point away from the map's middle
               │      [YOU]
     projects  ●        ●  log                    a line read downwards is a path
```

- **Orientation:** left to right (default), or top-down as in the image as a setting ("Vertical metro map" in the
  View menu and the palette, enabled in this view, like the timeline's "Vertical timeline"). The layout is computed
  once in level/sibling coordinates and only mapped to the screen per orientation; names stand below the stations
  in left to right.
- **Which folders:** the top shows up to 8 subfolders (the biggest, in their order, always with the way to "YOU");
  each of them starts a line that runs on through its folder's main child (the subfolder with the most folders
  below it) as deep as the scan read; besides the main child only the way to "YOU" branches off, and "YOU" shows up
  to 8 of its subfolders. Everything else is counted in the "+n".
- **Main child:** on a line the main child stands straight below its station; at the top and at "YOU" the middle one
  of the shown subfolders does, so the lines fan out evenly to both sides.
- **Levels:** the first level stands farther from the top (150 px top to bottom, 240 left to right) than the deeper
  ones from each other (100 and 200), so the top's fan stays steep.
- **Packing:** subtrees are placed side by side with contours (Reingold–Tilford): a subtree only takes room on the
  levels it really reaches. One pass over the stations, O(n). Since subtrees keep their order on every level,
  straight lines never cross.
- **Names** stand to the side that points away from the top station's middle line (left for the left half, right for
  the right half, as `home` and `etc` in the image); the top station's name stands above it (above the "YOU" tag
  while the tab is there), left to right before it.
- **Unfolding:** a click on a "+n" shows all subfolders of that station; the layout glides to the new places.
- **Camera:** the map comes in fitted to the view (the top station at the top), never below zoom 0.75, so a big map
  scrolls instead of shrinking. The wheel scrolls up and down, Shift+wheel sideways, Ctrl+wheel zooms around the
  pointer; dragging the free ground pans. The station of "YOU" is scrolled into view after navigating; the camera
  stays when "YOU" moves.
- The layout is computed when a tree arrives, the orientation changes or "YOU" moves, never per frame; label widths
  are measured once per tree.

## The anchor (top of the map)

- When the view is switched on, the tab's folder becomes the **anchor**, the top station of the map.
- Navigating to a folder **below the anchor** as deep as the scan read (double click on a station, the address bar,
  back and forward, a link) keeps the anchor; the map shows the way there and "YOU" travels along the lines to the
  new station (about 250 ms, ease-out). Reduced motion jumps.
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
- Its width comes from `theme::metro`; the divider can be dragged and the width is a setting. A view narrower than a
  minimum leaves the board out (the list's files stay reachable by switching the view).

## Interaction

- **Click** on a station selects it (a subfolder of the tab's folder is a list item; any other station is picked like
  the FSN view's scanned items, so open, open in a new tab or window and copying its path work); Ctrl and Shift add
  as in every view.
- **Double click** goes there (the tab navigates, recorded in its history; inside the map "YOU" travels, else the
  map changes its anchor). On "+n" it unfolds.
- **Middle click** opens the station in a new tab, **right click** opens filemar's context menu.
- **Keys:** the arrow pointing deeper (↓ top to bottom, → left to right) to the main child, the opposite one to the
  parent station, the other two to the neighboring siblings, Page Down and End along the line to its terminus, Page
  Up and Home to the top station; the first key starts at "YOU". Shift adds the station to the selection, Ctrl moves
  only the focus, Ctrl+Space toggles it. Enter goes there, Alt+↑ is the parent folder as everywhere, type-ahead jumps
  to the next station whose name starts with the typed text, Esc lets picked stations go. Tab moves between map and
  board.
- **Folding:** besides the click on "+n", the FSN view's fold commands work on the map: "Show pruned subfolders"
  (Ctrl+Shift+L) unfolds the selected stations (without one, the top and "YOU"), "Prune subfolders" (Ctrl+Shift+K)
  folds the selected unfolded ones again (without one, all). The unfolded stations are forgotten with the anchor.
- Hover shows the tooltip (name, items, size, newest change) after the usual tooltip delay.

## Scan

- The anchor's subtree is scanned on a worker with core `scape::scan` (breadth first, parallel batches, links and
  other file systems not entered), with limits fitting a map: 6 levels, 1,500 folders in total, 100 subfolders per
  folder (the map shows at most 8 of them), no files kept, only each folder's entry count and size summed for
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
- Core `metro/` (pure logic, no UI): `layout.rs` (which folders, main children, line colors, contour packing, label
  sides). Input is the scan's `Tree`, the label widths and the node of "YOU"; output is a flat vector of stations,
  no per-node allocation.
- Binary `list/metro/`: `mod.rs`, `scan.rs`, `paint.rs` (ground dots, lines, stations, labels, "YOU"), `input.rs`
  (mouse, keys, camera), `travel.rs` (the marker's travel and the gliding layout through `anim`), `board.rs` (the
  departures board). Every file below 600 lines.
- `theme::metro`: line palette and ground color per theme (light and dark), station, ring and line sizes, level
  gaps, name limits, the fold limit, the travel duration. Colors only from the palette, sizes only from metrics.
- Setting `metro_vertical` (default off) with the command `Cmd::MetroVertical`, like `timeline_vertical`.
- Painting with the list's `Painter` (`polyline` for lines, `outlined` for stations, `polygon` for the tag's
  pointer, bold `Size::Map` names); only what is inside the viewport is painted.
- Animation only for "YOU"'s travel, folding and live changes; never while idle; reduced motion jumps to the end.
- Performance targets as everywhere: layout of 1,500 stations below 2 ms, frames below 4 ms, filter per keystroke
  below 5 ms, no I/O on the UI thread. Numbers only from the user's Linux hardware.

## Steps

1. **Frame** (done): mode and command, scan, layout with main lines, packing and routing, stations, lines, labels,
   colors, "YOU", camera. The user judges the look on Linux.
2. **Use** (done): selection, hover tooltip, double click with the anchor rules and "YOU"'s travel, keys, context
   menu, middle click, folding with "+n".
3. **Departures board** (done): the list's rows in two columns under a dark title band, divider with a saved width,
   Tab between map and board, drops onto stations.
4. **States and search** (done): cut, hidden, links, no access, other file systems, tags, folder colors; fading,
   highlighted routes, next and previous match.
5. **Live changes** (done): the watcher's changes of the tab's folder grafted onto the tree, a refresh or showing
   hidden items reading the same map again; new stations grow, gone ones shrink, the layout glides.

## Decisions of the user (2026-11-22)

1. **Anchor:** the map stays while the tab browses inside it and "YOU" travels.
2. **Files:** the departures board.
3. **Above the anchor:** nothing.
4. **Orientation:** left to right by default, top-down as a setting.
5. **Line colors:** one color per subfolder of the top station, a folder color winning.
6. **Look:** exactly like the reference image (a route map with few stations, straight lines, rings in the line's
   color, bold names, "YOU" filled orange with halo and tag); Mini Metro only as the mood.
