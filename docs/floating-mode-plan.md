# Plan: floating mode, controls that hover as glass, neon or plastic

Drafted on 2026-12-25; phases 20 to 22 are built. The numbers stay fixed.

**Goal:** a hotkey lifts filemar's whole interface off its surface: buttons, tabs, fields and labels hover slightly and
look three-dimensional. It is a lasting mode to work in, not a show effect, and takes its colors from the theme.

**Mockup** (clickable, private to the author): https://claude.ai/artifact/Fkvr64AsucVYvekLThZjfw. Its button "copy
settings" gives the slider values as JSON.

## Decided by the user on 2026-12-25

1. The material can be chosen; the floating look is meant as glass one can see through. Neon and plastic are the others.
2. It is a lasting switch for the standard views, those made of GPUI controls. The drawn special views (office, metro,
   landscape and others) stay as they are inside; only the frame around them floats.
3. It adapts to the theme in use and brings no colors of its own.

## What GPUI (maynard) can do today

4. **There:** see-through fills, rounded corners, soft shadows in any color outside and inside an element (drop shadow,
   glow, light edge), linear gradients of two colors, hover and pressed states.
5. **To be built from what is there:** eased lifting (filemar's `Anim`), parallax (moving elements by an offset), a
   richer sheen (several faces on top of each other), a soft ground of several colors (no radial gradients).
6. **Missing:** a soft glow or shadow on text, and frosted glass (blurring what lies behind). Both need shaders in all
   three renderers: wgpu, Direct3D 11 and Metal.
7. GPUI has no ready-made controls. filemar builds its own from `div`, and most set their colors themselves.

## Domain model

8. **`Material`:** flat, glass, neon or plastic. Each is a type of its own behind one interface, listed once in a
   registry. Given a palette, a role and a state it returns the look. Flat is today's look.
9. **`Role`:** what a control is, e.g. ground, bar, panel, button, primary button, toggle, field, tab, list row, menu,
   dialog, tooltip. The role knows its height at rest, hovered and pressed.
10. **`Elevation`:** a height as a value object with a valid range. Shadow, glow and parallax all derive from it.
11. **`Surface`:** the finished look (fill, edges, shadows, radius) that is put on an element. Controls name only their
    role; no control asks which material is on.
12. **`Floating`:** the mode as a setting: off, or on with a material and its strengths. Turning it off keeps the
    material chosen last.

## Rules

13. **Still at rest:** nothing moves by itself. Frames are drawn only for the pointer, a click or the switch.
14. **Reduce motion:** no lifting animation and no parallax, the mode is on or off at once. The automatic setting does
    the same on software rendering.
15. **The list stays flat:** only the selected row and the row under the pointer rise.
16. **Click areas stay put:** a control is clicked where it lies at rest, so it does not flicker between hovered and not
    hovered at its edge while it rises.
17. **Legible in every theme:** text keeps its contrast on glass, also in the high contrast theme and the light ones,
    where the glow acts as a colored shadow.
18. **Glass needs something behind it:** a soft gradient in the theme's colors lies behind the whole window.
19. **Menus and dialogs are nearly opaque** as long as there is no frosted glass, or the file list shines through sharply.

## Phases

20. **Groundwork, no visible change (built on 2026-12-25):** `Material` with flat only, `Role`, `Elevation` and `Surface` in
    `filemar-ui-base`. The shared controls (buttons, check boxes, switches, fields, drop-downs, dialogs) use them first,
    then toolbar, tabs, sidebar, address bar, menus and the remaining places that set a background themselves, in
    several commits.
21. **The materials (built on 2026-12-25):** glass, neon and plastic, the ground behind the window, the command with its hotkey (also in the
    menu and the command palette) and the setting. From here on the user can try it in filemar and decides whether the
    rest is worth it. The strength of what shows through is capped, so text stays legible at the highest see-through.
22. **Movement (built on 2026-12-25):** the interface rises when the mode is switched on and sinks back when it is switched off (0.3 s),
    controls rise under the pointer and sink when pressed (0.15 s), and buttons, fields and the ground shift against
    each other with the pointer, with a slider for the parallax. For this maynard lets an element be painted off its
    place while it is clicked where it lies at rest. The sidebar, the file list, menus and dialogs do not shift, so
    what lies in them stays put; the rows of the file list change at once. Everything moves by whole pixels, and the
    parallax draws a new picture only when something shifts by one.
    Measured in a 4K window on a Radeon 780M (debug build, folder of 11 entries), the pointer sweeping for 5 s: 1 to 2
    pictures with the mode off or without parallax, 25 with the usual parallax, 66 with the strongest, each about 5 ms
    of processor time; the graphics unit was busy 8 %, 7 %, 10 % and 19 % of the time. No pictures while the pointer rests.
23. **Text glow and frosted glass in maynard:** in all three renderers. Afterwards menus and dialogs become frosted glass.
    The popup menus take only colors so far (a component of maynard): there they get the material's shine and rounding.

Each phase is committed once build, clippy and fmt are clean, and looked at in the headless sway in a dark and a light
theme.

## Open

24. **Frosted glass** right away or later? Suggested: later, as phase 23.
25. **Sidebar and file list** (decided 2026-12-25): panes of their own with a gap, as in the mockup.
26. **Sliders in the settings** (decided 2026-12-25): the material and the five of the mockup: height, glow, see-through,
    parallax and rounding.
27. **The hotkey** (2026-12-25): F12, which was free and can be changed like every other one.
28. **Default values** (2026-12-25, those of the mockup): glass, height 100 %, glow 50 %, see-through 55 %, parallax
    100 %, rounding 9 px.
