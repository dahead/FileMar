# Manual test plan: A1, A2, A3, A5, A6, A8 and the stale-index fixes

Covers every commit from `434f33c8` (A1 step 1a) to `c7f76f2a` (self-test leftovers): A1, A2 and the stale-index
fixes in sections 1–12, A8, N1/A6, A5 and the cleanups after them in section 13. Known-good base for `git bisect`:
tag `pre-a1` (`5058b4e2`, the code of `224e1f03` plus the review document). Section 14 covers A3 steps 1–5 and
its fixes, `b45997b5` … `54cba3c1`; their base for `git bisect` is `454f4875`. Section 17 covers A3 step 6 and
the fixes after it, `c8d8ea9f` … `c80886be`. Section 18 covers B11 (`194319ee`), section 19 B12, B13, A4 and B14,
`c79cbf92` … `bfc62125`.

Result 2026-11-27: sections 1–13 passed; the tested state is tag `tested-a1-a2` (`454f4875`).

Result 2026-11-27: sections 14, 15 (Windows VM) and 16 (start time) passed; the tested state is tag
`tested-a3-1-5` (`f9a57dac`).

Result 2026-11-27: section 17 (Windows VM) passed, so all of A3 is tested; the tested state is tag `tested-a3`
(`3e193c7b`).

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

## 14. Places (A3 steps 1–5) and the fixes found with them

Extra setup: a zip with a subfolder and a nested zip inside (`outer.zip/inner.zip/x`), a tar, a real folder named
`backup.zip` with a few files, one server (SFTP) with a folder you may write to, a saved search, a tag with tagged
files in two folders, and a compare result of two folders.

Transfer ends renamed (`b45997b5`):
- [ ] Copy, move and delete between a local folder and the SFTP folder, both ways – **as before**.

Copy targets that cannot take items (B1, `967dd59c`), the other half showing This PC, the trash, the tag, the saved
search, the compare view, and a folder inside the zip in turn:
- [ ] Copy/Move to the other half – **disabled**.
- [ ] Drag files onto that tab – **no drop target shown, nothing copied**.
- [ ] Copy To – **the field skips those tabs and stays empty if none fits**; type `::Tag:Red` – **nothing is
  copied, no folder `::Tag:Red` appears anywhere** (Linux: also not in the folder filemar was started from).
- [ ] The other half on the SFTP folder – **Copy/Move to it and drops onto its tab still work**.

Place kept by the list and the tab, the loader as one match (steps 2–4, `9523f0da` … `f1bf4fb0`):
- [ ] Open the zip, its subfolder, the nested zip and the tar – **contents listed, Up leaves each level**.
- [ ] Open the real folder `backup.zip` – **listed as a folder; a file created there from outside appears
  (watched); dropping files onto its tab copies them**.
- [ ] Trash, tag view, compare view, saved search, This PC with drive labels, the SFTP folder – **each shown as
  before**.
- [ ] Quit with tabs in all of them and start again – **every tab comes back with its folder (prefetch at
  start)**.

The list (`bfe8c909`):
- [ ] New folder and paste are disabled in This PC, the trash, tag, compare, search and zip tabs, enabled in a
  local and the SFTP folder.
- [ ] Rename and delete in saved-search results, delete in a compare view, neither in a tag view – **as before**.
- [ ] Up from a drive root (Windows: `C:\`) – **This PC**; Up in the 3D views and their folder labels – **as
  before**.

The app window (`44fc3718`):
- [ ] Tab titles and glyphs of This PC, trash, jobs, tag, search and compare tabs, also with "Show the full path in
  tab titles" – **as before**.
- [ ] Quit with a compare tab open and start again – **comes back like before**.
- [ ] Properties of a drive in This PC – **drive properties**.
- [ ] Save a new search from a folder – **that folder is the default**; Add to shelf – **enabled only where items
  are files on this computer**.

The navigation pane (`9415afc5`):
- [ ] Click an unmounted volume – **it mounts and opens**; click a remembered server – **it connects and opens**.
- [ ] Right-click both – **their menus as before**.
- [ ] Drop files onto a tag row – **tagged**; expanders, tooltips and Enter on a row – **as before**.

The address bar (`e98616e9`):
- [ ] Breadcrumbs of a local folder, the SFTP folder, This PC and each virtual view, and dropping files onto a
  local crumb – **as before; virtual crumbs take no drop**.
- [ ] Edit text (click into the bar) for This PC, the trash, jobs and a compare view – **as before**.
- [ ] Type `This PC` – **opens This PC**; the folder picker on an SFTP crumb – **lists the server folders**.
- [ ] Up button – **enabled exactly where it was**.

Operations, preview, terminal (`4897dace`, `461b96d3`, `3eb96e7b`):
- [ ] Copy to the SFTP folder, delete in the trash – **the lists refresh**; delete on the server – **asks for
  permanent delete**.
- [ ] Preview a file on the SFTP server – **shown** (a local copy, as before).
- [ ] New terminal inside the zip – **opens in the folder that holds the zip**; in the trash, a tag view or on the
  server – **opens in the home folder**.

Thumbnails and item icons at the items' real paths (B2, `25a528e5`, then `4b2191df` building the path only when
an image is asked for):
- [ ] Thumbnails on: tag view, compare view and trash with pictures – **thumbnails shown**; inside the zip – **type
  icons only**.
- [ ] Search with hits in subfolders, thumbnails on – **thumbnails shown**; scroll up and down – **they stay,
  not asked for again**.
- [ ] Windows VM: programs and shortcuts in a tag view and in search hits – **their own icons**.
- [ ] Drives in This PC and the user folders in the home folder – **their own icons, as before**; navigation pane
  icons – **as before**.
- [ ] Library view (ebook covers) and platformer (thumbnails on the walls) – **as before**.

The other fixes:
- [ ] B3 (`d2cd167a`): in a shell tab, go to a folder inside the zip – **opens in a new tab, the shell gets no
  `cd`**.
- [ ] B4 (`5f368a2b`): new rsync pair from the SFTP folder and from inside the zip – **local side empty**; from a
  local folder – **filled in**.
- [ ] B6 (`cc39c1fa`): type `::Jobs` in a folder tab – **jobs view; Back returns to the folder**. Type
  `::Mount:/dev/sdb1` – **"Cannot find"**. Middle-click an unmounted volume or remembered server in the pane –
  **mounts or connects, as a click does**.
- [ ] B5 (`1e92a8f2`), Linux: type `//usr` – **the folder /usr: Up works, a change from outside shows up; with
  write rights (`//tmp`) New folder works**.
- [ ] B7 (`9210a6ef`): in `session.toml` set a tab's path to `sftp://`, start – **the list says "The address needs
  a server name."; New folder disabled; no panic**.
- [ ] B9 (`80008cbf`): a navigation pane row inside the zip (a favorite or recent folder there) – **no expander**;
  rows of local folders – **expanders as before**.

Tags and saved searches without a name (`54cba3c1`), debug build:
- [ ] Quit filemar; in `settings.toml` add a tag `[[tags]]` with `name = ""` and `color = "#E74856"`, and set one
  saved search's `name = ""`. Start with `FILEMAR_TRACE=/tmp/filemar-trace.txt` – **no panic; neither shows in
  the navigation pane; the trace has "settings: entries without a name left out of tags" and the same for
  saved_searches; after the next settings change they are gone from the file**.
- [ ] Settings window, import a backup with such entries – **the question before replacing the settings names
  tags and saved_searches as not readable; after import neither shows**.

## 15. Windows VM

- [ ] On the VM (PowerShell, `C:\Users\dh\source\repos\FileMar`): `git pull`, `cargo clippy --workspace
  --all-targets`, `cargo build`, `cargo build --release` – **no errors, no warnings**.
- [ ] Debug build: sections 1, 2 (one check each), 5, 6 and 11 quickly – **no panic** (WARP renderer is slow;
  functional checks only, no timings).
- [ ] Trash view and drives in This PC (Windows-specific trash and places) – **as in section 11 and 1**.
- [ ] Right-click menu (native context menu), drag files out to Explorer, drop virtual files (e.g. a mail
  attachment from Outlook) – **as before** (`e0011fa0` removed `windows/input.rs` and `windows/memory.rs`,
  `f8f3a672` changed their error texts).
- [ ] Places (A3): start `filemar ::{20D04FE0-3AEA-1069-A2D8-08002B30309D}` – **This PC**; `filemar /select,C:\`
  – **This PC with drive C: selected**; type `\\<server>` and `//<server>` – **the share list of that server**;
  open a share and press Up – **back to the share list** (`e67084f6`, `1e92a8f2`).

## 16. Start time with special views restored (Linux, real hardware only)

- [ ] Save a session with one tab each in landscape, timeline, metro, first-person, platformer, treemap,
  calendar and library; quit.
- [ ] Start the release build with `FILEMAR_TRACE=/tmp/filemar-trace.txt` – **usable window < 150 ms** (start to
  usable window in the trace); compare with `pre-a1` built the same way.
- [ ] Switch through the restored tabs – **each special view comes up; scans start only when shown; cached tab
  switch < 1 ms**.
- [ ] Quit with all those tabs open – **exits at once, no worker keeps it alive**.

## 17. LocalPath and the fixes after it (A3 step 6, Windows VM)

Covers `c8d8ea9f` (A3 step 6), `8a212535` (B10), `1d1e3fc7` (error texts, link drop) and `c80886be` (restored
shell folder); their base for `git bisect` is tag `tested-a3-1-5` (`f9a57dac`). Setup as in section 14 (zip,
SFTP folder, tag, saved search), on the VM in German. Every check also on Linux where it is not marked Windows.

The functions that hand a path to the system (`c8d8ea9f`), in a local folder:
- [ ] Open a file (Enter), Open with (a program from the list), Run as administrator on an `.exe` (Windows) –
  **opens / asks for elevation, as before**.
- [ ] Open in terminal, Open in the system file manager, Create shortcut (Windows: `.lnk`, Linux: a link) –
  **as before**.
- [ ] A custom command and a folder program ("Open with" on a folder) – **start in the shown folder**.
- [ ] Properties of a file (Windows: details tab with version info; Linux: permissions change) and of a drive –
  **as before**; status bar free space – **shown**.
- [ ] Item icons of programs and shortcuts, thumbnails of pictures, search hits and tag view – **as before**.
- [ ] Quick look on a PDF (Windows: system preview handler) – **shown**.
- [ ] Shell: new shell in a local folder – **starts there**; Shell as another user (Windows) – **asks, starts**.
- [ ] Open a file from the SFTP folder (Enter) and edit it – **opens the local copy; saving uploads it**.

B10 (`8a212535`), Windows:
- [ ] Quick look (Space) on a PDF or Office file in the SFTP folder – **the system preview shows the local copy**
  (before: an empty area or a spinner); the same file in a local folder – **as before**; the preview pane with
  "system previews" on – **the same**.

English error texts and links (`1d1e3fc7`):
- [ ] Preview of a text file inside the zip – **"Keine Vorschau für Dateien in einem Archiv"** (before: "Die Datei
  kann nicht gelesen werden: entity not found").
- [ ] In a server folder, inside the zip, in the trash and in a tag view: Run as administrator, Create shortcut,
  Open in terminal, Open in the system file manager, folder color – **disabled** (menu, command bar, palette).
- [ ] A custom command with working folder `::Trash` (Settings, custom commands), run on a local file – **"„…“
  kann nicht ausgeführt werden: Nicht auf diesem Computer"**, no English text.
- [ ] Alt-drag (or Ctrl+Shift-drag) files from a local folder into another local folder – **links created**;
  from a tag view or search hits into a local folder – **links created**; from the zip or the SFTP folder, or
  onto the SFTP folder – **copy or move instead, no link and no error**.

Restored shell folder (`c80886be`):
- [ ] Quit with a shell open in a local folder, start – **the shell starts in that folder**.
- [ ] Quit filemar; in `session.toml` set a terminal's `directory` to `::Trash`, then to `sftp://host/x`, then to
  `""`, start each time – **the shell starts in the home folder, no error**.

## 18. A shell's folder on another computer (B11)

Covers `194319ee`; its base for `git bisect` is `b7d138a3`.

A shell reports its folder as `file://host/path` (OSC 7); filemar follows it only when the host is empty,
`localhost` or this computer's name (Windows: DNS host name or `%COMPUTERNAME%`, compared ignoring case). Linux, and
on Windows with a shell that reports its folder (e.g. PowerShell with oh-my-posh). Needs a server reachable by ssh
whose shell reports its folder (bash with VTE's `vte.sh`, fish, or a prompt that writes OSC 7) and a folder that
exists on both computers with different files, e.g. `/tmp/b11` (locally `local.txt`, on the server `server.txt`).
- [ ] Shell tab in the home folder; `cd /tmp/b11` – **the list follows and shows `local.txt`**.
- [ ] `cd ~`, then `ssh server`, then `cd /tmp/b11` on the server – **the list stays in the home folder** (before:
  it went to the local `/tmp/b11` while the shell was on the server).
- [ ] `exit` the ssh session, then `cd /tmp/b11` – **the list follows again**.
- [ ] Restart the shell (context menu) after an ssh session ended in a server folder – **it starts in the last local
  folder**.

## 19. One way to cancel (B12, B13, A4, B14)

Covers `c79cbf92` (B12), `2aa9ac82` (B13), A4 `121570a6` … `b9248254` and `bfc62125` (B14); their base for `git bisect` is
`194319ee`. Every cancel below must end the same way: the card (and the jobs tab) says **Cancelled**, no error
line, no "Cancelled" listed as a failed item, and no file half written. A **large file** is one that takes 10 s or
more to copy (several GB; on the VM a few hundred MB on a slow disk); cancel with the × of the card while its bar
moves. Before each check note the size and a checksum (Properties, hash) of any file that must stay as it was.

Windows VM:
- [ ] Copy a large file into another folder, cancel midway – **Cancelled; no file (and no `.filemar-*.tmp`) at
  the target**.
- [ ] Move a large file to another drive (copies across volumes), cancel midway – **Cancelled; the source is
  untouched, nothing at the target**.
- [ ] Copy a large file onto an existing file of the same name, answer **Replace**, cancel midway – **Cancelled; the
  old target file is still there with its size and checksum, no `.filemar-*.tmp` next to it**.
- [ ] The same three with a folder holding a few large files – **Cancelled; files copied before the cancel are
  whole, the one being copied is gone (copy, move) or the old one stays (Replace); a move leaves every source file
  that was not finished where it was**.
- [ ] Copy a folder of many small files and cancel while the card still counts (no percentage yet) – **Cancelled
  at once, no error**. Copy it again to the end – **the percentage reaches 100**.

Linux (the Windows checks above, then):
- [ ] Extract a large `.tar.gz` and a large `.zip` (Extract here), cancel midway – **Cancelled; the file being
  written is not left half written; no error**.
- [ ] Compress a folder with large files into a `.zip` and into a `.tar.zst`, cancel midway – **Cancelled, no
  error**.
- [ ] SFTP: download a large file from the server folder into a local folder, cancel midway – **Cancelled; nothing
  at the target**. Upload one to the server, cancel midway – **Cancelled; nothing left on the server**. Upload onto
  an existing server file with **Replace**, cancel midway – **the old server file stays**.
- [ ] SFTP: copy a server folder with many subfolders to a local folder and cancel while the card is still scanning
  – **Cancelled, no error lines**.
- [ ] Open a folder with 100,000 files (or a slow network share) and go back at once, several times – **no error,
  the list shows the folder you are in**; open it and wait – **complete (the status bar count matches `ls | wc -l`)**.
- [ ] Open a large `.tar.gz` like a folder and go back before it lists – **no error**; open it again and wait –
  **it lists**. The same with a server folder of many items.
- [ ] Library view on a large folder: switch away while a shelf loads, come back – **the shelf is complete**.
- [ ] Properties of a large file, start a hash and close the dialog or change the algorithm while it runs – **no
  error; with a new algorithm the hash starts again and finishes**.
- [ ] Drag a large file out of a `.zip` onto another folder, press Esc before the copy is ready – **nothing
  dropped, no error**; drag again and drop – **copied**.
- [ ] Start a large copy, then a small copy on the same drive – **the small one starts at once** (queue count).
- [ ] A copy conflict, "compare contents" in the dialog – **identical / different shown as before**.
- [ ] B12: two folders `A` and `B`, each with a subfolder `s` holding only one large file, whose copy in `B` differs
  in one byte but has the same size and time (`touch -r`). Compare the lists with
  **Content** and **Compare subfolders**, press × of the progress chip while the large file is read, then compare
  again – **`s` is shown different once the large file is read**, never "same" from the stopped run.
- [ ] B14: two folders `A` and `B`, each with a subfolder `s` holding one file of the same size and time in both
  (`touch -r`) whose bytes differ, the file in `B/s` not readable (Linux: `chmod 000`; Windows VM: Properties →
  Security, deny Read for your user). Compare the lists with **Content** and **Compare subfolders** – **`s` is
  shown same** (the times stand in for the unreadable bytes). Make the file readable again (`chmod 644`, or remove
  the deny entry; this leaves the folder's times as they were) and compare again without F5 – **`s` is shown
  different**, never "same" kept from the first run.
- B13 (a read interrupted by a signal is retried) cannot be provoked by hand; nothing to check.
