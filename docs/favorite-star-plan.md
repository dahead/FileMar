# Plan: the favorite star in the remaining views (todo 7)

Drafted on 2026-12-23; point 13 (platformer) is built, the rest is not started. The numbers stay fixed.

**State:** the classic views, columns, music, video and the timeline (once its segments show icons) already have the
star. The office lists no folder contents and is left out. Ten views are open, the platformer has it.

## Shared groundwork (first, no visible change)

1. **One favorites type:** the list and the columns view tell favorites with nearly the same code today. It becomes
   one type in `filemar-view` that also answers for paths below the folder.
2. **Favorites in a tree:** for views with a scan of their own, each favorite is looked up in the tree once and kept as
   a set of nodes. It is worked out again only for a new tree or changed settings, never per frame.
3. **Painting:** the same gold star everywhere (`marks::favorite_star`). It is left out where an object is too small.

## Per view

4. **Metro:** star at the upper left of the station's circle, also for "YOU". Zoomed out it goes with the names.
5. **Icicle:** star before the name in the bar, the name moves in. No star where there is no room for text.
6. **Treemap:** star at the upper left of the tile, for opened folders before the name in the name strip.
7. **Sunburst:** star before the name in the arc and in the center, in the side list at the corner of the color
   swatch. The list shows it for arcs that are too narrow, too.
8. **Landscape:** star at the left of the name label. Favorites do not count as "marked", so far ones stay unlabeled.
9. **FSN:** like the landscape, same code. No ring on the ground, as rings mean tags there.
10. **Calendar:** only in the day list, at the corner of the color swatch. The day squares stand for many files and
    stay as they are.
11. **Library:** star at the top of the spine, on a box's lid, in the corner of a cover and on the brass plate. For
    subfolder shelves it is kept per shelf, like the folder colors.
12. **First-person view:** star in the plate above a file or door and in the crosshair's panel. The shared plate line
    gets an optional sign for it.
13. **Platformer:** star under the symbol, on the edge of the platform it stands on, in one row with a dot in each tag's
    color; this row takes the place of the size meter. For folders, which lie in tunnels, on the floor's edge, right of
    the middle. For a stack it stands for the front file, like the dots. Built together with the view's new levels.
14. **Timeline:** small star at the upper left of a segment that shows no icon yet and is large enough. Thin segments
    have none.

## Order of work

15. Commits: groundwork (1–3), list items (10, 14), trees (4–9), then 11 and 12; 13 comes with the platformer's new
    levels. Each once build, clippy and fmt are clean, looked at in the headless sway.
16. Once all of them are built, point 7 leaves `docs/todo.md`.

## Decided

17. Decided by the user on 2026-12-23: metro, icicle, treemap, sunburst, FSN, landscape, calendar and library also show
    deeper levels, and the star appears there too, not only on the entries of the open folder.
