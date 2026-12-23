# Plan: real jump and run levels in the platformer view

Drafted on 2026-12-23; phases 1 to 5 are built, phase 6 comes next. The numbers stay fixed.

**Goals, in this order when they conflict:** (a) files are quick to see, reach and use; (b) the view looks and plays
like a real platformer: platforms at several heights, reached by jumping, and a lift for the way up.

**Scope:** this plan improves getting around and the look. New actions on files (moving, deleting and the like) come
later; what works today keeps working.

## State before phase 2

Looked at in a window of 1920 x 1080 with a folder of 8 folders and 96 files, standard pixel size:

- The view shows about 35 x 18 tiles. All files stand in one row 1.5 tiles high at the bottom; above the houses, and
  everywhere right of them, is empty wall.
- About 17 files fit on the screen at once. The level is about 206 tiles long, 18 seconds of running.
- Jumping leads nowhere: the ground is flat everywhere, the jump only serves the bells (hidden by default).
- A file stands in front of a house, so one spot has two targets and two keys (E the file, ↑ the house).

The ground was made flat on 2026-12-19 (todo 37) because files were hard to reach and the ways too long. This plan must
not bring that back. Height may therefore never be a duty: every file can also be reached by lift, by click, by
Ctrl+arrow and by typing its name.

## The level

```
 storey 3  │ │  ▣ ▣ ▣     ▣ ▣ ▣           │ │  ▣ ▣ ▣ ▣
           │ │ ═══════   ═══════          │ │ ═════════
 storey 2  │ │  ▣ ▣     ▣ ▣ ▣ ▣           │ │  ▣ ▣     ▣ ▣
           │ │ ═════   ═════════          │ │ ═════   ═════
 storey 1  │ │  ▣ ▣ ▣ ▣     ▣ ▣           │ │  ▣     ▣ ▣ ▣ ▣
           │ │ ═════════   ═════          │ │ ═══   ═════════
 ground  Π │▣│  ▣ ▣ ▣ ▣ ▣ ▣ ▣ ▣           │▣│  ▣ ▣ ▣ ▣ ▣ ▣         Π
 ▓▓▓▓▓▓▓▓▓▓│ │▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓│ │▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓
 tunnel    │ │  Budget  Garden  Music     │ │  Photos  Taxes
           │ │   (◯)     (◯)     (◯)      │ │   (◯)     (◯)
 ▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓▓
  way up  lift     section 1              lift     section 2   way on
```

1. **Sections:** a level is a row of sections, each a lift shaft (3 tiles) and 16 tiles of platforms beside it. A
   section is about half a screen wide, so nothing in it is far away.
2. **Storeys:** they lie 3.25 tiles apart. There are as many as fit the view's height at the standard zoom, 3 to 6 (5 in
   the window measured above), so at the standard zoom the camera never has to scroll up or down. They are shared out
   between tunnels under the ground (folders) and the ground with the platforms above it (files), so that the level
   gets as short as possible; each side that has something gets at least one. Zooming does not change the level. If a
   new window height changes the number, the level is laid out anew and the character stays at its file.
3. **Order:** files and folders each fill their side of a section storey by storey, always from left to right; then
   comes the next section. A section is filled completely before the next one starts. Files start at the ground and go
   up, folders start at the ground and go down. A key (V) turns this around: from the far end towards the ground. A
   section that is not full uses only as many platform storeys as it fills, so nothing hangs out of reach. When the
   sort, the grouping or this direction changes, the symbols fly to their new places and the platforms grow anew; the
   character stays with its file.
4. **Platforms:** a platform carries 1 to 4 slots of one zone (letter, year, type, "Group by"). A new zone starts a
   new platform. Between two platforms are gaps of 1 to 2 tiles. Some platforms lie half a tile higher, so the storeys
   do not look like shelves. The folder's seed and the place in the level decide this, so a folder always looks the
   same. Ground without gaps lies under everything: there are no pits, and nothing hurts.
5. **Folders lie under the ground:** folders among the files made a wall of pipes that all looked alike and pushed the
   files out of the picture. They now lie in tunnels, so files are there at once, however many folders there are, and
   deeper in the level means deeper in the folder tree. A folder is a round opening in the tunnel's wall, 3 tiles wide:
   - its **name always stands above it**, shortened where it does not fit;
   - inside shows the kind of file the folder holds most of, once that is known;
   - its ring has the folder's own color, else a calm grey;
   - bubbles rise from it when something in it changed this week; a link's ring sparkles, a link back up to a folder
     above has a ring of arrows, a folder without access has a grate.

   Entering, the character jumps in and comes out of the pipe at the start of the folder's level. Tunnels have a
   continuous floor without gaps, so they are crossed by running.
6. **Zone names:** the large banners would lie behind platforms. The name stands on a small tag over the start of the
   zone's first platform (and of its first one in each further section), in tunnels small on the floor's edge. The
   platform wears the zone's tint. The background scenery changes per section instead of per zone.
7. **Ends:** the way up is the pipe the character came out of, on the ground at the left. The way on is a pipe on the
   ground at the right: to the next part of a large folder (a part keeps its 200 items), else to the next folder
   beside this one, else back to the level's start, so it always leads somewhere. Its sign says where. Both pipes also
   stand in every tunnel, so no tunnel is a dead end. Each works up to the level's edge, also for a character that ran
   past the pipe.

## Movement

8. **Jumping up:** platforms are open from below: the character jumps through them and lands on top. The rise from one
   storey to the next is 2.75 to 3.75 tiles, today's jump is 4.3 high, so its height can stay.
9. **Dropping down:** ↓ or S drops through the platform to the one below, through the ground into the tunnel as well,
   and never enters a folder by accident. S then no longer starts type-ahead, as with the other bound letters.
10. **Forgiving:** a jump shortly after running off an edge still counts (0.08 s), next to the jump buffer that is
    there. Who falls lands on the storey below.
11. **Lift:** each shaft has a cabin that waits at the storey the character is at. In the shaft, ↑ and ↓ (or W and S)
    go up and down as long as they are held; let go, the cabin stops at the next storey. From the ground to the top
    takes about 1.5 seconds. With "Reduce motion" the cabin is there at once.
48. **Spring:** each section with platforms has a spring on the ground, right beside its lift, that throws the
    character straight up through the open platforms onto the section's top storey in less than a second. It fires
    when the character lands on it from a jump, or with ↑ (W) when standing on it; running across it does nothing, so
    nobody is thrown up by accident. It takes the place of one file on the ground. The planner puts a platform of the
    top storey above it, so the landing is certain. With "Reduce motion" the character is up there at once.

## Reaching and using files

12. **Click:** the character finds its way by itself, over platforms, jumps and lifts, along the quickest route. If
    that would take more than 2 seconds, it vanishes in a puff and appears at the goal.
13. **One key for everything:** E or Enter uses what the character stands at: opens a file, enters a folder, takes a
    way. Today files need E and houses ↑; with one target per spot that split goes, and ↑ is free for the lift. A
    **double click** does the same at once, without waiting for the character to arrive as today.
14. **Ctrl+←/→** runs to the previous or next item in the list's order, across storeys and sections. New:
    **Ctrl+↑/↓** goes to the nearest item one storey up or down.
15. **Info bubble:** today's four lines would cover the storey above. At the file only its name stays, large; type,
    size, date and keys move to the bar under the level.
16. **Unchanged:** tagging (F, also held while running), backpack, dragging (files dropped onto a folder's opening go
    into it), context menu, type-ahead, "warp to", filter beams, overview, stacks, new files dropping in. A beam ends
    at the platform above. A stack that fans out moves what comes after it, as today.
17. **Put down by mouse:** the lifted character lands on the platform below the pointer.
49. **Search dog:** while the filter has text, a small dog runs ahead to the next match in the list's order, sits down
    there and barks (a small speech bubble, no sound). When the character reaches a match, it runs on to the one after
    it, after the last one to the first. If the match is outside the picture, it waits at the picture's edge and looks
    that way. A click on the dog brings the character to its match, and with a filter Ctrl+←/→ goes from match to
    match. As today the character starts at the first match, and beams stay over all of them. Without a match the dog
    sits beside the character and shakes its head. With "Reduce motion" it appears at its place without running.

## Look

18. **Platforms per theme:** grass islands, gallery ledges, stage trusses, steel beams with crates, circuit boards,
    rock in the cave; each with left end, middle and right end.
19. **Lift:** a shaft with rails and rope and an open cabin, in the theme's colors.
20. **Feel:** dust on landing, a short squash of the character, platforms that give by one pixel. All of it off with
    "Reduce motion".
42. **Worlds by depth:** the deeper a folder, the deeper its world: meadow, mushroom forest, cave. Depth counts from
    the home folder, outside of it from the drive or server: the start and the first level are meadow, the second is
    mushroom forest, from the third on it is cave, which gets a little darker with each further level, for three
    levels. This replaces today's rule (cave from the fifth level below the drive), by which nearly every folder in
    the home folder's depths looks the same. In the first world the scenery still shows what the folder holds
    (gallery, stage, warehouse, circuit board); further down it shows the world, and the platforms (point 18) show
    what the folder holds.
43. **Flag:** the file opened last in a folder carries a checkered flag. It is the newest of the recently opened
    files, which filemar already keeps, that lies in the folder, so it is still there after a restart and goes when
    that list is cleared. Coming back up from a folder, the character comes out of the very opening it went in by.
50. **Sky by the clock:** outdoors in the first world the sky follows the computer's clock: morning (from 5), day
    (from 9), evening (from 18), night with stars (from 21), each blending into the next over half an hour. The
    outdoor themes that are fixed to dusk and night today go, the others keep their colors by day. Only the scenery
    changes; files, platforms and names stay as bright as by day. Forest, cave and indoor sceneries have no sky and
    stay as they are.

## Types (UI-free, in `model`)

21. `Storey` (counted from the ground) and `Storeys` (how many, made from the view's height, always 3 to 6).
22. `Platform` (stretch, height, zone, storey) and `Lift` (stretch, its stops); `Section` holds both. `Level::build`
    is split up: a `Planner` places platforms, the level only answers questions.
23. `Spot`: a place to stand, x and the platform or lift. It replaces the bare `x` in the click goal, the anchor, the
    arrival and `place_on`. Files and folders are both placed at a `Spot`; `Opening` replaces `House`, and the kinds of
    `HouseKind` (door, portal, loop, gate) become the kinds of opening. `Tunnel` stands beside `Platform`.
24. `Support` in the body: in the air, on a platform or in a lift. It replaces `grounded: bool`.
25. `Route` of `Leg`s (walk, jump, drop, ride), found by a search over the platforms. Each leg gives the input for
    the body, so the character plays by the same rules as the user.
26. The debug check (`reach`) is rewritten: every platform can be reached from the ground by jumping alone, each
    planned jump succeeds when simulated, and every item can be reached by a `Route`.
51. `World` (meadow, mushroom forest, cave with its darkness), made from the folder's depth; it replaces `Ground`.
    `DayTime`, made from the clock. `Spring` belongs to the `Section`; `Route` gets the leg "launch". `Dog` has its
    goal and its mood (running, sitting, puzzled) and moves along a `Route` like the character. The debug check also
    launches every spring and looks whether the landing is on the top storey.

## Order of work

One commit per phase, each once build, clippy and fmt are clean and it was looked at in the headless sway.

27. **Phase 1, groundwork, nothing visible:** files, folders and the character carry their own height; the places that
    calculate with the fixed `GROUND` today (drawing, clicks, tags, labels, bubble, fading files) ask for it instead.
28. **Phase 2, levels:** storeys, sections, platforms, tunnels and folder openings, one key to use everything, jumping
    up, dropping down, camera, zone names, info in the bar, the key for the direction and the flight to new places. A
    click on another platform puts the character there directly until phase 4. The bells, their key and their setting
    go. Already usable as a whole. Coming out of the opening one went in by.
29. **Phase 3, lift and spring:** shafts, cabins, ↑ and ↓; the springs (point 48).
30. **Phase 4, routes:** click, double click, Ctrl+arrows; the search dog (point 49), which needs the routes.
31. **Phase 5, look:** platforms and lifts per theme, feel, worlds by depth, flag, sky by the clock (points 42, 43,
    50); measure the time per frame against today, since about three times as many objects are in view. Measured on
    2026-12-23 in a debug build at 1920 x 1080, drawing the level's image: 1.1 to 1.9 ms a frame, 1.7 to 2.3 ms before
    this phase (other sceneries, so only roughly comparable).
32. **Phase 6, finish:** key help, start hint, settings rows, English and German texts, module docs.

## Risks

33. **Reflow:** a new or deleted file moves everything after it, now also between storeys. The character stays at its
    file; the drop-in shows where the new one went. If this disturbs in use, sections could keep a few slots free.
34. **Many tiny zones** (names sorted by letter) make many short platforms with gaps. If too little fits, two zones
    of one or two files may share a platform.
35. **Slow far zoom at 4K** (todo 47) is not solved by this, but is needed less often, as more fits the screen.

## Decided

39. Decided by the user on 2026-12-23: pipes stand for the folder hierarchy; the bells go; the order's direction is
    switched by a key and the symbols rearrange themselves. A playable mockup comes before building. The user turned
    down pipes among the files after seeing them; the tunnels (point 5) are the answer to that, not judged yet.

47. Decided by the user on 2026-12-23: the size meter under the symbols goes, with its legend. In its place, on the
    platform's edge under the symbol (in tunnels on the floor's edge, right of the middle), stand the **favorite star**
    if the item is a favorite and a **dot in each tag's color** if it has tags; nothing where neither is set. The size
    stays in the bar under the level. This replaces the tag dots at the symbol's top right, and the star at its upper
    left that was planned for this view with the favorite stars (todo 7). Part of phase 2.

52. Decided by the user on 2026-12-23: of the ideas, the spring, the search dog, the sky by the clock, the worlds by
    depth and the flag are part of this plan. The other ideas are kept for later and looked at one by one. Getting
    around and the look come first, actions such as moving and deleting later.

## Ideas for later

Not part of this plan. Each one is decided on its own, once the levels are built.

Getting around and look:

40. **Pipe preview:** standing before a folder for a moment lets its first items rise in bubbles (in the mockup).
53. **Secret passage:** hidden files lie behind a wall that turns see-through when the character stands before it.
54. **Dust and cobwebs:** files nobody touched for years gather cobwebs, so what can go is seen in passing.
55. **Twins:** duplicate files stand there as twins that wave at each other.

Actions, after those:

41. **Pipe post:** what is in the backpack is thrown into a folder's opening and sucked in (in the mockup).
44. **Coins:** deleted files tumble out of the picture and leave coins, more for larger files (in the mockup).
45. **Airship:** a running copy flies past, its progress on a banner; when it is done it drops the crates at their
    place (flying past is in the mockup).
