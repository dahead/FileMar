# Plan: the Aqua look, a 3D look for controls in front of a room of light

Drafted on 2026-12-25. The numbers stay fixed.

**Goal:** a second look beside today's flat one, in the manner of Mac OS X Leopard: metal in the window's bars, glass in
the content, panes standing in front of a background of real depth. It works in all default views (details, list, tiles,
medium and large icons) and takes its colors from the theme in use.

## Decided by the user on 2026-12-25

1. Only the background moves with the pointer. Controls, panes, their shadows and the preview stand still.
2. The view gets as much room as today, and the right side stays as today; no info card and no Cover Flow.
3. Metal in the bars, glass in the content. No thick bevels, side walls or glow around controls.
4. The background is layered sheets of light, with stars in dark themes.

## Domain model

5. **`InterfaceLook`** (setting): flat or Aqua. `Parallax` (0 to 200 %) and `SeeThrough` (0 to 60 %) are value objects
   with their range.
6. **`Part`:** what a piece of the interface is: tab strip, frame, status bar, pane, tool button, push button, primary
   button, field, tab, popup, dialog and so on. A control names its part and nothing else.
7. **`State`:** how it is: at rest, hovered, pressed, chosen, chosen and hovered, focused, disabled.
8. **`Surface`:** the finished skin: fill, border, shadows, corners, the ink of text and marks, the engraving. It is put on
   an element (`dress`) or painted by the list's painter.
9. **`Look`** (interface): gives the `Surface` of a part in a state, the skin of a list item and the stage. One type per
   look: `Flat` and `Aqua`. No control asks which look is on.
10. **`Palette`** carries its look. Every place that draws gets the palette already, so nothing else has to be passed.
11. **`Stage`:** the room the panes stand in: colors of the sheets, day or night, the gap between panes. The flat look has
    none, its panes lie edge to edge.
12. **`Backdrop`:** the camera that follows the pointer with an easing and paints the room. It rests as soon as the
    remaining way is below a quarter of a pixel, and stands still with "Reduce motion".

## In maynard

13. **`Bands`** fill an element with several colors from top to bottom, hard steps included (the break in glass).
14. **`TextShadow`:** a sharp copy of the text below it, for engraved text.
15. **`LayeredLight`:** the background, computed in the quad shader of wgpu, Direct3D 11 and Metal alike.

## Phases

16. The three pieces in maynard.
17. The model with the flat look: controls take their skin from the palette, nothing looks different.
18. The Aqua look with its settings, the stage and the backdrop.

## Rules

19. Themes keep their hue: the measured grays of Leopard give the lightness, the theme gives the color.
20. Glass on content that is itself drawn (office, metro, landscape and others) stays outside: these views fill their pane as
    before.
21. An inactive window loses its color, like in Leopard.

## State

22. Phases 16 to 18 are built (2026-12-25); the user has not judged them yet.
23. The Metal shader of the background has not run on a Mac yet; the Direct3D shader compiles but has not run on Windows.
24. Calendar, columns and space take the look's item skins; the other special views paint their own surfaces as before.

## Buttons, second version

25. Built on 2026-12-25 after the user did not like the first buttons; not judged by the user yet.
26. The buttons of one group are joined into one plate of metal (`ToolRow`); a button knows its place in it (`Seat`) and
    draws only its light, its hollow and the seam before it. Buttons that cannot be used sink back towards the bar.
27. A light sits at the upper edge, the lower edge of the outline is darker, and glass throws two sharp lines of shade
    below itself and nothing above or beside it.
28. Switched on means the same in every theme: a dark hollow with the picture in a pale accent color.
29. Icons are engraved like the text, and their upright and level lines lie on whole pixels, in the flat look too.
