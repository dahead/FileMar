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

## 47. Bug: platformer view, zoom stutters and the character does not stay centered

Reported on 2026-12-19. The zoom (Ctrl+wheel) is poorly integrated: it stutters, is very slow, and the character does
not stay in the middle of the picture.

- Known from the code: each step changes the pixel size by a whole multiple of the screen's pixels, without a
  transition; the camera then follows the character smoothly instead of centering it at once in the new scale. The
  list counts wheel notches, so small touchpad movements only act after a whole notch.
- Known from measuring on 2026-12-23: the time a frame takes grows with the number of the image's pixels, almost all of
  it for the background, on one CPU core. At 4K three steps out take about 2.4 times as long as the standard size;
  the background was made about twice as fast that day, further out it is still too slow for 120 pictures a second.

## 49. Bug: favorites, folder colors and tags follow the wrong item when a batch rename shifts or swaps names

Found on 2026-12-22 by reading the code, not tried out yet. When several items of a folder are renamed at once so that
one takes another's old name (1 to 2 and 2 to 3, or two names swapped), favorites, folder colors and the tag index can
end up on the wrong item.

- Known from the code: they apply the renames one after the other, although they happen at once, so an item that went
  from 1 to 2 is taken on to 3.
- The office's projects do it right: `Move::follow` in filemar-fs lets an item take only one rename per folder. The
  others can use it too.
