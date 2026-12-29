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

## 26. Command bar: filter that takes less room

Wished for on 2026-12-14, decided on 2026-12-18: build it so the open filter needs less width and the groups have to
collapse less often:

- The filter field stands on the right, directly left of the filter button (so far: field, chips, summary, button).
- The chips Kind, Size, Modified, Type and Tags become a menu that a click on the filter symbol in the filter field
  opens, like "Search subfolders" in the search field.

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

## 104. Native close, minimize and maximize buttons on each system

What is left of the wish of 2026-12-25. Built on 2026-12-29: in the look Flat, maynard draws the buttons of the window and
of the dialogs the way the system has them (Windows: fields at the right; Linux: discs where the desktop's setting puts
them; macOS: lights at the left in dialogs, the system's own in the window), and dialogs are moved with the mouse.

- **Not tried:** Windows and macOS were only seen in a build on Linux that pretended to be them.
- **Other dialogs:** the questions of file operations (copy to, move to) and the color dialog are not hosted like the
  others, so they keep their own buttons and cannot be moved.

## 106. Automatic view

Wished for on 2026-12-25: filemar chooses the view of a folder by what lies in it, e.g. the picture view for a folder of
pictures, the video view for videos and the music view for music.

- So far a folder opens in the view last used, or in the one saved for it ("Save view for this folder").
- Open: from what share of a kind of file on a folder counts as one of that kind, and which views are chosen at all;
  whether it is a setting, a view of its own in the View menu ("Automatic") or both; that a view saved for the folder
  or chosen by hand goes first; and what happens when the contents change while the folder is shown.


## 109. 'New' Button is focused 

'New' button gets focused while navigating in the app and changing folders. Looks strange and user does not want this.

## 110. Better Tab Management

- Double click on Tab: use can edit tab name and give pinned tab a name.

## 111. Start page

Wished for on 2026-12-26: a new view, "Start page", with its own entry at the top left of the navigation pane, above the
favorites.

- **Recent folders and files:** at the top the folders and files used last, grouped as set with the "Group by" switch.
  How far back it goes is a setting, by default the last 7 days.
- **Drives:** below that one tile for each drive of the system, with its name, its identifier (drive letter or mount
  point) and its free space as a bar and as text.
- **Choosing the sections:** as on Firefox's new tab page, the user sets which sections of the page are shown and which
  are not, both with a click on the page itself and in the settings.
- **When it opens:** only when the user clicks "Start page", or when there is no last tab to restore. New tabs and
  windows do not open with it.
- **"This PC":** stays as it is for now; the start page comes in addition and may replace it later.
- **Needed first:** the session keeps the recent folders and files without a time and only 50 of each, so each entry
  needs the time of its last use and the limit has to fit the chosen days.
