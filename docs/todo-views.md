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
its text, the rest fades towards the sky).

1. **Lit windows**: recently changed files (such as the last 24 hours) get a warm, static lit window in their
   segment, so "what happened today" shows at a glance and the night city looks inhabited.
2. **Calendar on the ground**: weekends get a slightly darker ground strip in the days unit, night hours in the
   hours unit.
3. **Jump tooltip**: the two dots where empty units are skipped name the empty span on hover ("7 months empty"),
   only as a tooltip, never as a lasting text marker.
4. **Cut tower tooltip**: hovering the fade of a cut tower says how much taller it really is ("3.8× taller, 214
   items hidden").
5. **Camera glide on long jumps**: Home/End, Page Up/Down or a label click far away glide there with the existing
   light streaks of the time travel instead of jumping.
6. **Sky by age**: the newest side of the skyline is lit like dawn, the oldest is deep night, so "now" reads without
   labels.
7. **Backdrop silhouette**: behind each group of the coarser unit (a year behind its months) stands a faint tower as
   tall as the group's total, for depth and to show which year was full.
8. **Facade depth (2.5D)**: each tower gets a narrow darker side face and a roof edge, and a soft moon shadow falls
   on the ground; riskiest idea, since it changes the flat look, so decide after a prototype.
9. **Clouds in the light theme**: a few soft clouds with parallax instead of the faint stars, so there is a day and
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
