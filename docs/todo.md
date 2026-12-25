# Todos filemar

Open work. The numbers stay fixed: finished points are removed, the others keep their numbers.

## 2. View for video folders

- **Hardware decoding:** off on both systems (Linux: ffmpeg in the thumbnailers' bwrap sandbox, which does not pass
  the graphics devices through; Windows: Media Foundation in software). Decided on 2026-12-18: measure now, first on
  Linux software against hardware (time per thumbnail over a folder of mixed videos), then on Windows. Only with the
  numbers is it decided whether it gets switched on.

## 5. Custom commands as buttons on a user bar

The custom commands (Tools → custom commands) appear as buttons on a bar of the user's own, which can be shown and
hidden like the other bars.

## 7. Favorites and tags on the icon

- **Remaining special views:** the views without the list's icon (landscape, metro map, icicle and others) do not
  show the favorite star.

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

## 47. Platformer view: the farthest zoom steps at 4K are still slow

What is left of the zoom bug reported on 2026-12-19.

- Measured on 2026-12-23 in a debug build at 4K, drawing the background with four threads: 1.6 ms a frame at the
  standard size, 7 to 9 ms at 38 %, 17 to 20 ms at 25 % and about 61 ms at 13 % (8.3 ms would be 120 pictures a second).
- The time grows with the number of the image's pixels, so the last two steps need another way of drawing: e.g. keep
  the background and draw only the columns that come into view, or end the zoom earlier.

## 88. Office: leave it when the folder changes, and integrate it better

Reported on 2026-12-24 on macOS; it is the same on Linux and Windows. Meant for the next session.

- **Folder change:** when the office is shown and another folder is opened, the office stays. That is confusing, as
  one expects to see the new folder. What is shown instead is still to be decided.
- **Integration:** the office shows the same room whatever folder the tab is in, so it does not quite fit in as a view
  of a folder. How it belongs into filemar better is still open and to be discussed first.

## 103. Image view: a media view for pictures

Wished for on 2026-12-25: a view of its own for folders of pictures, a media view like the video view and the audio
view.

- So far pictures only appear in the video view, as tiles filled by their thumbnail that do nothing on a click.
- Open: what a tile does on hover and click (videos and tracks play there), whether tiles are cropped to one shape or
  keep the picture's own, and whether the video view goes on showing pictures.

## 104. Native close, minimize and maximize buttons on each system

Wished for on 2026-12-25: windows and dialogs show the close, minimize and maximize buttons the way each system does,
in its look, order and place.

- **macOS:** the main window has the system's own buttons on the left, but every dialog (properties, settings and all
  others) shows filemar's own X on the right.
- **Windows and Linux:** filemar draws the buttons of the main window and the X of the dialogs itself.
- **Where it belongs:** in maynard, in its window class, so filemar no longer draws the buttons itself.

## 105. Bug: sockets on SFTP servers appear as folders

Reported on 2026-12-25: in a folder on an SFTP server, socket files are shown as folders.

- **Cause (from reading the code):** `item_meta` in `filemar-remote`'s SFTP module asks `Metadata::is_dir()` of
  russh-sftp 3.0.1, which only tests whether the folder bit (0x4000) is set. A socket (0xC000) contains that bit, and
  so does a block device (0x6000), which should be affected too.
- **Way to fix it:** take the type from `Metadata::file_type()`, which compares the whole value.
