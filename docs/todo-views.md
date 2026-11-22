# Todo: timeline and 3D landscape

Ideas for the two spatial views, not yet decided. Constraints that hold for all of them: decorative motion only on
real changes or transitions, never while idle, and none with reduced motion; frames stay below 4 ms with 100k items.

## Timeline (`ViewMode::Timeline`, `list/timeline/`, core `timeline/`)

Already rejected and not to come back: water reflection, ripples, break marks on segments, fan, cover-flow or other
Apple-style stack looks, the continuous zoomable axis with clusters, gap markers and overview strip, on-screen unit
switch and unit commands in menus or palette.

Recommended first: 1, 2 and 7.

1. **Semantic zoom**: at the largest pitch, segments tall enough show the file name and icon inside, images their
   thumbnail from the icon cache; zoomed out the skyline stays calm.
2. **Tower summary**: hovering a tower or its axis label shows a small plaque on the ground below it, such as
   "March 2025 · 42 items · 1.3 GB" (the tooltip today only names one segment).
3. **Lit windows**: recently changed files (such as the last 24 hours) get a warm, static lit window in their
   segment, so "what happened today" shows at a glance and the night city looks inhabited.
4. **Calendar on the ground**: weekends get a slightly darker ground strip in the days unit, night hours in the
   hours unit.
5. **Jump tooltip**: the two dots where empty units are skipped name the empty span on hover ("7 months empty"),
   only as a tooltip, never as a lasting text marker.
6. **Cut tower tooltip**: hovering the fade of a cut tower says how much taller it really is ("3.8× taller, 214
   items hidden").
7. **Watcher changes**: a new file grows into its tower with a short spark, a deleted one crumbles down, a move into
   a folder flies as a light point to the folder's segment.
8. **Camera glide on long jumps**: Home/End, Page Up/Down or a label click far away glide there with the existing
   light streaks of the time travel instead of jumping.
9. **Sky by age**: the newest side of the skyline is lit like dawn, the oldest is deep night, so "now" reads without
   labels.
10. **Backdrop silhouette**: behind each group of the coarser unit (a year behind its months) stands a faint tower as
    tall as the group's total, for depth and to show which year was full.
11. **Facade depth (2.5D)**: each tower gets a narrow darker side face and a roof edge, and a soft moon shadow falls
    on the ground; riskiest idea, since it changes the flat look, so decide after a prototype.
12. **Clouds in the light theme**: a few soft clouds with parallax instead of the faint stars, so there is a day and
    a night picture.
13. **Same kind lights up**: Alt+hover over a segment highlights every file with the same extension across the
    skyline.
14. **Type-ahead as light**: all type-ahead matches light up briefly and the rest dims, instead of only moving the
    cursor.

## 3D landscape (`ViewMode::Landscape`, `list/scape/`, core `scape/`)

Gaps found in the code: a new folder (double click on a platform, Back, Up) puts the camera at the overview without
a flight; only the shown folder's own items (`Owner::Row`) can be selected, marked or dropped on, while scanned items
in subfolders (`Owner::Node`) can only be opened; platforms have one fixed height and tell nothing about size or age.

Recommended first: 1, 5 and 6.

1. **Fly into a folder**: a double click on a subfolder platform flies the camera to it, the new scene is built with
   that platform as its root and the camera lands seamlessly in front of it; Back (Alt+←) and Up (Alt+↑) fly
   backwards out and up; with reduced motion it jumps as today.
2. **Parent as hinterland**: behind the camera stands the parent folder's platform with the siblings, faint in the
   fog, so turning around shows where one came from; a double click on it goes up.
3. **Lit trail**: the roads the camera flew in on stay softly lit like a breadcrumb trail, for the tab's session.
4. **Bird's-eye view**: besides Home (overview) a command for a top-down map view, in menu, palette and shortcut,
   without a new on-screen control.
5. **Search beacons**: type-ahead or the filter puts a vertical light beam over every match, also over matches in
   scanned subfolders (the scan tree has their names); the beams pierce the fog, so the overview shows where in the
   tree something lies.
6. **Age as patina**: new files are fully saturated, older ones increasingly desaturated and dusty while their class
   color stays recognizable, so one look shows where work happened lately.
7. **Folder size**: the platform's thickness or a narrow base shows the sum of the scanned sizes; the scan is
   limited (levels, files per folder), so the sum is often a lower bound and is shown as one ("≥ 3.2 GB").
8. **Thumbnails on the roofs**: near image and video blocks (within the file label distance) show their thumbnail
   from the icon cache on their top face, so a photo folder becomes a walkable contact sheet.
9. **"More not shown" at the edge**: a platform with entries left out by the limits gets a hinted row of fading
   blocks at its edge, not only a line in the info panel.
10. **Drop onto every platform**: dragging a file onto a scanned subfolder platform, even two levels deep, moves or
    copies it there; the platform rises visibly while a drag hovers over it.
11. **Scanned items selectable**: selection and context menu also for items of the subfolder scan, at least open,
    copy path and show in folder.
12. **Watcher changes**: a new block grows out of its platform, a deleted one sinks in, a moved one glides along the
    road to its new folder when both are in view.
13. **Contact shadows**: a dark rectangle under each near block on its platform for grounding and depth, left out
    for far blocks like the existing detail level; measure on real Linux hardware that frames stay below 4 ms with
    100k items.
14. **Sky by time of day**: the sky follows the clock, in the dark theme a night with stars like the timeline's, so
    both views feel like one world.
