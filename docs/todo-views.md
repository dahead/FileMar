# Todo: timeline and 3D landscape

Ideas for the two spatial views, not yet decided. Constraints that hold for all of them: decorative motion only on
real changes or transitions, never while idle, and none with reduced motion; frames stay below 4 ms with 100k items.

## Timeline (`ViewMode::Timeline`, `list/timeline/`, core `timeline/`)

Already rejected and not to come back: water reflection, ripples, break marks on segments, fan, cover-flow or other
Apple-style stack looks, the continuous zoomable axis with clusters, gap markers and overview strip, on-screen unit
switch and unit commands in menus or palette, and the lightning bolt striking a tower when its folder opens.

Done: semantic zoom (near the largest pitch segments show icon and name, images and videos their thumbnail), the
tower summary (a plaque on the ground for the hovered tower or axis label with date, count and size), the
watcher's changes (new segments grow with a spark, deleted ones crumble, ones moved into a folder fly there as a
light point) and the spotlight (Alt+hover lights every item of the hovered kind, type-ahead every name starting with
its text, the rest fades towards the sky). Also done: lit windows (files changed within the last 24 hours get a
warm, static window in their segment), the calendar on the ground (weekend days in the days unit and night hours
from 22:00 to 6:00 in the hours unit get a darker ground strip), the jump tooltip (the two dots of skipped empty
units name the empty span, "7 months empty"), the cut tower tooltip (its fade says "3.8× taller  ·  214 items
hidden"), the camera glide (Home/End, Page Up/Down and a label whose range starts out of view glide there with weaker
light streaks when the way is longer than 60 % of the view), the sky by age (deep night over the oldest side, a dawn
glow at the horizon over the newest, where the stars fade) and the backdrop silhouettes (behind each group of the
coarser unit a faint block as tall as the group's total against the tallest group's).

1. **Facade depth (2.5D)**: each tower gets a narrow darker side face and a roof edge, and a soft moon shadow falls
   on the ground; riskiest idea, since it changes the flat look, so decide after a prototype.
2. **Clouds in the light theme**: a few soft clouds with parallax instead of the faint stars, so there is a day and
   a night picture.

## 3D landscape (`ViewMode::Landscape`, `list/scape/`, core `scape/`)

Done: flights into and out of folders, search beams, age as patina, folder size as platform thickness (a lower
bound shown as "at least"), scanned items that can be picked (open, open in new tab or window, open file location,
copy path and name) and drops onto every platform, which rises under the drag. Also done: the parent as hinterland
(behind the overview the parent's platform with its files and the siblings beside the shown folder, faint in the
fog, a double click goes up or into a sibling), the lit trail (every folder step flown in a tab stays softly lit on
its road), the bird's-eye view (a View command with Ctrl+Shift+E, again back to the overview), the watcher's
changes (new blocks grow, deleted ones sink, moved ones glide along the roads into their folder, and a finished
operation in a scanned subfolder scans again so the drop shows up there), contact shadows under near blocks, and the
sky by the time of day (stars in the dark theme, dawn, day, dusk and a faint starry night in the light theme).

1. **Thumbnails on the roofs**: near image and video blocks (within the file label distance) show their thumbnail
   from the icon cache on their top face, so a photo folder becomes a walkable contact sheet.
2. **"More not shown" at the edge**: a platform with entries left out by the limits gets a hinted row of fading
   blocks at its edge, not only a line in the info panel.
3. **Scanned items further**: dragging picked scanned items out, and cut, copy, delete and rename on them.
4. **Measure contact shadows**: check on real Linux hardware that frames stay below 4 ms with 100k items.
