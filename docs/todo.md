# Todos filemar

Open work. The numbers stay fixed: finished points are removed, the others keep their numbers.

## 2. View for video folders

- **Hardware decoding:** off on both systems (Linux: ffmpeg in the thumbnailers' bwrap sandbox, which does not pass
  the graphics devices through; Windows: Media Foundation in software). Decided on 2026-12-18: measure now, first on
  Linux software against hardware (time per thumbnail over a folder of mixed videos), then on Windows. Only with the
  numbers is it decided whether it gets switched on.

## 3. View for audio folders

- **Spectrum:** decided on 2026-12-18: it gets built, as a second mode next to the waveform, with a switch between
  the two.
- **WMA and Opus:** confirmed on 2026-12-11: no second decoder as long as the formats are not missed in use. If they
  are, a second decoder is added (on Windows Media Foundation's Source Reader in the platform crate), and the user
  picks the decoder in the settings.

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

## 32. Projects view: a planner in a 3D office

Wished for on 2026-12-19: a view focused on the projects worked on in the previous days. On 2026-12-22 it became a
planner, worked out in a clickable mockup, and the earlier concept (rows of fanned-out cards at a virtual place
"Projects") was dropped. It answers three questions for people who work on several projects a week: what was changed,
what is up today, what is planned for the next days.

- **Kind of view** (decided on 2026-12-22): a view like FPS or Platformer, not a virtual place like a tag and not a tab
  kind of its own. It always shows the whole office with all projects, whatever folder it was opened from; the calendar
  on the pinboard shows what is current. What GPUI lacks for it is built in maynard. It gets a crate of its own,
  `filemar-view-office`, whose types have plain names without a prefix (`Project`, `Task`, `StickyNote`).
- **Principle** (decided on 2026-12-22): a realistic, playful room in first person instead of an interface. Everything
  is operated through objects in the room; no permanent bars, buttons or sliders laid over it, and no tooltips on
  objects.
- **Room** (decided on 2026-12-22): the user sits at a desk with a wooden top, a cork pinboard hangs on the wall in
  front of them. On the left a window whose sun, dusk or night follows the time of day and lights the room, on the
  right a light switch that works. The head follows the mouse slightly (parallax) and turns to the sides, down to the
  desk and under it.
- **Camera** (decided on 2026-12-22): PC and calendar are visible and usable at the same time, neither needs a full
  screen mode, and a calendar entry is edited where it hangs. A click on the PC or the pinboard focuses it. The mouse
  wheel moves the user forward and back, it does not page the calendar.
- **Wall** (changed on 2026-12-22): calendar and pinboard are separate things. The calendar hangs on the left of the
  wall and is a three-month wall calendar on which a day or period is chosen; the pinboard to its right shows the
  projects and notes of what was chosen. Where the points below still speak of a calendar on the pinboard, this one
  holds.
- **Calendar** (decided on 2026-12-22, replaced by the new wall): a paper calendar on the pinboard with four sheets:
  day, 3 weeks (previous, current, next; the current one in the middle and highlighted), 3 months and year. The sheets
  are changed through objects on the wall or desk; in the mockup small sheets on hooks, folded paper corners for paging
  and a red date slider. A strip of paper shows the path (year › month › week › day or project). Only the day has a
  time axis.
- **Working time** (decided on 2026-12-22): first day of the week, working days, and start and end of work per weekday
  are settings; free days can be hidden, time outside work is shaded. Public holidays and days off are shown.
- **Tasks** (decided on 2026-12-22): sheets of paper held by pins, with a colored frame. A task has a title, any
  number of separate notes, and optionally a day, a time with duration, a due date, a reminder, a status (none,
  planned, in progress, waiting, paused, done), a repetition and a project. Planned day and due date are separate.
  Dragging moves it to another day. It holds no files, those belong to the project.
- **Pausing** (decided on 2026-12-22): a click on the Pomodoro timer interrupts the time, another one goes on. To put
  something aside, a task or project gets the status "paused", if wanted until a date: its sheet turns pale, the
  timer stops, and on the date it reports back. "Waiting" means that someone else has to act.
- **Editing a task** (decided on 2026-12-22): written directly on the sheet, symbols instead of text buttons, rarely
  needed fields such as time and duration fold out on demand.
- **Pins** (decided on 2026-12-22): the colors are filemar's tag colors; a task or project can have several. One pin of
  each color sticks in a corner of the board: taking it and sticking it in creates a task, or adds the tag to an
  existing sheet, and a new pin grows in its place. The pins that hold the calendar are black.
- **Sticky notes** (decided on 2026-12-22): a stack on the desk for quick notes without a date, placed and stacked
  freely on the cork.
- **Projects** (decided on 2026-12-22): a stored object with name, tags, status, notes, due date and favorite. Name
  plates hang below the calendar, an empty one creates a project. Opening one fades to a pinboard of its own with its
  tasks by status, notes, files and time sheet.
- **Files of a project** (decided on 2026-12-22): listed on the project's board and managed on the PC (add, open,
  rename, show in the folder, remove). Removing only takes the file out of the project; really deleting is a separate
  warning button. The PC shows all files and skips none. New documents (real files) can be created in a project, and
  files can be dragged in from filemar's sidebar. Missing files stay, shown pale, until the user removes them or
  points to the new location.
- **PC** (decided on 2026-12-22): monitor on the desk, tower under it. It boots into a small "OS" with a file and folder
  view when an action needs files, otherwise it shows a screen saver. It also holds the project suggestions, but no
  settings: those are only in filemar's own settings (changed on 2026-12-22).
- **Time tracking** (decided on 2026-12-22): the Pomodoro timer on the desk starts and stops the time per project; a
  time sheet on the project's board allows corrections. The clock radio shows the time and blinks for reminders; it has
  nothing to do with the Pomodoro timer, they are two separate devices (changed on 2026-12-22).
- **Pomodoro timer** (decided on 2026-12-22): one timer for everything, in place of the mockup's analog stopwatch: a
  kitchen timer on the desk in the shape of a red tomato with green leaves and a stalk. A seam runs around its middle,
  above it a scale of minutes, below it a small triangle that marks the time. It is always ready: a click starts it
  with the time and mode set last. It always runs to a set end. A small brass winding key next to it on the desk, not
  a double click, brings it close to the user, filling the view, to be set: as on a real one, the upper half is turned
  with the mouse (by dragging) or the keyboard until the wanted minutes stand over the triangle. Running, it turns
  back to 0 and rings. It follows the Pomodoro technique: decide on a task, set 25 minutes, work until it rings, take
  a short break of 5 minutes; after four rounds a long break of 15 to 30 minutes. All these times can be changed. It
  tracks a project's time or serves simply as a break timer without a project. Breaks do not count as project time.
- **Undo** (decided on 2026-12-22): Ctrl+Z in the office takes back everything done to sheets, notes and projects
  (create, change, move, throw away, clip on or remove files, correct times) and renaming on the PC. Really deleting a
  file cannot be undone, hence the warning button.
- **More sounds** (asked for on 2026-12-22): the things in the office that lack a sound of their own still need one. The
  user named the light switch and the buttons of the alarm clock as examples. Known from the code: the ceiling lamp and
  the desk lamp call for one computed switch sound, so check that it is heard and whether it is good enough. Silent are
  the alarm clock's buttons, switching the computer on and off, filling the glass and the cup, putting down the glass,
  the cup and the glasses, the plant's leaves, and marking a day as free.
- **3D models** (decided on 2026-12-22): the mockup's models are not good enough; the real view needs clearly better,
  realistic ones.
- **Graphics** (decided on 2026-12-22, very important to the user): a phase of its own for realistic light and
  materials, if still needed, after all other phases: the user judges the look themselves first. The room looks flatter
  than the mockup. Wanted: shadows of the lamps (only the sun throws some), soft darkening where things touch and in
  corners, colors less yellow-brown, no visible steps in the walls' shading, a lamp shade that lets light through
  and better models; judged in pictures side by side with the mockup, by day, at dusk and by lamplight.
- **Storage** (decided on 2026-12-19): centrally in a file `projects.json` in the config folder, next to settings and
  session; projects may hold files from anywhere, also from drives that are missing at the moment. When filemar itself
  moves or renames something, it updates the projects right away. Before saving, the file is joined project by project,
  so that several filemar processes do not overwrite each other (decided on 2026-12-22).
- **Changed files** (decided on 2026-12-19): what was changed on a day comes from the modification dates of a project's
  files, for folders also of the files inside (recursively, read in the background). No log of usage in filemar. A
  calendar day shows the number of changed files next to its date. Everything the user added to a project counts,
  without exceptions for certain folders or files (decided on 2026-12-22): exceptions would make the code illogical,
  more complex and more error-prone.
- **Suggestions** (decided on 2026-12-19): filemar changes nothing by itself; new projects and new files for existing
  ones are suggestions that arrive as messages on the PC. Accept, discard (never comes back for this find) or remind
  later (tomorrow, in a week, on a date; decided on 2026-12-22). It searches in the background; the source folders and
  the interval are settings (home folder and once an hour suggested, without system folders, caches and hidden
  folders). A project is a folder with a
  recognizable root (git repo, `Cargo.toml`, `package.json` or the like) or a folder directly below a start folder.
  Similar names, keywords from text files and document titles help to put files together.
- **Suggestions, still to build** (wished for on 2026-12-22): how far back a change may lie for something to be
  suggested (fixed at 30 days so far) is set with a slider in filemar's settings, and a search button starts the
  search for suggestions at once instead of waiting for the next interval.
- **In the normal list** (decided on 2026-12-19): no mark on files that belong to a project; the context menu names the
  projects with jumps to them and adds files to one.

Open, to be settled before building:

- Whether merging two projects (decided on 2026-12-19 for the card concept) is still wanted.
- Which document formats are read for titles (proposed: text files first, Word and PDF later).
- Where the 3D models come from, and what maynard needs for the scene (perspective, light, shadows, usable text and
  controls on tilted surfaces).
- The build plan in phases.

## 46. Bug: platformer view, dragging the character does not work

Reported on 2026-12-19. Wanted: the character can be grabbed with the mouse, dragged and let go elsewhere (fast
travel). For the user this does nothing. (Ctrl+wheel zooms by now.)

- **Dragging the character:** cause not found yet (search stopped on 2026-12-19). According to the code a press on
  the character lifts it, it hangs from the pointer and lands there on release; for the user this does not happen.
- Checked and fine: the mouse events reach the view before the list's file drag (its listeners sit on the root element
  and come after the view's in the bubble phase); the hit area around the feet uses the same camera and pixel size the
  character is painted with; nothing resets the lift.
- Suspicion 1: the view's tooltip lies as an element of its own over the canvas. When the character stands at the
  file the pointer rests over, its box may catch the press, so it never reaches the view.
- Suspicion 2: with no file selected, GPUI still starts an empty file drag after 2 pixels (with a badge, and a drop
  into the shown folder on release); according to the code this does not disturb the character, but it is unclean.
- Open: whether the wheel without Ctrl should zoom already (in the level it has nothing else to do, apart from
  scrolling an open list).

## 47. Bug: platformer view, zoom stutters and the character does not stay centered

Reported on 2026-12-19. The zoom (Ctrl+wheel) is poorly integrated: it stutters, is very slow, and the character does
not stay in the middle of the picture.

- Known from the code: each step changes the pixel size by a whole multiple of the screen's pixels, without a
  transition; the camera then follows the character smoothly instead of centering it at once in the new scale. The
  list counts wheel notches, so small touchpad movements only act after a whole notch.
- Open: the cause of the slowness (each step rebuilds the canvas at the new size).

## 48. Bug: platformer view, poor performance in normal movement

Reported on 2026-12-19, urgent. The view is slow and stutters even in normal movement, not only when zooming.

- Known from the code: every frame paints the whole image pixel by pixel on the CPU, copies it into a new image and
  hands it to the window as a new texture (the old one is dropped); in debug builds the view's crate runs at
  opt-level 1.

## 49. Bug: favorites, folder colors and tags follow the wrong item when a batch rename shifts or swaps names

Found on 2026-12-22 by reading the code, not tried out yet. When several items of a folder are renamed at once so that
one takes another's old name (1 to 2 and 2 to 3, or two names swapped), favorites, folder colors and the tag index can
end up on the wrong item.

- Known from the code: they apply the renames one after the other, although they happen at once, so an item that went
  from 1 to 2 is taken on to 3.
- The office's projects do it right: `Move::follow` in filemar-fs lets an item take only one rename per folder. The
  others can use it too.

## 50. Office: dark mode on the PC

Wished for on 2026-12-22: the small "OS" on the office's PC gets a dark mode.

- Decided on 2026-12-22: there is no switch for it. It comes on by itself when it is dark and no light is on.

## 51. Office: remove the settings from the PC

Decided on 2026-12-22: the PC in the office has no settings. All of the office's settings (working time, timer,
suggestions, calendar, sounds and so on) are only in filemar's own settings.

- The settings on the PC are removed, not kept as a second way in. No duplicated code: each setting has one
  implementation, in one place.

## 52. Office: drag files from the computer into notes

Wished for on 2026-12-22: files can be added to notes by dragging them from the computer and dropping them there.

- Open: whether this means the notes on a task's sheet, the sticky notes or both. So far a task holds no files, only
  its project does. To be settled after point 64, because it depends on how projects look.

## 53. Bug: office, a new project without a date is nowhere in the calendar

Reported on 2026-12-22. A new project that was given no date cannot be seen anywhere in the calendar.

- Decided on 2026-12-22: things without a date hang in a fixed part of the pinboard that is always in view.

## 54. Office: the editing sheet is too pale

Reported on 2026-12-22 for the sheet on which a task is edited in the calendar: beige paper, pale color dots, thin
gray symbols and light gray hints hardly stand out from each other. Its font is ugly too. Wanted: clear contrast and
stronger colors.

## 55. Office: other fonts

Reported on 2026-12-22: the font is very ugly nearly everywhere in the office, slanted and playful (the handwriting on
calendar, sheets and notes). Wanted: an upright, plain, easily readable font everywhere. Only the digital display of
the clock radio is fine as it is.

## 56. Bug: office, the Pomodoro timer cannot be moved or wound up with the mouse

Reported on 2026-12-22. The timer itself can be neither moved nor wound up with the mouse; it only works through the
sign next to it. The winding key does nothing. Wanted: the timer is moved and wound up directly with the mouse, and the
key works.

## 57. Office: separate the clock radio and the Pomodoro timer

Decided on 2026-12-22: the alarm clock (clock radio) must have nothing to do with the Pomodoro timer, they are two
different devices. Whatever connects them goes, in what they show, how they are operated and in the code.

- Decided on 2026-12-22: after a long break, a dialog on the PC asks whether the user is still working.
- Open: where the running project and its time are shown. Proposed: only on the sign next to the timer.

## 58. Office: sticky notes on the pinboard are too pale

Reported on 2026-12-22: the yellow and colored sticky notes on the pinboard are very pale and ugly, a dull gray-beige
with light gray writing that can hardly be read. Wanted: strong sticky note colors and dark writing. The same holds
for the notes on a project's board.

## 59. Office: mark days in the calendar with a click

Wished for on 2026-12-22: one click on a day in the calendar marks it, and a rectangle is drawn around it.

- Decided on 2026-12-22: the mark has another color and another outline than the red frame, which always stands around
  today.
- Open: its look. Proposed: a thin, rounded blue line with a pale blue fill.

## 60. Bug: office, the bottom of the empty water glass flickers

Reported on 2026-12-22, with the light on. The bottom of the empty glass flickers: jagged, star-shaped pieces of two
surfaces show through each other.

## 61. Bug: office, a dark gray bar flickers above the window sill

Reported on 2026-12-22, with the light on. When the mouse moves, a dark gray bar flickers above the window sill.

## 62. Office: tilt the water glass when drinking

Wished for on 2026-12-22: when drinking, the water glass is tilted forward like the coffee cup.

## 63. Office: moving the mouse over the monitor ends the screen saver

Wished for on 2026-12-22: the monitor leaves the screen saver not only on a click but also when the mouse moves over it.

## 64. Office: redesign the project board

Reported on 2026-12-22: the project's board is bad, illogical, unintuitive and wastes space. In the user's picture the
sheets for the project, its files and its time are squeezed to the edges, while the six status headings (no status,
planned, in progress, waiting, paused, done) stand over a huge empty area of cork.

- To be settled first, before points 52, 67 and 68 (decided on 2026-12-22): how a project looks.
- The way it is used is bad above all: illogical and unintuitive (said on 2026-12-22).
- Put aside on 2026-12-22, the bugs come first. No look is decided. Wanted: a simple, flexible view that covers all
  functions of the projects, modelled on how project leaders and architects brought large plans, files, documents,
  dates and notes together on a wall before there were PCs.
- Turned down: a folder, a free pinboard, three status columns, a string along time, a poster, a box, a wall of photos,
  a sketchbook. Undecided: a rack of slotted cards (fits time, not the work on a project) and a large plan sheet for
  each project with documents, open points, a bar chart of dates and a title block.

## 65. Bug: office, sticky notes on the project board cannot be moved

Reported on 2026-12-22. The sticky notes on a project's board cannot be moved.

## 66. Office: previews of files

Reported on 2026-12-22: files have no preview. Wanted: thumbnails instead of only a symbol and a name.

- Open: whether on the project's board, on the PC or both.

## 67. Office: better editing of projects

Reported on 2026-12-22: editing a project is unattractive and not thought through. It needs a design of its own.

## 68. Office: make clear what a project is

Reported on 2026-12-22: it is unclear what is a project and what is not, both in looks and in functions. Wanted:
projects differ at first sight from tasks and sticky notes, and it is clear what can be done with each.

## 69. Office: another alarm sound

Reported on 2026-12-22: the sound of the alarm clock is ugly. It needs a better one.

## 70. Office: no "loading files" animation on the PC

Reported on 2026-12-22: the PC in the office shows an animation for loading files, which is needless waiting. Wanted:
it goes, and the files are there at once.

## 71. Office: every object can be clicked, focused, moved and turned

Wished for on 2026-12-22: every object in the office can be clicked with the mouse and focused, just like the monitor,
and it can be moved and, where it makes sense, turned, like the lamp. This holds for all of them without exception,
also for the waste basket, the calendar and the pinboard.

- Decided on 2026-12-22: a click uses the object at once, a double click brings it close, for all of them alike.
- Missing so far for the alarm clock and the Pomodoro timer; for the timer only the sign next to it works.

## 72. Office: an editing mode for placing the objects

Wished for on 2026-12-22: all objects in the office can be placed, moved and turned, all in the same way. A button
switches an editing mode for this on and off. Only in this mode can they be moved, also the cup, the water glass and the
glasses (decided on 2026-12-22).

- Decided on 2026-12-22: the button is a new object on the desk, a tape measure. Its tape is pulled out while the mode
  is on and snaps back when it is switched off.
- Its look, after a picture from the user: a classic pocket tape measure with a case of brushed, silvery metal, rounded
  at the top, with ribbed edges and a small window at the top through which the tape is seen. On the side a large round
  label, yellow above and black below, with "5 m" in white; at the front a ribbed yellow locking slide. The tape is
  yellow with black marks and numbers, some of them red, and ends in a metal hook.
- The label says "filemar", no real brand (decided on 2026-12-22).

## 73. Office: the calendar looks like a three-month wall calendar

Decided on 2026-12-22, after a picture from the user: a tall white sheet hanging from a hole at the top, with an empty
area above and three month blocks below each other: the previous month, the current one, the next one.

- The current month's block is white, the other two are light gray; thin lines run between the weeks.
- Each block has the year on the left and the month's name in bold at the top, the weekdays small below it, and the
  week numbers in gray in a column on the left.
- The days are large, bold, upright numbers: working days black, Saturdays gray, Sundays and public holidays red.
- The red frame, a slider as on a real one, always stands around today, never around the chosen day (decided on
  2026-12-22).
- Open: what the empty area at the top shows.

## 74. Office: separate the calendar and the pinboard

Decided on 2026-12-22, the new look of the wall: the calendar hangs on the left, the pinboard with the view of projects
and notes to its right. A day or period is chosen on the calendar, and the pinboard shows what belongs to it.

- Decided on 2026-12-22: a click on a week's number chooses the week, one on a month's name the month. Things without a
  date, new projects among them, hang in a fixed part of the pinboard that is always in view.
- Open: what the pinboard shows of a day, a week and a month (so far the calendar had sheets for a day, 3 weeks, 3
  months and a year). The details are settled before building; the user wants a clean, pretty interface.
