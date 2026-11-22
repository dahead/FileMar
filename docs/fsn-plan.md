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
| File | place on the pedestal | the tab's sort order, rows from front left, as in the list |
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
     ┌─┐┌─┐┌─┐   ┌─┐┌─┐   ┌─┐      deeper levels: more rows behind,
     └┬┘└┬┘└┬┘   └┬┘└┬┘   └┬┘      never wider than their slot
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
- **Width rule:** no subtree gets wider than a fixed slot (about twice its pedestal, at least a minimum width);
  children that do not fit wrap into further rows behind. Neighbors stay close, depth grows instead.
- File fields on pedestals below the tab's folder are deeper than wide.
- The overview camera fits the width; the front edge of the tab's folder lies at the bottom of the view, so no part
  of the view stays empty.
- The layout is computed once per scan result and prune change, never per frame; a prune glides the rows behind into
  place (functional animation).

## Scan

- As in the original, the whole tree below the tab's folder is scanned, on a worker, breadth first (near levels
  first), links and other file system types not entered, mount points of the same type entered.
- A node budget keeps frames below 4 ms (the original turned chunky above about 1,500 directories); what lies beyond
  it is marked like a pruned pedestal. The budget is a constant, measured on the user's Linux hardware.
- Names are stored lowercase once with the scan, so search needs no per-keystroke conversion.
- Later step, as in the original: a scan database in the config folder, so a revisited tree appears at once and is
  refreshed in the background.

## Navigation

- **Click** selects and flies the object to the middle of the view without turning the view's direction (the
  original's "select and zoom in"); with Ctrl or Shift it only selects.
- **Click on a wire** travels along it to the child (or back to the parent).
- **Double click** opens a file; on a pedestal it warps: the folder becomes the tab's folder and the camera flies onto
  its pedestal.
- **Right click** opens filemar's context menu.
- **Free flight** as in the landscape: dragging looks around, the right button with W/A/S/D walks, the wheel moves
  forward and back. The middle button keeps filemar's meaning (open in a new tab) instead of the original's flying.
- **Keys:** ←/→ along the row, ↑ into the depth to the first child, ↓ to the parent's pedestal, Enter opens, Home
  flies to the overview, Alt+↑ goes to the parent folder.
- **Overview map** as in the original: a hideable panel in a corner with every pedestal from above, the camera's view
  and the search matches; a click flies there, dragging moves.

## Search

- Filter and type-ahead move nothing: non-matching objects fade, matches carry a light beam, the wires to matches
  light up. Matching runs over the whole scanned tree, below 5 ms per keystroke.
- F3 and Shift+F3 fly to the next and previous match and select it.

## In filemar

- `ViewMode::Fsn` with a command in the View menu, the palette and a shortcut; commands for prune, unprune, overview,
  overview map, next and previous match. Texts as i18n ids with `en.po` and `de.po`.
- Core `fsn/`: layout and encoding, reusing `scape`'s math, projection, camera and flights, scan and sky. The scan
  learns the node budget, the lowercase names and the file system boundaries.
- Binary `list/fsn/`: the drawing parts the landscape shares (ground, faces, lines, painter's order) move out of
  `list/scape/` into one shared module that both views use.
- Colors from `theme`: the age ramp per palette; sky and ground in the dark theme in the original's deep blue, the
  light theme its own landscape.
- Animation only for flights, prune and the watcher's changes; never while idle; reduced motion jumps to the end.
- Performance targets as everywhere: frames below 4 ms, filter per keystroke below 5 ms, no I/O on the UI thread, no
  per-item allocation in the frame.

## Steps

1. **Frame:** the mode and command, pedestals, boxes and wires with heights and the age color, the width rule, the
   whole scan with its budget, the overview camera. The user judges it on Linux.
2. **Use:** click with flight, travel on wires, light cones, arrow keys, warp, prune with animation.
3. **Search:** fading, beams, lit wires, F3.
4. **Overview map.**
5. **Remaining states:** tags, cut, hidden, links, no access, more than placed, folder colors, other file systems.
6. **Scan database.**

## Sources

- fsn README (SGI): https://ftp.zx.net.nz/pub/micro/sgi/fsn/README
- Usenet post on fsn, June 1993: https://ftp.ludd.ltu.se/mirrors/misc/virtual-worlds/postings/1993/Jun_93/93-06-14.22
