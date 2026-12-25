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

## 91. macOS: preview with Quick Look

Points 91 to 98 are what macOS lacks compared with Windows or Linux, found on 2026-12-24 by reading the code.

Windows shows PDF, Office and mail files in the preview through the system's preview handlers. On macOS Quick Look only
makes the thumbnails so far; it could fill the preview as well.

## 92. macOS: filemar as the default for folders

"Open folders with filemar" is not supported. To find out first: whether macOS lets another program take the Finder's
place for folders at all.

## 93. macOS: import favorites from the Finder

"Import from the system" in the favorites' settings finds nothing, as the folders in the Finder's sidebar are not read.

## 94. macOS: follow Finder aliases

An alias to a folder does not open that folder in filemar, as a `.lnk` does on Windows. Symbolic links work.

## 95. macOS: list a server's shares

Only Windows lists the disk shares of a server; on macOS the share has to be named. Linux lacks this too.

## 96. macOS: the system's entries in the context menu

Windows can show the system's own context menu. The counterpart on macOS would be the services and the Finder's quick
actions. Linux has no such menu either.

## 97. macOS: open with administrator rights

Only Windows can start a file or a custom command as administrator. Linux lacks this too.

## 98. macOS: windows come back after a system restart

Windows starts filemar again with its windows after a system restart. On macOS only starting at login is there. Linux
lacks this too.

## 100. Cloud: rsync pairs apart from the sync clients, icons on the provider

Tidying in the code, without a change in what is shown; found on 2026-12-25.

- An rsync pair counts as a cloud provider (`CloudProvider::Rsync`), although no sync client stands behind it. So the
  sidebar, the settings and the icons each need an exception for it. It should be a kind of its own.
- What a provider's icon looks like is decided outside the provider, in the drawn place icons and in the Linux icon
  names. A new provider has to be added in both places.

## 101. Cloud: show the sync state on macOS and Linux

The Status column says only on Windows whether a file lies on the disk or only online. macOS and Linux should show it as
well, as far as the sync clients there tell it. To find out first: what macOS reports for iCloud Drive and the folders in
`~/Library/CloudStorage`, and what the clients on Linux (e.g. Nextcloud with virtual files) offer.

## 102. Linux: find more cloud folders

On Linux only Nextcloud, ownCloud and Dropbox are found. OneDrive clients and rclone (its mounts) are missing. To find
out first: which clients are common and where each says which folders it keeps.
