# Manual test plan: A1, A2, A5, A6, A8 and the stale-index fixes

Covers every commit from `434f33c8` (A1 step 1a) to `c7f76f2a` (self-test leftovers): A1, A2 and the stale-index
fixes in sections 1–12, A8, N1/A6, A5 and the cleanups after them in section 13. Known-good base for `git bisect`:
tag `pre-a1` (`5058b4e2`, the code of `224e1f03` plus the review document).

How to use it:
- Run a **debug build** first (`cargo build`): the debug-only checks (compare view's file = item, platformer
  level check) report there. Then repeat the marked `[R]` checks in a release build (`cargo run --release`).
- Each check: *do this* – **expected** (commit it tests). A panic, a wrong file opened or deleted, or a view that
  stops reacting is a failure; note the check and the commit.
- "Renumbering refresh": add a new file to the shown folder from outside (terminal: `touch new.txt`), then press
  F5. A refresh with the same names keeps the item numbers and tests nothing.
- Work in a scratch folder with ~50 files and ~10 subfolders (some pictures, some duplicates, some tagged). For
  section 13 on Linux also a folder whose name is not valid UTF-8: `mkdir $'bad-\xff-name'` (bash), with a
  subfolder `mkdir $'bad-\xff-name/inner'`.

## 1. Details, list and icons (classic views)

- [ ] Open folders, sort by each column, filter, group by type/date/tags – **as before** (`b3c29e72`, `91ea989c`,
  `327a5e7f`).
- [ ] Details: resize and reorder columns, switch views and back – **header state kept** (`91ea989c`).
- [ ] Rubber band with and without Ctrl while a large folder still loads – **selection follows the band, no
  panic** (`aaeea337`).
- [ ] Select some files, filter them out, clear the filter – **hidden ones left the selection** (`aaeea337`).
- [ ] Group by type, add a file with a new extension and remove one with another extension from outside, press F5
  – **every item in its right type group** (`40c8271c`).
- [ ] Tag files, then search in that folder; open another folder – **no tag dots on hits or on the loading
  folder; right dots after F5; sort by tags right** (`84d42a3c`, `48f32898`).
- [ ] Show Dimensions and Duration columns, scroll, press F5 during it – **columns fill, no wrong values**
  (`48f32898`).
- [ ] Calculate folder sizes, press F5 during the calculation; sort by size – **sizes arrive and stay**
  (`7113b17e`, `48f32898`).
- [ ] Folders with a color, drives in This PC; press a renumbering refresh – **colors and drive icons stay on the
  right items** (`996c7cc4`). [R]
- [ ] Rest the pointer on a truncated name until the tooltip shows, press Alt+Left – **no panic** (`aaeea337`).
- [ ] Cut files (Ctrl+X), then F5 – **cut items faded, the right ones** (`327a5e7f`).
- [ ] Rename a file with F2 while the watcher refreshes – **rename stays on that file** (`b3c29e72`).
- [ ] Open a folder with a saved view, then a folder without – **saved and default looks apply** (`e4631e4c`).
- [ ] Search by name, Details view – **the column header reads "Folder" (German: "Ordner"), not
  `list.core.folder`** (`c1b9e708`).

## 2. Landscape and FSN

- [ ] Open both views, fly around, click, double-click, type-ahead, rename (F2), context menu – **as before**
  (`6dfdccd5`, `6e8a0e48`, `9b08cc95`). [R]
- [ ] Click on the open rename field – **the field stays, nothing else is picked** (`6dfdccd5`).
- [ ] Drag files onto a folder platform – **drop target lit, files move there** (`1ceed178`).
- [ ] Choose a road; add a file from outside; press F5 – **the road is let go, no jump to another folder's
  road** (`46bbc4c7`).
- [ ] Choose a road; F5 without changes – **the road stays chosen** (`46bbc4c7`).
- [ ] Scroll the camera away from the cursor; renumbering refresh – **the camera does not fly back** (`d1c52db2`).
- [ ] Move the cursor with the arrow keys out of sight – **the camera follows** (`d1c52db2`).
- [ ] Create and delete files from outside; drop files onto a folder – **new blocks grow, removed ones sink or
  glide into the folder; no other block grows** (`73f10342`).
- [ ] Show a saved search in the landscape, delete that saved search, press F5 – **no panic, scene rebuilt**
  (`56251d91`).
- [ ] Drag a band or click right after F5 (press both at once) – **no panic** (`f05f7bcf`).
- [ ] FSN: Ctrl+F, the beams to matches, open the picked items – **as before** (`6e8a0e48`).
- [ ] Hover a folder block and the folders behind the platform – **their label reads "Folder" (German: "Ordner"),
  not `list.core.folder`** (`c1b9e708`).

## 3. Timeline

- [ ] Open the timeline: time travel comes in; change unit, zoom, scroll, hover glow – **as before**
  (`862d0d18`). [R]
- [ ] Icons in the timeline and in the details view of another tab – **both shown, no missing icons**
  (`862d0d18`).
- [ ] Drag a band over towers; press F5 while dragging – **no panic, band works after it** (`f05f7bcf`).
- [ ] Drag a file onto a folder segment, open another folder, let a file change there within 5 s – **no panic**
  (`148a363b`, `d22a259c`).
- [ ] Drop files onto a folder segment – **segments fly into the folder** (`d22a259c`).
- [ ] Create files from outside – **their segments grow; no other tower grows after a renumbering refresh**
  (`d22a259c`).
- [ ] Scroll away from the cursor's tower, renumbering refresh – **no scroll back** (`d22a259c`).
- [ ] Cursor keys to a tower out of view – **it scrolls or glides there** (`d22a259c`).
- [ ] Navigate into a folder whose saved look is Timeline – **comes in with its time travel** (`e4631e4c`).

## 4. Metro map

- [ ] Open the map: scan, stations, departures board, click, keys, type-ahead, Ctrl+G – **as before; the board
  draws over the map** (`1c4be2f0`, `9b08cc95`). [R]
- [ ] Press F5 or search while the map still scans – **the newer tree wins, no older one replaces it**
  (`414266ea`).
- [ ] Press F5 and click or Ctrl+G at once – **nothing or the right item, no panic** (`a4ee0b2a`).
- [ ] Navigate into a folder whose saved look is Metro – **map anchored there and scanned** (`e4631e4c`).
- [ ] Change this folder's saved view in another tab while this tab shows it – **no new scan** (`e4631e4c`).
- [ ] Leave the map and come back – **shown at once, no new scan** (`8ea3a1fe`).
- [ ] Close the tab while it scans – **the scan stops** (CPU drops) (`a8bc08c7`).

## 5. First-person view

- [ ] Walk, aim, fire (select), use, pick up, inventory, automap, Esc – **as before** (`4217db6f`). [R]
- [ ] Walk through a folder door; through the way up – **the same frame shows the new folder; no scan of the
  folder left** (`4217db6f`, `2ae45789`).
- [ ] Open Find, press Alt+Left – **no panic, the list empties** (`07370d79`).
- [ ] Open Teleport, type, delete the chosen file from outside, press Enter – **nothing happens** (`c09711fc`).
- [ ] Beam to a file (weapon) and press a renumbering refresh during the beam – **no landing at another file**
  (`c09711fc`).
- [ ] Renumbering refresh in a room – **files laid out fresh, none swaps another file's spot** (`c09711fc`).
- [ ] Delete a file from outside – **its ghost fades on its own spot** (`c09711fc`).
- [ ] Press F5 and Use at once – **no other file used** (`72d1f476`).
- [ ] Change this folder's saved view in another tab – **the room and the player's spot stay** (`e4631e4c`).

## 6. Platformer

- [ ] Run, jump, ring bells, stacks fan out and gather, cleanup critters, doors, houses, backpack – **as before**
  (`e5001409`, `2ae45789`). [R]
- [ ] Take a door – **the same frame shows the new folder** (`e5001409`).
- [ ] Click a far file, delete it from outside while walking – **the walk stops** (`43fa4e38`).
- [ ] Double-click a far file – **walks there and opens it** (`43fa4e38`).
- [ ] Fan out a stack, F5 without changes – **stays fanned**; renumbering refresh – **gathers** (`43fa4e38`).
- [ ] Ring a bell – **it rings once on the right file** (`43fa4e38`).
- [ ] Switch to the platformer while F5 runs – **arrives at the cursor or the left end** (`43fa4e38`).
- [ ] Open Find, Alt+Left – **no panic**; choose a hit deleted meanwhile – **nothing** (`07370d79`, `43fa4e38`).
- [ ] Thumbnails on, delete pictures, press F5 within half a second – **no panic** (`fb415135`).
- [ ] Press F5 and Delete (Discard) at once; Pick up, Use – **no other file hit** (`72d1f476`).
- [ ] Navigate away from a folder still loading into a folder with a saved Platformer look – **character starts at
  the left end or the folder it came from** (`e4631e4c`).
- [ ] Restore or duplicate a platformer tab, press Esc – **goes to the default view from settings**
  (`e4631e4c`).

## 7. Space views (treemap and the others)

- [ ] Open each space view: scan, hover, click, zoom in and out, go up, open – **as before** (`d141c07c`). [R]
- [ ] Search in a treemap, press Esc, click or Delete before the folder's scan ends – **nothing happens; the
  folder works after the scan** (`7333397a`).
- [ ] Leave the view and come back – **shown at once, no new scan** (`8ea3a1fe`).
- [ ] Close the tab during a scan – **the scan stops** (`434f33c8`).
- [ ] Press F5 and click at once – **no panic** (`c65430b5`).

## 8. Calendar

- [ ] Open the calendar: days, ranges, day list, keys, open – **as before** (`61669062`). [R]
- [ ] Rest the pointer on a day-list row, press Alt+Left – **no panic** (`c65430b5`).
- [ ] Search in the calendar, press Esc, click or Delete before the scan ends – **nothing happens** (`7333397a`).
- [ ] Search in the calendar, delete a hit (this tab or another) – **its row selects or opens nothing**
  (`5702653b`).
- [ ] Leave and come back – **no new scan** (`8ea3a1fe`); close the tab during a scan – **it stops**
  (`434f33c8`).

## 9. Library

- [ ] Shelves, books, plates, hover, click, keys, type-ahead, drag onto a plate – **as before** (`6b0d88ce`,
  `1ceed178`). [R]
- [ ] Calculate folder sizes – **book widths grow as sizes arrive, shelves laid out again** (`7113b17e`).
- [ ] Click while sizes stream in – **click taken** (`7113b17e`).
- [ ] Press F5 and click or type at once – **no panic** (`a4ee0b2a`).
- [ ] Subfolder shelves: select books there – **selection beside the list's, as before** (`aaeea337`).

## 10. Search

- [ ] Search by name and by content – **hits stream in, matching lines shown** (`aaeea337`).
- [ ] Rename a hit – **renamed in place, stays selected** (`aaeea337`).
- [ ] Delete or move hits from another tab – **they leave the results** (`48f32898`).
- [ ] Cut files in a hit folder – **those hits faded** (`aaeea337`).
- [ ] Esc back to the folder – **folder as before, selection by name** (`56251d91`).
- [ ] Saved search: run, rename, delete it, F5 – **as before; no panic** (`56251d91`).

## 11. Trash, tag and compare views

- [ ] Trash: open, F5 – **no wrong "Original location" for a frame** (`49e8efb8`).
- [ ] Trash: restore, purge, Delete, empty – **as before** (`aaeea337`).
- [ ] Tag view: open, F5, untag an item there – **paths right, untagged item leaves on re-read** (`aaeea337`).
- [ ] Compare two folders side by side: marks, chips, sort by marks, subfolder compare – **as before**
  (`aaeea337`, `48f32898`).
- [ ] Change files on one side during the compare – **marks follow, no wrong marks** (`48f32898`).
- [ ] Compare files: duplicates view, group by duplicates, Hash column, checksums, Copy / Export as .txt – **as
  before** (`aaeea337`).
- [ ] Debug build: "Select duplicates" with each rule, "Replace with hard links" – **right files, no debug
  assertion** (`8696eaec`).

## 12. Split view and tabs

- [ ] Split view: each half in another special view, switch focus – **each half keeps its view and state**
  (`8ea3a1fe`).
- [ ] Duplicate a tab in a special view; restore a closed one (Ctrl+Shift+T) – **same view, enter ran once**
  (`e4631e4c`, `5a4a76bf`).
- [ ] Switch views quickly back and forth – **leave runs once; no leftover animation or scan** (`5a4a76bf`).
- [ ] Look changed in the settings window while a tab shows the folder – **metro not rescanned, fps room kept**
  (`e4631e4c`).
- [ ] Close tabs while their views scan (metro, timeline, landscape, platformer, fps) – **workers stop**
  (`a8bc08c7`).
- [ ] Memory budget: many tabs, switch back to an unloaded one by keyboard – **reloads, no panic** (`c65430b5`).
- [ ] Keyboard shortcuts in every special view: plain keys in text fields do not fire (`83a8740e`).
- [ ] Tooltips, zoom (Ctrl+wheel) and context menus in every view (`1ceed178`).

## 13. Navigation, texts and cleanups (A8, N1/A6, A5)

Paths compared component by component, the tab history as paths (A8, `40e9ee62`):
- [ ] Linux: open the folder `bad-?-name`, then its `inner`, then its parent and another folder; press Alt+Left
  until back in `bad-?-name`, then Alt+Right – **each step shows the right folder, never an error or an empty
  list for a path that does not exist**. [R]
- [ ] Linux: hold the Back button (or right-click it) – **the menu lists `bad-?-name`; choosing it opens it**.
- [ ] Linux: with `bad-?-name` in the history, quit and start again – **session restored (tabs and the rest of the
  history are there); the session was not lost**. Back into that folder after a restart is not expected to work
  (the session saves names as text).
- [ ] Rename a folder that is in the Back history from another tab, then press Back – **lands in the renamed
  folder**.
- [ ] Navigate through more than 100 folders, then Back – **steps back through the most recent ones, as before**
  (`VecDeque`, N3).
- [ ] Navigation pane: open a folder that is a favorite or a drive – **its row is highlighted**; Windows VM:
  type the path in other letter case (`c:\users`) – **still highlighted**.
- [ ] Back to a folder seen shortly before – **shown at once from the folder cache, no re-read**.
- [ ] Open a folder from outside (`filemar <folder>` in a terminal, or from another program) that a tab already
  shows – **that tab comes to the front, no second tab**.
- [ ] Compare two folders side by side, open a subfolder on one side, then go up – **the other side follows**.
- [ ] Library view: change a file in a subfolder shown as a shelf from outside – **that shelf updates**.

Dead code removed (N1/A6, `e0011fa0`) – nothing should change:
- [ ] Trash: restore one item and several items – **restored, as before**.
- [ ] Search by name and by content, copy with "keep both", undo – **as before**.
- [ ] Terminal: run `printf '\a'` and a colorful program (`ls --color`) – **no panic, colors right**.

Error texts translated (A5, `f8f3a672`), language German:
- [ ] Compare files: compute the Hash column of a large folder and cancel it; cancel a copy while its conflict dialog
  is open – **any message reads "Abgebrochen", never "cancelled"**.
- [ ] `cargo run -p filemar-i18n -- check` – **no error, no warning** (the other new ids cannot be provoked by
  hand: a damaged update package, an X11 clipboard taken by force, an invalid drive letter, OLE drop errors).

Self-test leftovers removed (`c7f76f2a`):
- [ ] Status bar: text at the left; operation progress, update status and the resize grip at the right end; split
  view – **as before**.

## 14. Windows VM

- [ ] On the VM (PowerShell, `C:\Users\dh\source\repos\FileMar`): `git pull`, `cargo clippy --workspace
  --all-targets`, `cargo build`, `cargo build --release` – **no errors, no warnings**.
- [ ] Debug build: sections 1, 2 (one check each), 5, 6 and 11 quickly – **no panic** (WARP renderer is slow;
  functional checks only, no timings).
- [ ] Trash view and drives in This PC (Windows-specific trash and places) – **as in section 11 and 1**.
- [ ] Right-click menu (native context menu), drag files out to Explorer, drop virtual files (e.g. a mail
  attachment from Outlook) – **as before** (`e0011fa0` removed `windows/input.rs` and `windows/memory.rs`,
  `f8f3a672` changed their error texts).

## 15. Start time with special views restored (Linux, real hardware only)

- [ ] Save a session with one tab each in landscape, timeline, metro, first-person, platformer, treemap,
  calendar and library; quit.
- [ ] Start the release build with `FILEMAR_TRACE=/tmp/filemar-trace.txt` – **usable window < 150 ms** (start to
  usable window in the trace); compare with `pre-a1` built the same way.
- [ ] Switch through the restored tabs – **each special view comes up; scans start only when shown; cached tab
  switch < 1 ms**.
- [ ] Quit with all those tabs open – **exits at once, no worker keeps it alive**.
