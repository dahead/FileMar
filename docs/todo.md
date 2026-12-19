# Todos filemar

Open work. The numbers stay fixed: finished points are removed, the others keep their numbers.

## 2. View for video folders

- **Hardware decoding:** off on both systems (Linux: ffmpeg in the thumbnailers' bwrap sandbox, which does not pass
  the graphics devices through; Windows: Media Foundation in software). Decided on 2026-12-18: measure now, first on
  Linux software against hardware (time per thumbnail over a folder of mixed videos), then on Windows. Only with the
  numbers is it decided whether it gets switched on.

## 3. View for audio folders

- **Spectrum:** decided on 2026-12-18: it gets built, as a second mode next to the waveform, with a switch between
  the two.
- **WMA and Opus:** confirmed on 2026-12-11: no second decoder as long as the formats are not missed in use. If they
  are, a second decoder is added (on Windows Media Foundation's Source Reader in the platform crate), and the user
  picks the decoder in the settings.

## 5. Custom commands as buttons on a user bar

The custom commands (Tools → custom commands) appear as buttons on a bar of the user's own, which can be shown and
hidden like the other bars.

## 7. Favorites and tags on the icon

- **Remaining special views:** the views without the list's icon (landscape, metro map, icicle and others) do not
  show the favorite star.

## 9. Column view

Later:

- Context menu, rename and drag from parent and preview columns (nothing gets selected there so far).
- Parent columns in archives and on servers (each costs a listing; so far they show only the active column).

## 14. Tidy up the context menu

- **Later:** choosable in the settings what is in the context menu and what lies in "More".

## 24. Random pick

One random file from the list, e.g. to pick one out of a folder or out of search results (music, pictures, videos).
Decided on 2026-12-18:

- Command (menu "Selection" and command palette): picks exactly one file at random from the shown items, honoring
  filter and search, and brings it into view; running it again rolls anew.
- Folders are never picked. There is no adjustable count and no command that opens the file right away.

## 26. Command bar: filter that takes less room

Wished for on 2026-12-14, decided on 2026-12-18: build it so the open filter needs less width and the groups have to
collapse less often:

- The filter field stands on the right, directly left of the filter button (so far: field, chips, summary, button).
- The chips Kind, Size, Modified, Type and Tags become a menu that a click on the filter symbol in the filter field
  opens, like "Search subfolders" in the search field.

## 30. Fade icons in softly at start

Wished for on 2026-12-17: at start the list's icons appear one after the other, in the order they are loaded; that
looks like stutter. Instead they should fade in softly, as one calm transition for the whole list and not as a row of
single jumps.

- Built on 2026-12-18: when a list shows other entries, icons from the cache appear at once; it holds back the rest
  until all visible ones are there, at most 180 ms, and then fades them in together in 220 ms. What comes later (slow
  thumbnails, icons after scrolling) fades in on its own, over what it replaces. The drawn placeholder stays away
  while the list is gathering. Applies on every folder change and in all views that paint icons through the shared
  icon painting; with "Reduce motion: On" and without a graphics card at "Automatic", every icon appears at once as
  before.
- Open: the pictures the views draw themselves (library covers, video view tiles, platformer view paintings), and the
  icons of the navigation pane and the tabs do not fade in yet.

## 31. Do not open an open folder twice

Wished for on 2026-12-19: a new setting. When it is on and a folder is to be opened in a new tab that is already open
in a tab, no new tab is made; instead filemar jumps to the tab with that path.

- Open: whether this applies only within the same window or also finds tabs of other windows, and whether it also
  applies to folders that come from outside (command line, second instance).

## 32. View for recently worked-on projects

Wished for on 2026-12-19: a new view focused on the projects worked on in the previous days, ordered by topic or
project. It needs a visual presentation of its own that puts exactly that at the center.

- **Model** (decided on 2026-12-19): a project is a stored object of its own with a name and any number of cards. A
  card is an item: a list of files and folders plus description and tags; it belongs to exactly one project. On first
  start the view is empty and shows an assistant that suggests folders and files by content, file name, path and/or
  date; filemar can also create and update projects by itself.
- **Look** (decided on 2026-12-19, after a clickable preview): no table. At the top a narrow bar with the time scale
  (‹ period ›, "Today", Day | Week | Month, Week by default), below it the cards adapt. Each project is a horizontal
  row of fanned-out, overlapping cards in a slight, fixed 3D perspective (no rotatable camera); the rows stand one
  below the other, the active row is large, the others compact. Cards in the portrait format of a poker card (63:88)
  with round corners. Front: the project's color bar, card name, preview, description, activity strip (Day: time
  windows, Week: 7 days, Month: one cell per day), tags, number of files and folders. The back (flip) shows the file
  list. ←/→ pages through the cards, ↑/↓ changes the project; with "Reduce motion" without animation. Each project has
  a color and on the left a head with name and card count. Marking applies per project: marked ones stand at the top,
  their cards glow, filter "Only marked". Projects without activity in the period are hidden, marked ones stay as a
  grey stack. Sorted by last activity, cards within a project likewise; many cards overlap more.
- **Integration** (decided on 2026-12-19): a virtual place "Projects" of its own (like Tag or Jobs) with an entry in
  the navigation pane; it opens in a tab and always shows all projects, regardless of the folder open before. No view
  mode for folders.
- **Storage** (decided on 2026-12-19): centrally in a file `projects.json` in the config folder, next to settings and
  session; cards may hold files from anywhere, also from drives that are missing at the moment.
- **Card keywords** (decided on 2026-12-19): free keywords of their own, stored with the project, not the filemar
  tags; the files stay untouched, and a file can lie in several cards.
- **Activity** (decided on 2026-12-19): counts by the modification date of a card's files, for folders also that of
  the files inside (recursively, read in the background); so work in other programs counts too. No log of its own of
  usage in filemar.
- **Missing entries** (decided on 2026-12-19): stay in the card and are shown grey with "missing"; the user removes
  them or points to the new location. When filemar itself moves or renames something, it updates the cards right
  away.
- **Assistant's search area** (decided on 2026-12-19): choosable start folders, the home folder suggested, without
  system folders, caches and hidden folders; the start folders are then in the settings. Folders from filemar's
  history (history, session, favorites) are suggested first.
- **Automation** (decided on 2026-12-19): filemar changes nothing by itself. It gathers new projects, new cards and
  new files for existing cards as suggestions, which the user accepts or discards.
- **Assistant's grouping** (decided on 2026-12-19): by folder and time. A project is a folder with a recognizable root
  (git repo, `Cargo.toml`, `package.json` or the like) or a folder directly below a start folder; cards in it are the
  subfolders or file groups changed in the same work session.
- **Content** (decided on 2026-12-19): besides file kind and name (same name stems like `Report_v1`, `Report_v2`
  belong together) also keywords from text files and document titles, to put files with similar content together.
- **Opening a card** (decided on 2026-12-19): double click or Enter opens the card as a virtual place of its own (like
  a tag) in the normal file list, with all views and commands; Back leads to the projects. Flipping is a command of
  its own (e.g. Space).
- **Assigning files** (decided on 2026-12-19): in three ways. Dragging from any list onto a card (onto the project
  head: new card); "Add to card …" in the context menu and the command palette, choosing project and card (recently
  used at the top) and "New card"; on the back a button "Add …" with a file picker, where entries can also be
  removed.
- **Suggestions** (decided on 2026-12-19): when the Projects place opens, filemar searches in the background, at most
  once an hour, and the result is cached. Suggestions stand as pale ghost cards in the rows or as a ghost row, with
  Accept and Discard.
- **Card preview** (decided on 2026-12-19): the thumbnail of the most recently changed file that has a preview
  picture, without one the icon of its kind; the user can pin a picture, which then stays.
- **Card description** (decided on 2026-12-19): written by the user (double click on the text, or a command); while it
  is empty, the card shows a pale generated line like "3 files changed, last Report_v2.docx".
- **Editing by hand** (decided on 2026-12-19): move a card to another project (drag or "Move to …"), merge two
  projects (cards move along), merge two cards (entries and keywords united), pick the project color (automatic from
  a palette at first). Deleting removes only from the projects, never files. In addition (added by the user): mark
  projects as done, pause them and set them for follow-up with a date.
- **Done and paused** (decided on 2026-12-19): such projects disappear from the rows; a switch in the time bar
  ("Active | Paused | Done | All") shows them. Activity in a paused project does not bring it back by itself, it only
  shows a hint at the project head.
- **Follow-up** (decided on 2026-12-19): until the date the project behaves as paused. From the date on it is active
  again and stands at the very top with a "Follow-up" flag until the user has opened it once or clicked the flag away.
  No system notification.
- **In the normal list** (decided on 2026-12-19): no mark on files and folders that belong to a card; only the context
  menu shows "In cards: …" with jumps to the cards.
- Open: the build plan in phases (model and storage, place, view, editing, assistant and suggestions).

## 46. Bug: platformer view, dragging the character does not work

Reported on 2026-12-19. Wanted: the character can be grabbed with the mouse, dragged and let go elsewhere (fast
travel). For the user this does nothing. (Ctrl+wheel zooms by now.)

- **Dragging the character:** cause not found yet (search stopped on 2026-12-19). According to the code a press on
  the character lifts it, it hangs from the pointer and lands there on release; for the user this does not happen.
- Checked and fine: the mouse events reach the view before the list's file drag (its listeners sit on the root element
  and come after the view's in the bubble phase); the hit area around the feet uses the same camera and pixel size the
  character is painted with; nothing resets the lift.
- Suspicion 1: the view's tooltip lies as an element of its own over the canvas. When the character stands at the
  file the pointer rests over, its box may catch the press, so it never reaches the view.
- Suspicion 2: with no file selected, GPUI still starts an empty file drag after 2 pixels (with a badge, and a drop
  into the shown folder on release); according to the code this does not disturb the character, but it is unclean.
- Open: whether the wheel without Ctrl should zoom already (in the level it has nothing else to do, apart from
  scrolling an open list).

## 47. Bug: platformer view, zoom stutters and the character does not stay centered

Reported on 2026-12-19. The zoom (Ctrl+wheel) is poorly integrated: it stutters, is very slow, and the character does
not stay in the middle of the picture.

- Known from the code: each step changes the pixel size by a whole multiple of the screen's pixels, without a
  transition; the camera then follows the character smoothly instead of centering it at once in the new scale. The
  list counts wheel notches, so small touchpad movements only act after a whole notch.
- Open: the cause of the slowness (each step rebuilds the canvas at the new size).

## 48. Bug: platformer view, poor performance in normal movement

Reported on 2026-12-19, urgent. The view is slow and stutters even in normal movement, not only when zooming.

- Known from the code: every frame paints the whole image pixel by pixel on the CPU, copies it into a new image and
  hands it to the window as a new texture (the old one is dropped); in debug builds the view's crate runs at
  opt-level 1.
