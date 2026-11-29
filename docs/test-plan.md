# Manual test plan: the architecture review and its fixes

Covers every commit from `434f33c8` (A1 step 1a) to `c7f76f2a` (self-test leftovers): A1, A2 and the stale-index
fixes in sections 1–12, A8, N1/A6, A5 and the cleanups after them in section 13. Known-good base for `git bisect`:
tag `pre-a1` (`5058b4e2`, the code of `224e1f03` plus the review document). Section 14 covers A3 steps 1–5 and
its fixes, `b45997b5` … `54cba3c1`; their base for `git bisect` is `454f4875`. Section 17 covers A3 step 6 and
the fixes after it, `c8d8ea9f` … `c80886be`. Section 18 covers B11 (`194319ee`), section 19 B12, B13, A4 and B14,
`c79cbf92` … `bfc62125`. Sections 20–27 cover the run of 2026-11-28 (B15, A5, A9, the small items, A6, A10, the
follow-ups, A7), each with its commits and `done-*` tag; section 28 says what to test first. Section 29 covers M4
of the architecture migration (the platform and remote adapters).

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

Covers `c79cbf92` (B12), `2aa9ac82` (B13), A4 `121570a6` … `b9248254` and `bfc62125` (B14); their base for
`git bisect` is `194319ee`. Every cancel below must end the same way: the card (and the jobs tab) says
**Cancelled**, no error line, no "Cancelled" listed as a failed item, and no file half written. A **large file** is one that takes 10 s or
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

## 20. Folder compare and unreadable subfolders (B15)

Covers `3e3f77aa`, tag `done-b15`; bisect from `bfc62125` (B14).
- [ ] Two folders `A` and `B`, each with a subfolder `s` holding `t/x.txt` that differs in content (not in size).
  `chmod 000 B/s/t` (Windows VM: deny Read on `B\s\t`). Compare the lists with **Compare subfolders** in each mode
  (time and size, size, content) – **`s` is shown same** (the unreadable folder is left out). `chmod 755 B/s/t`,
  compare again without F5 – **`s` is shown different in content mode** (and in the other modes when size or time
  differ), never "same" kept from the first run.

## 21. Typed errors and messages (A5)

Covers `6e298747` … `7db42afc`, tag `done-a5`; bisect from `b9a51d28`. Expected texts in English; switch to German
once for the new texts (they have German translations).
- [ ] Inline rename (F2) of `a.txt` to an existing `b.txt` – **"Cannot rename: “b.txt” already exists in this
  folder."**; to a name in a read-only folder – **"Cannot rename “a.txt”: …"** with the system's reason.
- [ ] The same in the navigation pane (rename a favorite's folder or a tag) – **the same texts in the status bar**.
- [ ] Batch rename two files where one target exists – **"… not renamed: …"** names the failed file.
- [ ] Undo of a delete to the trash after putting a new file at the original path – **the undo message names the
  path and "already exists"**.
- [ ] Trash view: restore an item whose original place is taken – **error card names the path**; empty the trash
  – **works, card counts**.
- [ ] Settings → Backup → Import a text file that is not TOML – **"That did not work: …" with the TOML reader's
  reason**; a TOML file of another program – **"This is not a settings file of filemar."**; a filemar settings file
  whose `tags` contain an entry with an empty name – **the question says "This version cannot read: tags without a
  name."** (`0072e0cc`).
- [ ] Compare files → Replace with hard links across two drives – **"The kept file is on another drive: a hard link
  cannot reach it"**; a duplicate changed since comparing – **"Changed since the comparison, left as it is"**.
- [ ] Settings → Updates with an update source `http://example.com` – **"Updates are only downloaded over https:
  …"**; check with no network – **"No update source could be reached." plus one line per source**; with the
  Codeberg source and no published release for this platform – **"up to date"** (HTTP 404 read as no release,
  `4bbab37f`).
- [ ] SFTP to a host that drops packets (firewall) – **"The server did not answer in time."**; FTP to a name that does
  not resolve – **"No address was found for the server's name."**; SFTP with key login while no SSH agent runs
  (Linux: `env -u SSH_AUTH_SOCK filemar`) – **"No SSH agent is running (SSH_AUTH_SOCK is not set)."** or the
  password prompt as before.
- [ ] Linux: mount a volume that was just unplugged from the navigation pane – **"The drive was not found."**
- [ ] Windows VM: eject on a non-drive path is not reachable from the UI; skip.

## 22. Background work, keymap, platform access, keys (A9)

Covers `85d3cf01` … `c2cabc22`, tag `done-a9`; bisect from `done-a5`.
- [ ] Background work, each once (`85d3cf01`): Open with (Linux menu), Create shortcut, Copy of an archive item to
  the clipboard, Paste, typing a path in the address bar and Enter, a path that does not exist, tag a file (Ctrl+1),
  rename in the navigation pane, unmount a volume (Linux), undo, connect to an SFTP server from a server path,
  Connect to server dialog (test connection), sync pair dry run, saved search folder pick, Open with dialog
  (Windows), batch rename preview, drop files from another program, the accent color after changing the system
  accent, the shelf's missing-item check – **each works as before, no hang**.
- [ ] Keymap (`3a453111`): Settings → Shortcuts, give New tab `ctrl-alt-n` – **the menu, tooltip and palette show
  it at once; Ctrl+Alt+N opens a tab; Ctrl+T does not**; give it a shortcut another command has – **the conflict
  text**; reset – **Ctrl+T again**. Restart – **kept**.
- [ ] Platform access (`2c6c2452`): nothing to see; covered by every other check.
- [ ] Keys (`8637dbcb`, `c2cabc22`): in each view (details, list, icons, landscape, timeline, metro, first-person,
  platformer, treemap, calendar, library) the arrow keys, Page Up/Down, Home/End, Enter, Esc and Tab do what they
  did. Text fields: palette Up/Down/Page Up/Down move the selection; address bar completion Tab and Shift+Tab;
  Ctrl+V in the address bar pastes; number fields Up/Down step; Down in the search box and filter field goes to
  the list. Terminal: arrows, F-keys, Ctrl+C, the backtick toggle.

## 23. Small items (N1, N2, N4, N5, i18n)

Covers `a4172f2d` … `0072e0cc` and N1 `52ed5907` … `f40f9dff`, tag `done-small`; bisect from `done-a9`.
- [ ] `FILEMAR_TRACE=/tmp/t.log filemar` – **the log has start and first render marks as before** (N2).
- [ ] Platformer: signposts (letters, years, "0–9", "#", extensions), the ways up/on labels; first-person: door
  signs (exit, back to hall, wings, folders) – **texts as before** (N4).
- [ ] Compare files (duplicates) on a folder with several groups – **same groups as before**; SFTP copy of a folder
  – **works** (N5).
- [ ] N1 removed dead code only; covered by every other check.

## 24. The split platform trait (A6)

Covers `b694aa5c` … `1eab8220`, tag `done-a6`; bisect from `done-small`. Windows VM first.
- [ ] Windows VM: Run as administrator on an `.exe` (UAC); Restart as administrator (command) – **the restarted
  window comes up elevated; declining UAC keeps the old one**; Shell as other user; a custom command with "run as
  administrator" – **UAC, then runs**; the same command without it – **runs normally**.
- [ ] Windows VM: Show more options (native context menu); window border color follows the active window;
  maximize by the button and by double click on the title bar; drag the window by the title bar; drop a mail
  attachment or a zip entry from Explorer (virtual files); the preview pane with a PDF (preview handler).
- [ ] Windows VM: Connect to server with a drive letter (letters offered); Settings shows the Windows-only
  options (run as admin in custom commands, preview handlers) – **present**; on Linux – **absent**.
- [ ] Both: open a file, Open with (Linux: the list; Windows: the system dialog), open a folder in a folder
  program (Settings → Open with for folders), open terminal here, copy and paste files through the clipboard,
  trash and restore, icons and thumbnails, the navigation pane's places, eject a USB drive, reconnect and
  disconnect a network drive, tray icon, autostart toggle, default file manager toggle (Windows), the update check,
  the embedded shell.
- [ ] Linux: mount and unmount a volume (UDisks2), Open with of a file on an SFTP server – **apps by the name's
  type**.

## 25. Root's parts and the views' commands (A10)

Covers `7721c2ae` … `e92f752a`, tag `done-a10`; bisect from `done-a6`.
- [ ] View commands (`7721c2ae`), by shortcut and by menu: landscape bird's-eye (check mark), FSN prune/unprune and
  next/previous match; first-person automap, find, teleporters, inventory, pick up, drop (copy/move), empty
  inventory; platformer map, overview, find, travel, backpack, pick up, drop, empty backpack, throw away (also
  Delete in the platformer) – **each works; disabled in other views and when not possible**.
- [ ] Split view: drag the splitter, drop a tab on the edge to split, toggle split (`5f16aa8d`). Right column:
  resize the preview and the shelf panel (`b3550a0a`). Shelf: button, flyout, drop zone while dragging, items
  flying in, pinned panel (`6f28f011`). Compare the two lists: bar animation, stop a content compare (`c1513bd5`).
- [ ] Search box and filter field focus (Ctrl+F, Ctrl+E), chips, the filter bar animation (`f06d680c`); preview
  pane and quick look (Space) (`9f8c4424`); menu bar with Alt alone and Alt+letter, the Sort/View drop-downs with
  the mouse wheel, the command palette (`9897eeb3`).
- [ ] Title bar, full screen (F11), navigation pane focus and resize, hover over a detached tab (`1e31aeb2`);
  every dialog opens, Esc closes, the backdrop click (`db230afa`, `e92f752a`); operation cards, undo/redo, the
  status message (`187e139e`).

## 26. Review follow-ups (splits, references by name, icon key)

Covers `8b6013bf` … `30c5015d`, tag `done-followups`; bisect from `done-a10`. A "renumbering refresh": `touch
new.txt` in the shown folder from a terminal, then F5.
- [ ] Landscape: choose a road (click a file), renumbering refresh – **the road stays chosen**. Timeline and
  landscape: the cursor on a file (followed), renumbering refresh – **still on that file**.
- [ ] Platformer: click a far file to walk there, renumbering refresh while walking – **the walk goes on to it**.
- [ ] First-person: note where two files stand, renumbering refresh – **they keep their spots and you keep your
  place**; delete one of them from outside, F5 – **its spot is empty, the rest stay**.
- [ ] Search with picture results, then open their folder – **thumbnails show in both** (one cache entry).
- [ ] Timeline and landscape zoom, labels and painting as before (the splits).

## 27. One file system interface and one transfer engine (A7)

Covers `cf1beb9c` … `6abfb36c` (steps 1–10, with the fixes `331dfe80` and `9aa90614`), tag `done-a7`; bisect from
tag `pre-a7`. Linux first, then the Windows VM (local only; servers
from Linux). Before each copy note size and checksum (Properties → hash) of files that must stay as they were.
Copy speed (one large file; a folder of 100,000 small files) only on the Linux machine, against `pre-a7`.
- Local (step 5–8: `087f8e11`, `529ad9bb`, `c5fcbbe7`, `98332587`):
  - [ ] Copy a file and a folder into another folder; into the same folder – **"name - Copy"** (German UI:
    **"name - Kopie"**, `6d02667c`); again – **"name - Copy (2)"**.
  - [ ] Copy onto an existing file: Replace, Skip, Keep both, with "for all" on several – **as before**; Replace
    of a read-only file – **replaced**.
  - [ ] Copy a folder into itself, by path and through a link – **refused**; a hard link onto its other name –
    **"same item"**; a folder onto a file of that name – **error**.
  - [ ] Move on one drive (instant), across drives (copy + delete), a folder onto an existing folder (merges) –
    **as before**; undo each – **back where it was**.
  - [ ] Delete to the trash and permanently, a read-only folder, a link to a folder (the link goes, not the
    target) – **as before**; undo the trash delete – **restored**.
  - [ ] Cancel a large copy, move across drives and permanent delete midway – **Cancelled, nothing half written**.
  - [ ] Linux: a folder `$'\xff'` and `$'\xfe'` – move a file from one into the other – **moves** (`331dfe80`; before:
    nothing happened).
  - [ ] Job queue: a large copy, then a small one on the same drive – **the small one starts at once**.
  - [ ] Compress a folder to `.zip` – **progress counts as before**.
- Servers (step 4: `6535c732`), SFTP and FTP:
  - [ ] Download a file and a folder, upload both, copy within one server, between two servers – **work**; cancel
    midway – **nothing left behind (no `.tmp`)**.
  - [ ] Replace, Skip, Keep both on a server – **as before**; copy in place on a server – **"name - Copy"**.
  - [ ] FTP replace on a server whose rename does not overwrite (ProFTPD with `AllowOverwrite off`, IIS FTP):
    upload a changed file over an existing one with Replace – **replaced with the new content, no `.filemar-*.tmp`
    left** (the upload goes to `.filemar-*.tmp`, then the old file is deleted and the temp renamed). In a folder
    where delete is not allowed – **error, the old file unchanged** (a `.filemar-*.tmp` left there is a known gap).
  - [ ] Move within one server onto an existing folder – **merges and asks about conflicts** (new: before it failed
    with "target exists"; veto here if unwanted).
  - [ ] Delete a server folder – **counts items with a scanning phase, then deletes** (new).
  - [ ] Upload a folder containing a named pipe (`mkfifo p`) – **"special file" reported, the rest uploaded**
    (new: before it blocked).
  - [ ] Open a server file (local copy), edit, save, upload offered – **works** (`remote_files::download`).
- Typed item paths (steps 9–10: `a55fd1b3`, `6abfb36c`; `9aa90614`):
  - [ ] Inline rename on a server – **works**; the conflict card's "compare contents" for local files – **works**,
    for a server file – **not offered as before**.
  - [ ] Paste into a server folder's root (`sftp://host/`) – **lands on the server**, not in a local folder
    `sftp:/host` (`9aa90614`).
  - [ ] Drag a tag view's or a search's items, the shelf's items and the trash's items as sources – **work as
    before** (all go through `ops::start_transfer` now).

## 28. Test first, ordered by risk

The run of 2026-11-28 (B15, A5, A9, small items, A6, A10, follow-ups, A7) was not tested in between. Test in this
order; each line names the sections. The last tested state is tag `tested-a3`; sections 18–19 (B11, A4, B12–B14)
are still open too. Every later section names the commits it covers and the `done-*` tag to bisect from.

1. Section 27 (A7, file operations) on Linux, then on the Windows VM: copy, move, delete, rename and undo, local
   and on a server. Bisect from `pre-a7`.
2. Sections 18 and 19 (B11, A4, B12–B14) and section 20 (B15). Bisect from `tested-a3` (B11 … B14) and
   `bfc62125` (B15).
3. Section 24 (A6, the split platform trait) on the Windows VM first (elevation, native menu, preview handlers,
   drive letters, window chrome are Windows-only), then on Linux. Bisect from `done-small`.
4. Section 21 (A5, typed errors and messages), section 22 (A9, background work, keymap, keys).
5. Section 25 (A10, Root's parts and view commands), section 26 (follow-ups), section 23 (small items).

## 29. The platform and remote adapters (M4 of the architecture migration)

Covers `9a9afe12` … `6ce2e7d8`, tag `done-arch-adapters`; bisect from `done-arch-crates`. Needs an SFTP server
that accepts your key, the key loaded into an agent and its file passphrase-protected (so only the agent can
log in with it without asking). The SSH agent now reaches filemar-remote through the `AgentSocket` port, which the
app wires to the platform at start; the agent itself is found as before.
- SSH agent (`9a9afe12`):
  - [ ] Linux: agent running (`ssh-add -l` lists the key, `SSH_AUTH_SOCK` set), Connect to server with SFTP and
    no password – **logs in with the agent's key, no password asked**.
  - [ ] Windows VM: the "OpenSSH Authentication Agent" service running with the key added (`ssh-add`), the same
    connect – **logs in with the agent's key, no password asked**.
  - [ ] Linux: no agent (`env -u SSH_AUTH_SOCK cargo run`), the same connect – **asks for a password** (or logs
    in with an unprotected key file from `~/.ssh`), no error about the agent.
  - [ ] Windows VM: the agent service stopped, the same connect – **asks for a password**, no error about the
    agent.
  - [ ] A host entry with `IdentitiesOnly yes` and `IdentityFile` in `~/.ssh/config` – **only that key is
    offered** (as before).
- Windows VM first, the files that changed beyond moved paths (`7c7aca05`, `31a62317`, `6ce2e7d8`):
  - [ ] This PC: open it, type `This PC` and go up from a drive root – **lists the drives and network drives with
    their labels** (`windows/dir_reader.rs`, `windows/mod.rs`: the place rules are now one constant).
  - [ ] Drag an Outlook attachment (or a file from a remote desktop session) onto a folder – **written there**;
    copy one with Ctrl+C and paste – **pasted** (`windows/dnd/virtual_files.rs`, `windows/temp_folder.rs`: the
    temporary folder through its new port).
  - [ ] Copy and cut files in filemar, paste in Explorer and back; copy in Explorer, paste in filemar – **copies,
    cut moves** (`windows/clipboard.rs`, `windows/hdrop.rs`: the `CF_HDROP` helpers moved).
  - [ ] Drag files from filemar to Explorer and to the desktop, with and without Shift and Ctrl – **copy, move
    and link as before**; a second drag while one runs – **refused as before** (`windows/dnd/`: the drop effect
    helpers moved).
  - [ ] Start a debug build from a console with the network cable unplugged or the drive watcher failing (hard to
    force; optional) – **the same console lines as before** (`windows/netwatch.rs`, `windows/drive_watch.rs`,
    `windows/areas_programs.rs`: console output through one function).
- Linux (`7c7aca05`, `31a62317`, `6ce2e7d8`):
  - [ ] Thumbnails of videos and PDFs with the desktop's thumbnailers – **made, stored in `~/.cache/thumbnails`,
    shown again after a restart without a new run** (`linux/thumb_cache.rs`).
  - [ ] Open with: an application list with icons; a terminal application (vim, htop) – **opens in the
    terminal**; Open terminal here – **opens** (`linux/read.rs`, `linux/spawn.rs`).
  - [ ] Copy and cut files in filemar, paste in Nautilus or Dolphin and back, on Wayland and on X11 – **copies,
    cut moves** (`linux/clipboard/formats.rs`).
  - [ ] Extract a file from an archive and open it, then quit – **the private temporary folder
    (`/tmp/filemar-<pid>-…`) is gone**; kill a running filemar (`kill -9`), start another – **the killed one's
    folder is removed** (`common/temp_dir.rs`).

## 30. The app's base: cycles, `Shared`, threads, logging (M5 of the architecture migration)

Covers `55b9b9a8` … the M5 record commit, tag `done-arch-app-base`; bisect from `done-arch-adapters`. Nothing the user
sees was meant to change; these are the paths whose wiring did. Linux first, then the Windows VM for the items
marked (W).
- Settings are written once per burst, half a second after the first change, on the saver thread (`1cd85f2d`):
  - [ ] Ctrl+mouse wheel over the navigation pane and over the preview's text, several quick steps, then quit at
    once – **the last size comes back after a restart**; `settings.toml` changes about twice a second while
    the wheel turns (`ls -l --time-style=full-iso` in the config folder), not once per step.
  - [ ] Change a setting in the settings window (a checkbox, a theme, a typed field) and kill filemar within half a
    second (`kill -9`) – the change may be lost (expected); a normal quit right after it – **kept**.
  - [ ] Drag the right column's width, the shelf's height, the metro board's width – **kept after a restart**;
    drag without changing anything – **no write** (the file's time stays).
  - [ ] Settings with values the file could not hold at the start (an unknown key in `settings.toml`) – **the card
    says so, and the file is written clean right after the start**.
  - [ ] Help → Restart as administrator (W) and installing a downloaded update – **every window and tab comes
    back** (the session is now written on a worker before the new process starts); an update whose program file
    cannot be replaced (W: open the exe's folder read-only) – **the updates page says why, filemar stays**.
- Windows and processes (`afc27aa0`):
  - [ ] Drag a tab out into a new window, onto another window, onto a window of a second filemar process (single
    instance off), merge a window into another – **as before**; "Move to window" menus list this process' and the
    other process' windows.
  - [ ] The settings' tab groups page: rename, recolor, move groups in this window, another window and a window of
    the other process – **applied there**.
  - [ ] Close the last window with a copy running – **asks "Quit when finished" / "Cancel and quit"**; both
    answers work; File → Exit the same.
  - [ ] Close windows into the tray (W, run in background on), reopen from the tray, Reopen closed window –
    **as before**; quit and start – **every window and the tray windows come back**.
  - [ ] A message from a worker (a failed copy into a read-only folder) – **shown in the window used last**.
  - [ ] Edit a file opened from an SFTP server, close its tab, save it in the editor – **the window used last asks
    whether to upload**.
  - [ ] Expand folders in the navigation pane, create and delete files in them from a terminal – **the pane's rows
    follow**; a file list showing the folder follows as well.
  - [ ] Open a dozen large folders in background tabs (memory budget) – **tabs on screen keep their listing,
    background ones read again when shown**.
- Drag and drop and the shelf (`afc27aa0`):
  - [ ] Drop files on a folder (copy, move with Shift, a link where the keys ask for one), on a tag in the navigation pane, on
    the shelf's button, drop zone and panel, drag items out of a ZIP file onto a folder – **as before**; drag a
    tab of another window over a folder – **no highlight, the tab moves**.
  - [ ] The shelf panel: its commands (Copy here, Move here, Clear), double click on an item (shows it in its
    folder), the footer's target folder, icons appearing – **as before**.
  - [ ] Details… on a finished comparison's card and in the jobs view – **opens the result as a tab**.
  - [ ] A sync pair (rsync): run it, cancel it, a failing run – **card, progress and the pair's last run as before**.
- Threads and logging (`ba197c53`, `11be69c8`):
  - [ ] A debug build started from a terminal: the console shows the same lines as before (e.g. start with a
    second instance and single instance off: "single instance unavailable …" when the socket is taken).
  - [ ] `FILEMAR_TRACE=/tmp/trace.log`: the trace has the start steps and now also every logged line (a failed
    copy's notice, the platform's diagnostics).
  - [ ] Open a file from Recent files in the command palette – **opens** (its thread has a name now).

## 31. The app's services and feature UIs (M6 of the architecture migration)

Covers `2f779c64` … the M6 record commit, tag `done-arch-services`; bisect from `done-arch-app-base`. `08b46f32`
does not build on its own (it took the text field's four files to new paths without the module change; `7feda893`
moves them back), so `git bisect skip` it. Nothing the user sees was meant to change; these are the paths whose
wiring did. Linux first, then the Windows VM for the items
marked (W).
- Keys and menus (`2f779c64`):
  - [ ] Settings › Shortcuts: give a command a new shortcut (Ctrl+Shift+Minus, Alt+Left), remove one, reset one –
    **saved in `settings.toml` as before ("ctrl-shift--", "alt-left") and in effect after a restart**.
  - [ ] Menu bar, item and folder context menus, a toolbar button's drop-down – **submenus and separators as
    before** (View ▸ with the shown view checked).
  - [ ] Arrow keys in number fields, sliders, the address bar's completion, menus; Tab in dialogs – **as before**.
- File operations (`ops`, M6d):
  - [ ] Copy a large folder: the card appears after 1.5 s with progress, rate and time left; Pause, Resume,
    Cancel, ✕ (goes on in the background, status bar notice) – **as before**.
  - [ ] Copy onto existing files: the conflict in the card (Replace, Skip, Keep both, "For all remaining"),
    Compare contents on two files of the same size, a double click on Replace answers only once – **as before**.
  - [ ] Two long copies onto the same drive: the second waits ("Waiting for …"), Start now, Hold, move up and down
    in the jobs view, a small third job starts at once – **as before**.
  - [ ] A copy with failed items (a read-only target): the card shows the count, Show list, Copy; the jobs view
    lists it, also after the card is gone; Copy all errors in the summary card's ⋯ – **as before**.
  - [ ] Undo on a finished card and with Ctrl+Z; a move recolors moved colored folders; lists showing changed
    folders reload; a finished card goes after 5 s, but not while the pointer is on the cards – **as before**.
  - [ ] Close the window that started a running copy – **its card shows up in another window when it needs a
    decision or fails; no undo entry appears anywhere**.
  - [ ] A copy into its own subfolder and a path from nowhere (a typed `foo://x`) – **refused with the message in
    the status bar**.
- Icons and thumbnails (`icons`, M6e):
  - [ ] A folder of 10,000 images in large icons: thumbnails fill in while scrolling, the newest rows first; scroll
    back up – **the ones seen are there at once**; switch tabs and back – **as before**.
  - [ ] Programs and shortcuts (W), folder colors, drives and user folders in the navigation pane and on tabs, type
    names in the details view – **as before**; leave a folder while its thumbnails load – **the next folder's come
    first**.
- Tabs (`tabs`, M6f):
  - [ ] Open, close (button, middle click: the tabs keep their width while the pointer stays on the bar), reopen
    with Ctrl+Shift+T into the old place and group (also a group closed meanwhile), pin and unpin, duplicate –
    **as before**.
  - [ ] Drag a tab within the bar, into a group (between members, behind its chip), out of it, onto a tab without a
    group (a new group, asks for its name), a group by its chip, a split view by its handle, one half alone out of
    its pair and back to where it was (**the pair and its width share stay**) – **as before**.
  - [ ] Split view: split a tab, pair two tabs from the tab menu and by dropping a tab on an edge of the list, move
    the divider, Focus other half, separate; close the focused half – **the other half is shown** – **as before**.
  - [ ] Groups: new group, add to a group (also a pinned tab, a split view), remove, collapse and expand, move left
    and right, reorder in the settings, a group without tabs keeps its place, Ungroup, Close group – **as before**.
  - [ ] Drag tabs and a group to another window and out into a new window; drag every tab out (the windows merge);
    restart: tabs, groups, collapsed groups, split views with their width share and pinned tabs come back – **as
    before**.
- Shells (`terminal`, M6g):
  - [ ] Ctrl+` opens a shell below the list, the arrangement button puts it beside, Ctrl+Shift+` opens a shell tab;
    several shells in one tab: switch, close (✕, middle click), restart, clear scrollback, move to a tab of its own
    and back to a folder tab – **as before**.
  - [ ] Typing, umlauts by dead keys and an input method (the composed text shows at the cursor), Ctrl+C interrupts
    and copies while something is selected, Ctrl+Shift+C, Ctrl+V, Shift+Insert, a paste into vim (bracketed) –
    **as before**.
  - [ ] Select by dragging (also beyond the view), double click (word), triple click (line); Shift+PageUp/PageDown
    and the wheel through the history; in htop and vim with the mouse on: clicks, drags and the wheel go to the
    program; in less the wheel scrolls by lines – **as before**.
  - [ ] Drag the divider between list and shells (below and beside), hide and show; restart filemar: the shells come
    back in their folders and arrangement – **as before**.
  - [ ] Drag a tab with a running shell to another window and out into a new window – **the shell keeps running**;
    in a shell tab the address bar changes the shell's folder (`cd`) – **as before**. (W) the same with cmd and
    PowerShell.
  - [ ] In a shell: `cat` a large text file (hundreds of MB) and `yes | head -n 20000000` while the window is
    in front – **the text scrolls smoothly, the window stays responsive, the command ends at least as fast as
    before**; a selection, the cursor and an input method's text over fast output – **as before**.
- Text fields (`widgets::TextInput`, M6h):
  - [ ] Address bar, search box, rename (F2 again cycles name, extension, all), a dialog field: typing, umlauts by
    dead keys and an input method, Ctrl+Left / Right, Shift+Home / End, Ctrl+Backspace / Delete, double click (a
    word), drag to select, Ctrl+A / C / X / V, Shift+Insert, Ctrl+Z / Y / Shift+Z (typing in a row is one step) –
    **as before**; a long text keeps the caret in view.
  - [ ] Address bar: paste a path with quotes or a line break (the bar cleans it), Up / Down through the
    suggestions, Esc, Enter; palette and filter field with Up / Down / Page Up / Page Down; Tab and Shift+Tab
    through a dialog – **as before**.
  - [ ] Connect to server: the password shows stars and cannot be copied or cut; number fields with arrow keys;
    a multi-line field (exclude patterns): Enter adds a line, Ctrl+Enter confirms, Up / Down keep the column, Page
    Up / Down, Home / End per line, the scroll bar follows the caret – **as before**.
- Popup menus (`widgets::PopupMenu`, M6i):
  - [ ] Context menus of items, the list and tabs, the menu bar, a toolbar button's drop-down: Up / Down wrap,
    Home / End, Enter / Space choose, Right opens a submenu and Left / Esc close only it, in the menu bar Left /
    Right go to the neighboring menu and Esc keeps the title highlighted – **as before**.
  - [ ] With the pointer: a submenu opens after a short rest and stays open on the diagonal way into it; a click
    outside closes the menu, but with a submenu open only the submenu; the back button's history menu held down
    chooses on release; middle click in "List all tabs" closes a tab; a long menu (subfolders) scrolls –
    **as before**.
- Dialogs (`dialogs`, M6j):
  - [ ] Properties (Alt+Enter) of a file, a folder (the size counts up), a link, a drive (capacity and free
    space), a server item, and of several items: the summary, then Previous / Next and PgUp / PgDn through the
    pages; select and copy a value – **as before**.
  - [ ] Properties of a file: Calculate the hash, Cancel it, change the algorithm while it runs and after it is
    done (calculated again, remembered next time), Copy, paste a hash into the compare field (match, differ);
    page away while it runs – **as before**.
  - [ ] Permissions (Linux, a server): click several check boxes quickly – **every click is kept**; on an item
    you may not change – **the old bits come back with the message** – **as before**.
  - [ ] Batch rename (F2 on several items): find and replace (regex, match case, all matches), apply to name /
    extension / both, a pattern with `{name}_{n}`, start and digits, case; the preview marks conflicts; Rename,
    Esc, undo; reopen – **the last options are filled in** – **as before**.
  - [ ] New and Edit saved search: a missing folder, a name already taken, a size range the wrong way round, an
    invalid date (Save disabled with the reason), the name's placeholder following the folder, Browse, the kind,
    size units, date modes and period – **saved and found as before**.
  - [ ] Disk usage (the treemap: hover, click into a folder, back) and Tab sessions (save, rename, delete with
    undo, replace tabs asks first) – **as before**.
- Settings (`prefs`, M6k):
  - [ ] Settings (Ctrl+,), every page: switches, drop-downs, theme cards, the two sliders (drag and release: saved
    on release), the page list with Up / Down / Home / End, the search across all pages, Esc clears the search and
    then closes; open it from "Manage …" of a navigation pane section – **scrolled to that section** – **as
    before**.
  - [ ] Typed fields (custom commands, Open with for folders, own shells, rsync program, date pattern, update
    sources): the change applies after a short pause; close the window right after typing – **kept** – **as
    before**.
  - [ ] Keyboard shortcuts: record, Esc cancels, a letter alone is refused with the reason, a shortcut in use offers
    "Use here instead" and Cancel, reset one (a conflict when its default is taken), remove one, reset all – **as
    before**.
  - [ ] Custom commands: add (its details open), move up and down with the details open (they follow the command),
    delete and Undo, the check boxes and "Applies to" – **as before**.
  - [ ] Navigation pane page: favorites shown / hidden, remove and Undo, drag to reorder, import, export, import from
    the system; tags: rename (an invalid or taken name shows the reason and the old name comes back), color, order,
    delete asks first; saved searches: Edit, remove and Undo, New – **as before**.
  - [ ] Windows and tabs page: the groups of this and of another window: rename (the tab bar follows while typing),
    color, order, move to a window, ungroup, close, new group – **as before**.
  - [ ] Settings page: export, import (the question names what this version cannot read; replacing keeps a copy),
    Cancel; after an import the fields show the imported values. General page: "Start filemar when you sign in" and
    "Open folders with filemar" – **as before**.
- Previews (`preview`, M6l):
  - [ ] Preview pane (Alt+P) and quick look (Space) of an image (click: fit ↔ actual pixels, Ctrl+wheel zooms at
    the pointer, drag and wheel pan a zoomed image), text, JSON, Markdown, source code, a CSV table, a folder, a ZIP,
    a binary file (hex), a file too long (the note at the end), and while moving quickly through a folder – **as
    before**; Ctrl+wheel over a text in the pane zooms it, not over an image.
  - [ ] Windows: with "System previews in the pane" on, a PDF or an Office file in the pane and in quick look (the
    native preview hides under menus and dialogs) – **as before**.
- The shelf as a window shows it (`shelf_view`, M6m):
  - [ ] Flyout and pinned panel: add items (they grow in), remove one (it shrinks away), pin and unpin, drag one
    item and the whole shelf out, Copy here / Move here (disabled without a target), Clear, "Remove missing" –
    **as before**.
- Navigation pane (`sidebar`, M6n):
  - [ ] Sections collapse and expand, order and hide them (header menu), F6 and the arrow keys walk the rows, Esc goes
    back to the list; folders expand into their subfolders (new and deleted subfolders follow), drag the pane's
    width; disconnected network drives grayed with Reconnect, unreachable ones marked; cloud accounts and rsync pairs
    (run, edit, remove); favorites reorder by dragging; a start where the locations come late fills in – **as
    before**.
- Navigation bar (`nav`, M6o):
  - [ ] Breadcrumbs with the subfolder picker behind each chevron and the "…" menu of the leading ones; Ctrl+L or a
    click on free space types a path (completion, a paste of several lines, Enter on a wrong path shows why, Esc),
    the search or filter field taking the focus ends the typing; hold Back or Forward (or right click) for the
    history menu, and its release is no click – **as before**.
- Jobs tab (`jobs`, M6p):
  - [ ] Click a job: it is selected and the view takes the focus (Up / Down go on from it); Space, Delete, Enter,
    Alt+Up / Alt+Down on running, waiting and finished jobs; the bar on top – **as before**.
- rsync pairs at run time (`sync`, M6q):
  - [ ] rsync found or missing (settings page, Cloud section's rows, the sync commands enabled only with it), change
    the rsync program setting (looked up again), run a pair (the row shows it running, "Sync now" disabled while it
    runs), its last run in the row's tooltip after it ends and after a restart, the pair dialog's dry run – **as
    before**.
- Self-update (`update`, M6r):
  - [ ] Check now (status bar and the settings' updates page), up to date, an available version with its notes,
    Update now with progress, Cancel (the version stays available), Skip, a source that does not answer (the check
    goes on with the others; a second check does not ask it again until it returns), restart into the new version;
    a package manager's install only points to the new version – **as before**.
- Process level (`runner`, M6s1):
  - [ ] Tray icon on and off in the settings, minimize to the tray and click the icon (the windows come back, the one
    used last has the focus), the tray menu's New window and Exit, start minimized into the tray, close the last
    window with "run in background", a second filemar process (tabs dragged between them, "Move to window" lists
    its windows, the last window's tabs given away ends the process once they arrived), Quit when finished with a
    copy running – **as before**.
- Installing an update (`runner`, M6s2):
  - [ ] Update now, then Restart twice quickly (the second request is ignored); a failed installation (the reason on
    the updates page) and a new try afterwards – **as before**.
- Drag and drop (`drop`, M6s3):
  - [ ] Drag items over folders, tabs, the navigation pane, breadcrumbs, the shelf and a tag (the badge names the
    effect and the target, Ctrl / Shift change it), drop; items of a ZIP file; files from another program; items
    out of the shelf; a drag out to another program – **as before**.
- Opened copies of server files (`remote_files`, M6s5):
  - [ ] Open a file on an SFTP server, change and save it (the window offers to upload it), the same with its tab
    closed before saving (the window used last asks), Open with on a server file – **as before**.

## 32. The file list (M7 of the architecture migration)

Covers `d36919f5` … the M7 record commit, tag `done-arch-list`; bisect from `done-arch-services`. Nothing the user
sees was meant to change but the pending press's crash; these are the paths whose wiring did. Linux first, then the
Windows VM for the items marked (W).
- The pending press (`d36919f5`):
  - [ ] Type a name into the search box (subfolders on), press the mouse on a selected item before the results
    come and release it after – **no crash; nothing selected among the hits**.
  - [ ] Press on one of several selected items, F5 while holding (or the folder changes on disk), release without
    moving – **only that item stays selected**.
  - [ ] The same in the landscape and the timeline – **no crash**.
  - [ ] Rest on a shortened name (its tooltip), start a search – **no tooltip with another item's name**.
- `ListCore`'s parts (M7a, `70cf1066`):
  - [ ] Details, list, tiles, icons: click, Ctrl/Shift-click, rubber band with autoscroll, arrow keys, Page Up/Down,
    type-ahead, F2, drag onto a folder (the drop row, edge scrolling) – **as before**.
  - [ ] Sort by each column, hidden items on and off, the filter and its chips, grouping, a folder changing on
    disk while shown, Back to a cached folder (scroll position and selection kept) – **as before**.
  - [ ] Each special view (timeline, metro with its board, space, calendar, library, landscape, FSN, first person,
    platformer): enter, select, open, leave – **as before** (W).
  - [ ] The other half of a split view: its selection gray; the focus ring after keyboard use only – **as before**.
- `Browsing` (M7b, `f78db882`): the read, its status, the cache of shown folders and the memory budget:
  - [ ] Into a subfolder, Back, Forward, Up (the folder you came from selected) – **shown at once with its scroll
    position and selection, read again in the background without flicker** (W).
  - [ ] F5 with items selected – **the selection stays**; Ctrl+Shift+N – **the new folder selected and in rename**;
    rename a file – **the new name selected**.
  - [ ] Files made and deleted in the shown folder from a terminal – **merged in, selection and scroll stay**; while a
    very large folder is still being read – **read once more when the read is done** (W).
  - [ ] In a folder of more than 2,048 files delete more than half from a terminal – **the folder is read again once,
    the rest stays selected**.
  - [ ] A folder that cannot be read (no permission) – **the error in the list**; into a subfolder elsewhere and Back –
    **read again, not shown from the cache**.
  - [ ] The status bar: free space of the drive; a file with no program to open it – **the message in the error
    color**; the search box with subfolders on a server folder – **"not on a server" message**.
  - [ ] Several tabs with very large folders (more than 32 MB of listings together, e.g. three of 200,000 files):
    switch between them – **a background tab reads its folder again when shown, with its scroll position and
    selection back**.
  - [ ] A saved search's tab, the saved search deleted in the settings, F5 – **the note that it is gone**.
  - [ ] Open file location from search results; a shortcut or link to a folder – **the folder shown with the item
    selected** (W).
- `Grouping` (M7c, `359e037f`): "Group by" and the folders' placement:
  - [ ] Details, Group by each choice (type, the four dates, size, tags): headers with name and count, a line to the
    right, the stripes start again in each group, click, Shift-click and the rubber band across headers – **as
    before** (W).
  - [ ] Grouped by type in a folder with extensions the system names late – **the headers take the type names when
    they come**; switch to icons and back to details – **ungrouped, then grouped again**.
  - [ ] Settings: folders before files / mixed with them, while grouped and while not – **sorted again at once, the
    groups follow**; Back to a cached folder after the change – **sorted the new way**.
  - [ ] A compare view with duplicates – **grouped by duplicate group, each header the group's title**.
- `Finding` (M7d, `c51390c1`): the search box, its delay, the results and a saved search's view:
  - [ ] This folder: type in the search box – **filtered per keystroke** (also `*.jpg`); the chips (size, date, kind,
    type, tag) narrow it further; Esc – **text and chips cleared, all items back**; into another folder – **the text
    goes, the scope stays**.
  - [ ] Subfolders on (Ctrl+Shift+F): type – **the search starts after a short pause**, Enter starts it at once; the
    text beside the hit count names the folder being searched; Stop – **the hits found so far stay**; F5 – **searched
    again**; the text deleted – **the folder back at once from the cache** (W).
  - [ ] File contents (Ctrl+Shift+I), with and without the subfolders button – **the Match and Folder columns
    filled**; the same query again with Enter after it finished – **not searched again**.
  - [ ] Settings "Search results in a new tab": a first search – **the results in a new tab with the box's text and
    scope, this tab keeps the folder, its box empty**.
  - [ ] Among the hits: F2 rename – **changed in place and selected**; delete a hit – **it leaves the list**; Ctrl+X –
    **the cut hits faded**; Open file location – **the folder with the item selected** (W).
  - [ ] A saved search's tab: **the box only filters its results** (scope "This folder"); leave the tab's view –
    **the box's scope from before is back**; rename the saved search in the settings – **the tab follows the name**;
    change its criteria – **searched again**.
  - [ ] A split view while the other half searches – **its header shows the search text**; Ctrl+F, Ctrl+Shift+F,
    Ctrl+Shift+I – **the box focused with that scope**; Down arrow in the box – **the list takes the keyboard on the
    first item**.
- `ItemFacts` (M7e1, `d29fd247`): calculated folder sizes and the media columns:
  - [ ] Details, View → Calculate folder sizes – **the folders' totals appear one after the other in the Size
    column, which widens for them**; sorted by size while they come – **the folders move to their places**; F5 –
    **the totals stay**; a file added in the folder meanwhile – **the totals stay**.
  - [ ] Several tabs with very large folders (more than 32 MB of listings together) while one calculates folder sizes
    in the background – **its read comes back when shown, no error**.
  - [ ] Details with the Dimensions and Duration columns (header context menu) in a folder of photos, videos and
    music – **the values appear for the visible rows**; scroll – **the next rows get theirs**; F5 – **read again,
    no stale values** (W).
  - [ ] The landscape (3D) after Calculate folder sizes – **the folders' blocks take their totals**.
- `CutMarks`, `CompareMarks`, `ComparedView` (M7e2, `7b43c87d`): cut items, the compare marks, the compare view:
  - [ ] Ctrl+X on some items – **faded**; in the other half of a split view showing the same folder – **faded
    there too**; paste elsewhere or Esc on the clipboard – **no longer faded**; cut among search hits – **the hits
    faded** (W).
  - [ ] View → Compare the two lists: **bars and badges at the differing items, same items faded, totals in the
    status bar**; the compare chips (only here, newer, older, different, hide same) – **only those shown, the chips
    count what they hide**; sort by the compare column; Next / previous difference; Select differences; the compare
    off – **every item back**.
  - [ ] Compare by contents: **the progress in the status bar**, then the totals; a large folder unloaded in a
    background tab while comparing – **no stale marks when shown again**.
  - [ ] Compare files → Details…: the compare view with Hash column, grouped by duplicate group; Compute checksums –
    **the Checksum column fills, progress shown**; Copy / Export as .txt – **with the checksums**; to another folder
    and Back – **the checksums still there**; delete a duplicate – **it leaves the view** (W).
- `PlaceItems` (M7e3, `ed03adb3`): the drives' labels, unreachable network drives, the cloud Status column:
  - [ ] This PC – **the drives shown with their labels** ("Data (/dev/sda1)"); sort by name – **sorted as before**.
  - [ ] A mounted network drive whose server goes away – **grayed out with a red cross in This PC** after the next
    network check; the server back – **normal again**.
  - [ ] Details in a OneDrive folder – **the Status column shown**; to a folder outside – **no Status column**; back –
    **shown again** (W).
- `VirtualItems` (M7e4, `76e2835b`): the trash's entries, the real paths of tag and compare views:
  - [ ] The trash in Details – **original place and Date deleted shown**; Restore and Delete on selected items – **the
    right items**; F5 – **the columns still filled** (W).
  - [ ] A tag view from the navigation pane – **the Folder column shows each item's folder**; open, copy and untag an
    item; to another folder and Back – **the folders still shown**.
  - [ ] Compare files → Details… – **each item's folder shown**; Open containing folder on an item – **its real
    folder**.
- `TagMasks` (M7e5): the items' tags:
  - [ ] Tag some files (Ctrl+Alt+1) – **the dots appear**; Details with the Tags column – **the names shown**; sort and
    group by tags; the tag chip – **only tagged items stay**; rename or recolor a tag in the navigation pane – **dots
    and names follow**.
  - [ ] A file tagged by another program with a tag not in the list – **the tag appears gray in the list**; a tag view
    from the navigation pane – **its items' dots shown** (W).
- `Summaries` (M7e6): the totals of the selection and the compare marks:
  - [ ] Select files and folders – **the status bar counts them with the files' size**; Ctrl+A in a large folder –
    **counted at once**; select an archive – **Extract enabled**; while comparing the two lists – **the totals follow
    the chips**.
- `FolderColors` (M7e7): folder colors and place icons:
  - [ ] Color a folder (context menu) – **its icon colored at once**, in another window showing the same folder too;
    a colored folder's subfolders – **inherit the color**; the home folder – **Documents, Downloads … with their
    place icons**; This PC – **drive icons**; a search – **no colors on the hits** (W).
- `RenameEditor`, `Interaction` (M7f/g): inline rename, type-ahead, drag and drop:
  - [ ] F2 – **the field over the name, the name without extension selected**; F2 again – **the next part selected**;
    type an invalid name (`a/b`) – **the reason shown, Enter keeps editing**; Esc – **cancelled**; click elsewhere –
    **renamed**; New folder (Ctrl+Shift+N) – **the rename starts on it**; F5 while renaming – **the field stays on
    its item**; F2 in the landscape, the metro map and the calendar – **the field at the item** (W).
  - [ ] Type the start of a name – **jumps there**; "a", "a", "a" – **cycles**; Space alone – **quick look**; a pause
    – **a new input**.
  - [ ] Drag items onto a folder in the list – **the folder highlighted, dropped into it**; onto free space – **into
    the shown folder**; files from another program – **copied in** (W).
- Shared view parts (M7h): the library view's pointer, keyboard and drag state:
  - [ ] Library view: hover a book – **highlighted, tooltip after a moment**; scroll the bookcase with the wheel –
    **stops at the top and the end**; arrow keys and Page Down – **the cursor moves, its board scrolls into view**;
    click, Ctrl+click, Shift+click books on two shelves – **the right books selected**; drag files onto a shelf's
    plate and onto a box – **highlighted, dropped there**; to another folder – **scrolled to the top, no cursor**.
- Library view (M7i): the subfolders' shelves:
  - [ ] Library view on a folder with many subfolders: scroll down – **each shelf fills when it comes into view**;
    scroll fast past many – **no shelf stays empty once scrolled back**; F5 – **the shelves read again, books stay
    until then**; change the sort order – **the shelves follow**; Show hidden items – **hidden books appear and go**;
    color a subfolder inside a shelf – **its box colored**; create a file in a subfolder from another program –
    **its shelf shows it**; to another folder and back – **starts at the top**.
- Calendar view (M7j): the scan, the selected days and their files:
  - [ ] Calendar on a large folder – **the running totals while it scans, then the years**; F5 – **scans again, the
    years stay until then**; switch Modified/Created/Accessed – **the squares change at once, no rescan**; click a
    day, Shift+click another, a week's head, a month's label – **those days outlined, their files listed**; arrow
    keys, Page Up/Down, Home/End – **the keyboard's day moves and scrolls into view**; in the day list click,
    Ctrl+click, Shift+click rows of the shown folder and of subfolders – **the right rows selected**, a picked
    subfolder row's Copy path works; double click a folder line – **browses there**; create a file in the shown
    folder from another program – **the day's count follows**; to another folder – **scrolled to the top, no day
    selected**; a server folder or search results in the calendar – **the items' days shown** (W).
- Space views (M7k): icicle, treemap, sunburst:
  - [ ] Icicle on a large folder – **the running totals, then the bars**; double click a folder bar – **glides into
    it, the tab follows**; Back – **glides out**; Ctrl+wheel and Ctrl+Plus/Minus – **zooms along the rows**, drag –
    **pans**; treemap: into a folder and out – **the zoom animation**; sunburst: click a folder arc – **the side list
    shows it**, F5 – **the side list keeps its folder and scroll**; hover – **tooltip** (a "smaller files" tail –
    **names its children**); arrow keys – **the keyboard focus moves**; type-ahead in the list – **the focus
    follows**; pick deeper nodes with Ctrl+click – **Copy path works on them**; drag files onto a folder bar –
    **highlighted, dropped there**; color a folder – **its bar colored**; search results in a space view – **a flat
    chart of the hits** (W).
- Metro view (M7l): the map, its glides, the board:
  - [ ] Metro on a folder – **the map fitted to the view, "YOU" at the tab's folder**; into a subfolder – **the map
    glides, "YOU" moves**; click a "+n" – **the station unfolds**, Prune subfolders – **folds again**; turn the map
    (vertical setting) – **fitted anew**; hover a station – **tooltip**; hover a board row – **its station lights**;
    arrow keys – **the focus moves along the lines**; Tab – **onto the board**; Ctrl+click stations deeper down –
    **picked, Copy path works**; drag files onto a station – **highlighted, dropped there**; F5 or a new subfolder
    from another program – **the map glides to the new tree, picks and the focus kept**; drag the board's divider –
    **resizes** (W).
- Timeline view (M7m): towers, scale, zoom, scenery:
  - [ ] Timeline on a folder – **the time travel in, the unit fitting the items**; Ctrl+wheel – **zooms, the unit
    changes at the right moments, the skyline keeps its place under the pointer**; switch the date (modified/created)
    – **the towers rebuild**; hover a tower and an axis label – **glow and the plaque**; Alt+hover – **the items lit**;
    type-ahead – **lit and scrolled to**; drag along the axis – **a range selected**; create and delete files from
    another program – **the changes appear on the skyline**; with folders – **their weights after the scan** (W).
- First-person view (M7n): room, player, weapons, overlays:
  - [ ] First-person view: walk (WASD, Shift runs), turn with the mouse – **smooth, the mouse captured once, the hint
    gone after**; walk through a door – **the next folder, back through it – in front of that door**; F5 – **the
    room keeps the player's place**; fire at a file – **the beam and the file's action**; wheel – **switches
    weapons**; pick files into the inventory and drop them in another folder – **moved (copied from an archive)**;
    M – **the automap with the folders walked through**; Esc – **back to the view it came from**; a file created
    from another program – **appears in the room** (W).
- Landscape and FSN views (M7o): scene, camera, scan, drops:
  - [ ] Landscape: open a folder with subfolders – **the overview, the subfolders behind after the scan**; hold the
    right button and walk (WASD, Q/E, Shift) – **moves, stops on release**; drag on empty ground – **turns**; wheel –
    **forward and back**; Home – **the overview**; hover a block – **lit with its label**; click a road – **chosen,
    Esc lets it go**; pick an item in a subfolder (Ctrl adds) and drag it out – **dragged**; drag files over a
    platform – **it rises, the drop goes into that folder**; open a subfolder – **the flight into it**; create and
    delete files from another program – **they grow and sink**; type in the search box – **beams on the matches**.
  - [ ] FSN view: click a box – **flies to it**; a wire – **rides along it**; arrow keys – **step through the tree**;
    prune a folder – **the tree glides into its new layout**; the overview map – **a click there flies**; cut files,
    folder colors and tags below the folder – **shown by shape and material** (W).
- Platformer view (M7p): level, character, camera, backpack, HUD:
  - [ ] Platformer: run and jump (Shift runs) – **the camera follows and settles**; walk to a door and enter –
    **the closing and opening circle, the next folder**; go up – **arrives at the folder's door**; click an item far
    away – **the character walks there and opens it**; type a name – **jumps to it**; pick files into the backpack
    and drop them in another folder – **moved (copied from an archive)**; throw files away – **the question, then
    the trash**; ring a bell – **rings once**; the map and the overview – **the folders walked through**; pictures
    – **paintings**; duplicates – **a stack that fans out**; F5 and files created from another program – **the
    level keeps the place, the new files appear** (W).
- `FileList`'s last fields (M7q): the workers' pump, the cell buffer, the views left:
  - [ ] Details view with the Size, Type, Tags, Dimensions, Duration, Folder (search results), Compare, Hash and
    Checksum columns – **every cell's text as before, right-aligned sizes and durations**; tiles view – **type and size
    under the name**; open a large folder, search, rename, create a folder – **results arrive as before (the pump)**;
    switch from the landscape to details and back before it painted – **the landscape is not left (its camera
    stays)**; switch to the timeline and on to details – **the timeline's leave runs once** (W).
- The two statics (M7r): no code change but a comment; nothing new to test beyond section 31's compare view and
  server-copy items.
