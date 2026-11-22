# Plan: the FSN view

A new 3D view of the list, `ViewMode::Fsn`, modeled on SGI's File System Navigator (fsn, IRIX, 1992, by Joel Tesler
and Steve Strasnick), the system seen in the film Jurassic Park. The name is the promise: **wherever the original
defines something, the original wins.** Where the original is silent (selection, cut items, tags, search, names),
filemar adds what a file manager needs, in the same style. The existing landscape view (`ViewMode::Landscape`) stays
until the user decides whether FSN replaces it.

## What the original does

From the fsn README and contemporary descriptions:

- Every directory is a **pedestal**; its height is proportional to the size of the files in that directory.
- On top of each pedestal stand **boxes**, one per file: the height of a box is the file's size, its **color is its
  age**.
- The directories are laid out **as a hierarchy**, connected by **wires on which one can travel**.
- The left button **selects and zooms in**; a double click **opens a file or "warps" into a directory**; the right
  button opens the file menu.
- The middle button flies: the farther the pointer moves from where it was pressed, the faster; with Shift it also
  moves up and down.
- An **overview window** (can be hidden) shows all directories and where one is; it selects and moves too.
- The whole tree below the given top directory is laid out from the start; **Prune** makes it smaller.
- It does not cross into another file system type (such as NFS), but crosses mount points of the same type.
- After the first scan it saves a database, so later starts take seconds.
- "Landscapes" choose the colors of sky and ground.

## Principles

1. **Objects, not text.** The only text is names. Size, age, state and amount are height, color, material and place;
   no tooltips and no info panel (the status bar already shows the selection).
2. **A fixed place.** The layout follows only from the tree and the tab's sort order; filter, search, selection or
   the camera never move anything.
3. **Neighbors stay close, the tree grows into the depth.** Lines across half the world are a layout bug.
4. **A file manager first.** Selection, context menu, drag and drop, rename and every command work as in every view.

## Encoding

### From the original

| Object | Attribute | Shown as |
|---|---|---|
| Directory | size of its own files | pedestal height (logarithmic) |
| File | size | box height (logarithmic) |
| File | age | box color: an age ramp from new to old, one per palette |
| Hierarchy | parent and child | wire on the ground from the pedestal to the child's pedestal |

The file type is not shown by color, as in the original.

### Additions (the original is silent)

| Object | State | Shown as |
|---|---|---|
| File | selected | a light cone from above with a bright spot on the pedestal |
| File | cursor item | a stronger light cone |
| File, pedestal | under the pointer | bright edges |
| File | cut | wireframe only |
| File, pedestal | hidden | glass, translucent |
| File, pedestal | link | edges without fill; a linked folder's wire is dashed |
| File | tags | a ring per tag in its color around the foot |
| File | place on the pedestal | the tab's sort order, rows from the back left, read like a page from the camera |
| Pedestal | amount of own files | footprint (the boxes stand on it) |
| Pedestal | filemar folder color | color of its sides |
| Pedestal | more entries than placed | a ragged last row at the back |
| Pedestal | no access | dark, closed top, red rim |
| Pedestal | another file system, server | its own base material, dashed wire, not entered |
| Pedestal | pruned | no children; a short cut wire stub at its back |
| Wire | traveled in this tab | lit (the trail) |
| Wire | path to a search match | lit |

## Layout

```
              horizon (fog)
     ┌─┐┌─┐┌─┐   ┌─┐┌─┐   ┌─┐      deeper levels: many children wrap
     └┬┘└┬┘└┬┘   └┬┘└┬┘   └┬┘      into further rows behind
     ┌┴──┴──┴┐   ┌┴──┴┐   ┌┴┐
     │ C ▪▪▪ │   │D ▪▪│   │E│      level 1: pedestals with their boxes,
     └───┬───┘   └─┬──┘   └┬┘      close side by side
         └─────────┼───────┘
           ┌───────┴───────┐
           │ ▪ ▪ ▪ ▪ ▪ ▪ ▪ │      the tab's folder at the bottom of the view
           └───────────────┘
                 camera
```

- As in the original: the tab's folder in front, each level further back, a folder's children in a row behind it,
  linked by wires. Everything scanned is shown from the start; Prune hides a subtree.
- **Balanced rows:** a folder with many children puts them in several rows behind it, reached by a spine left of
  them, choosing the number of rows that makes its subtree about twice as deep as wide. A fixed width limit was
  tried first and measured: it kept a home folder 69 units wide but made it 28,000 deep. With balanced rows a large
  tree (8,000 nodes) is about 600 wide and 1,200–1,600 deep, where the landscape spreads the same tree about 2,000
  wide; neighbors on the first level stand about 40 units apart on average instead of 125–200.
- The wires fan out straight from the back of the pedestal to the front of each child; rows behind the first fan
  out from the spine.
- File fields on pedestals below the tab's folder are deeper than wide.
- The overview camera fits the width; the front edge of the tab's folder lies at the bottom of the view, so no part
  of the view stays empty.
- The layout is computed once per scan result and prune change, never per frame; a prune glides the rows behind into
  place (functional animation).

## Scan

- As in the original, the whole tree below the tab's folder is scanned, on a worker, breadth first (near levels
  first), links and mount points (another file system) not entered.
- A node budget keeps the frames and the layout's size in bounds (the original turned chunky above about 1,500
  directories): 8,000 nodes, 100 files and 100 folders per folder, about 2,000 folders; scanning a home folder to it
  takes about 20 ms, building the scene below 1 ms. What lies beyond it stays an unread pedestal. Frame times are
  measured on the user's Linux hardware.
- Names are stored lowercase once with the scan, so search needs no per-keystroke conversion.
- As in the original, a scan database: every whole-tree scan is saved in the local data folder (a cache, not roamed:
  `~/.local/share/filemar/fsn`, `%LOCALAPPDATA%\filemar\fsn`), one binary file per folder and scan limits, the 32
  most recently scanned kept. A folder entered in the FSN view shows its saved tree at once (loading 8,000 nodes
  takes about 1 ms), the new scan runs anyway and replaces it, what it added growing and what it removed sinking,
  and is saved. Picked objects stay picked across the swap. A file of another format version, of other limits or
  that does not hold together is ignored; a tree with names that are not valid Unicode is not saved. Tags and cut
  marks are not saved: they come from the tag index and the clipboard.

## Navigation

- **Click** selects and flies the object to the middle of the view without turning the view's direction (the
  original's "select and zoom in"); with Ctrl or Shift it only selects.
- **Click on a wire** rides along it to the child (from the child, back to the parent), lights it on the trail and
  selects the pedestal it arrives at; the wire under the pointer is lit.
- **Double click** opens a file; on a pedestal it warps: the folder becomes the tab's folder and the camera flies onto
  its pedestal.
- **Right click** opens filemar's context menu.
- **Free flight** as in the landscape: dragging looks around, the right button with W/A/S/D walks, the wheel moves
  forward and back. The middle button keeps filemar's meaning (open in a new tab) instead of the original's flying.
- **Keys:** on a pedestal ←/→ go to its siblings, ↑ into the front row of its boxes (without boxes: to the first
  child), ↓ to the parent's pedestal; on a box ←/→ go through its field in reading order, ↑/↓ by a row, out of the
  back row to the pedestal's first child, out of the front row onto the pedestal. Page Up and Page Down go a whole
  level: to the first child, to the parent. Each step selects and flies like a click. Enter opens, Home flies to the
  overview, Alt+↑ goes to the parent folder.
- **Prune** (Ctrl+Shift+K) hides the selected folders' subfolders behind a cut wire stub, **Unprune** (Ctrl+Shift+L)
  shows those of the selected pruned folders again, else of all; the tree glides into its new layout, new pedestals
  grow out of the ground. Pruned folders are kept per tab.
- **Overview map** as in the original: a panel in the view's top right corner with every pedestal from above (the far
  end at the top) and the wires between them, the search's matches, the faded pedestals, the current object framed
  and the camera with its view cone. A click on a pedestal selects it and flies there, a click beside one looks at
  that spot, dragging moves the view across the map; the panel takes the pointer, so nothing behind it is hovered
  or picked. "Overview map" (Ctrl+Shift+U, a setting kept for every tab) shows or hides it; a view too small for it
  leaves it out.

## Search

- Filter and type-ahead move nothing: the filter's text leaves every item in the list (the quick filters still
  narrow it), what neither matches nor stands on or leads to a match fades and loses its name, matches carry a
  light beam, the wires from the tab's folder to the matches light up in the beams' color. Matching runs over the
  whole scanned tree on the names stored lowercase with the scan; the ways are found in one pass over the scene
  and one walk up per match, each platform walked once.
- The filter's summary counts the matches ("12 results") instead of "340 of 340 items".
- Next match (Ctrl+G, and F3 while the view has a match, as in the browsers' find bar; else F3 stays the filter)
  and Previous match (Ctrl+Shift+G, Shift+F3) fly to the match after or before the current object in the tree's
  order, wrapping around, and select it; they work from the filter box too.

## In filemar

- `ViewMode::Fsn` with a command in the View menu, the palette and a shortcut; commands for prune, unprune, overview,
  overview map, next and previous match. Texts as i18n ids with `en.po` and `de.po`.
- Core `scape::fsn`: the layout, building the same kind of scene as the landscape, so `scape`'s math, projection,
  camera, flights, roads, picking and scan serve both views. Each road member stores its own way, so routes, the lit
  trail and gliding work with either layout. The scan learns the node budget, each folder's own size, the lowercase
  names and the file system boundaries.
- Binary: the FSN view runs on the landscape's machinery in `list/scape/` (the landscape and FSN are both 3D views
  there), switching layout, scan limits, colors, the overview and the hinterland by the mode.
- Colors from `theme`: the age ramp per palette; sky and ground in the dark theme in the original's deep blue, the
  light theme its own landscape.
- Animation only for flights, prune and the watcher's changes; never while idle; reduced motion jumps to the end.
- Performance targets as everywhere: frames below 4 ms, filter per keystroke below 5 ms, no I/O on the UI thread, no
  per-item allocation in the frame.

## Steps

1. **Frame (done):** the mode and command, pedestals, boxes and wires with heights and the age color, balanced
   rows, the whole scan with its budget, the overview camera. The user judges it on Linux.
2. **Use (done):** click with flight, travel on wires, light cones, arrow keys, warp, prune with animation.
3. **Search (done):** fading, beams, lit wires, match count, next and previous match.
4. **Overview map (done).**
5. **Remaining states (done):** tags, cut, hidden, links, no access, more than placed, folder colors, other file
   systems. The scanned subfolders' tags come from the tag index (no attribute is read for them), their cut items
   from the clipboard's cut mark; every mount point counts as another file system, a top folder included.
6. **Scan database (done).**

## Sources

- fsn README (SGI): https://ftp.zx.net.nz/pub/micro/sgi/fsn/README
- Usenet post on fsn, June 1993: https://ftp.ludd.ltu.se/mirrors/misc/virtual-worlds/postings/1993/Jun_93/93-06-14.22
