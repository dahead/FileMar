# Todo: timeline and 3D landscape

Ideas for the two spatial views, not yet decided. Constraints that hold for all of them: decorative motion only on
real changes or transitions, never while idle, and none with reduced motion; frames stay below 4 ms with 100k items.

## Timeline (`ViewMode::Timeline`, `list/timeline/`, core `timeline/`)

Already rejected and not to come back: water reflection, ripples, break marks on segments, fan, cover-flow or other
Apple-style stack looks, the continuous zoomable axis with clusters, gap markers and overview strip, on-screen unit
switch and unit commands in menus or palette.

Done: semantic zoom (near the largest pitch segments show icon and name, images and videos their thumbnail), the
tower summary (a plaque on the ground for the hovered tower or axis label with date, count and size) and the
watcher's changes (new segments grow with a spark, deleted ones crumble, ones moved into a folder fly there as a
light point).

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
10. **Same kind lights up**: Alt+hover over a segment highlights every file with the same extension across the
    skyline.
11. **Type-ahead as light**: all type-ahead matches light up briefly and the rest dims, instead of only moving the
    cursor.

## 3D landscape (`ViewMode::Landscape`, `list/scape/`, core `scape/`)

Done: flights into and out of folders, search beams, age as patina, folder size as platform thickness (a lower
bound shown as "at least"), scanned items that can be picked (open, open in new tab or window, open file location,
copy path and name) and drops onto every platform, which rises under the drag.

1. **Parent as hinterland**: behind the camera stands the parent folder's platform with the siblings, faint in the
   fog, so turning around shows where one came from; a double click on it goes up.
2. **Lit trail**: the roads the camera flew in on stay softly lit like a breadcrumb trail, for the tab's session.
3. **Bird's-eye view**: besides Home (overview) a command for a top-down map view, in menu, palette and shortcut,
   without a new on-screen control.
4. **Thumbnails on the roofs**: near image and video blocks (within the file label distance) show their thumbnail
   from the icon cache on their top face, so a photo folder becomes a walkable contact sheet.
5. **"More not shown" at the edge**: a platform with entries left out by the limits gets a hinted row of fading
   blocks at its edge, not only a line in the info panel.
6. **Scanned items further**: dragging picked scanned items out, and cut, copy, delete and rename on them.
7. **Watcher changes**: a new block grows out of its platform, a deleted one sinks in, a moved one glides along the
   road to its new folder when both are in view; a drop into a scanned subfolder shows up there.
8. **Contact shadows**: a dark rectangle under each near block on its platform for grounding and depth, left out
   for far blocks like the existing detail level; measure on real Linux hardware that frames stay below 4 ms with
   100k items.
9. **Sky by time of day**: the sky follows the clock, in the dark theme a night with stars like the timeline's, so
   both views feel like one world.
