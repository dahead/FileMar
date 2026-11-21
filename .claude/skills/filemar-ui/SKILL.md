---
name: filemar-ui
description: filemar UI and UX rules – Explorer-like look, Chrome/Firefox-style tabs and groups, interaction feedback, functional animations, dialogs, wizards and UX psychology. Load before designing, implementing or reviewing any UI in filemar (layout, widgets, tabs, dialogs, menus, shortcuts, animations, texts).
---

# filemar UI / UX rules

filemar is a modern file manager whose look stays close to **Windows Explorer**: that layout has been the baseline for
decades and users know it. Colors and fonts are **not** defined here – they come from
the theme system (System/Light/Dark + named themes) and the OS (Linux: Iosevka, Windows 11: Segoe UI Variable).
Dialog and control conventions follow **Fluent 2 / Windows 11**.

Every rule here is subordinate to performance: a beautiful UI that misses the frame budget is wrong. Targets
(100,000 files in one folder, release build): first rows < 10 ms, cached folder or tab switch < 1 ms, sort < 15 ms,
filter per keystroke < 5 ms, frames < 4 ms, a watcher batch of 1,000 changes < 5 ms, app start to usable window
< 150 ms.

## 1. Principles (UX psychology)

Humans are lazy, impatient and creatures of habit. Design for that.

- **Jakob's law – be familiar.** Users spend most of their time in other apps. Layout, terms and shortcuts follow
  Explorer (file handling) and Chrome/Firefox (tabs). Deviate only with a clear gain.
- **Show what is relevant, hide nothing.** The context decides what is visible (progressive disclosure): no useless
  buttons, no disabled clutter. But every function stays reachable – menu bar, context menu, command palette and a
  shortcut. Nothing exists only behind a hidden gesture.
- **Good defaults.** Every dialog opens with the most likely values filled in and the most likely action as the
  default button, so the common case is a single Enter. Remember the user's last choice where it makes sense.
- **Placeholders show the expected format.** Empty text fields show a light-gray example of a valid input
  (e.g. `*.jpg; *.png`, `{name}_{n:3}`, `12345`) that disappears on focus/typing. The placeholder is an example,
  never the label – the field still has a real label.
- **Endowed progress.** Multi-step flows never start at "nothing done": a setup wizard starts at step 1 with the
  progress already showing ~10 %, steps the user cannot skip are shown as already done where honest.
  Progress must never move backwards.
- **Prevent errors, then make them undoable.** Validate while typing (inline, next to the field, in plain words),
  disable "OK" only together with the reason. Prefer undo over "Are you sure?" dialogs; confirm only what cannot be
  undone (permanent delete, overwrite without backup).
- **Doherty threshold – respond within 400 ms, acknowledge within 100 ms.** Every click or key gets visible feedback
  in the same frame. Work longer than ~400 ms shows progress; longer than ~2 s shows a progress bar with
  cancel. Never block the UI thread.
- **Fitts's law – big, stable targets.** Frequent targets are large and near where the pointer already is. Targets
  do not move under the pointer (see tab closing, §3).
- **Hick's law – few choices at once.** Short menus grouped by meaning, the frequent items first; long lists get a
  filter field.
- **Recognition over recall.** Show recent folders, recent searches, examples and current state instead of making
  the user remember them.
- **Consistency.** The same action has the same name, icon, shortcut and position everywhere.

## 2. Feedback and states

- Every interactive element has distinct **hover**, **pressed**, **focused** (keyboard focus ring, only for keyboard
  navigation) and **disabled** states. Pressed reacts on pointer down, the action fires on release.
- **Tooltips** on every icon-only control and every truncated text: short name + shortcut (`New tab  Ctrl+T`),
  after ~500 ms hover, instant when moving between neighboring controls once one tooltip is open.
- Truncated names show an ellipsis in the middle for file names (`very_long_na…me.txt` keeps the extension).
- Status and results appear where the user is looking: inline next to the control or in the status bar; toasts
  only for background work finishing. Errors say what happened and what to do, without codes as the main message.
- Busy states: the affected control shows it (spinner/progress in place), the rest of the UI stays usable.

## 3. Tabs (model: Chrome / Firefox)

- The **active tab** is clearly highlighted as a whole: a lighter rounded fill, like Firefox (no ambiguity).
- **Split view** (Firefox / Chrome): the two tabs shown side by side sit in one shared rounded container in the tab
  bar, together as wide as one tab; the focused half has the lighter fill. A handle with the split icon before the
  halves drags the pair (like a group's chip), a click on it switches the focused half; dragging a half out ends the
  pair. A pair can belong to a tab group. The bars above the lists are
  not doubled: they follow the focused half.
- **Tab groups**: a colored chip with the group name in front of its tabs; every member tab carries a continuous
  line in the group color along its top (like Firefox), so membership is visible at a glance. The selected group is highlighted as a whole.
- **Collapse / expand a group by clicking its chip** with a short animation: member tabs shrink into / grow out of
  the chip (~150–200 ms). Never a plain show/hide – the eye does not register an instant change.
- **No jumping or jitter.** During any tab action, tabs left of the change keep their positions; only the tabs to the
  right slide. Widths are animated, never recomputed in a single jump.
- **Closing tabs:** after closing, the remaining tabs keep their width while the pointer stays over the tab bar, so the
  next close button lands under the pointer; they resize when the pointer leaves the tab bar.
- **Drag & drop:** free drop space left and right of the tabs; while dragging, other tabs slide aside smoothly and an
  insertion marker shows the target; like Firefox, over the middle half of a tab without a group nothing slides aside, the tab
  is highlighted and a drop there forms a new group with it and asks for the name; near its edges, and over every
  member of a group (dropped between members, the tab joins the group), the tabs are reordered; drops onto a group, out of a group, into another window and out into a new window
  are all supported with a clear preview of the result. On release the tab glides into its slot.
- Middle click closes a tab; double click on free space of the title bar maximizes / restores the window (like
  Explorer); the tab context menu holds all tab commands.
- Too many tabs: the bar scrolls (mouse wheel, follows the active tab) and a "List all tabs" button at its right end
  (Ctrl+Shift+A) lists every tab as a menu item, like Firefox/Chrome.

## 4. Animation (functional only)

filemar has no decorative animation. Motion exists only to explain a change of position or size:
tab drag & drop, tab/group reordering, group collapse/expand, moving items, progress bars.
The one exception is the timeline view: its transitions (time travel when a folder, unit or the view comes in,
hover glow, reflection ripple) may be decorative, but they never run while idle and are left out with reduced
motion.

- Durations: ~100–150 ms for small moves, ~150–250 ms for collapse/expand; ease-out (decelerate) for things arriving.
- Animations are **time-based**, never frame-based, and are interruptible: a new target retargets from the current
  position without a jump.
- Request repaints **only while** something animates; an idle UI draws nothing.
- **Reduced motion** (software renderer on weak hardware, or user setting): skip to the end state immediately.
- Progress bars move smoothly towards the reported value and never backwards; unknown duration shows a calm
  indeterminate state.

## 5. Dialogs and wizards (Fluent 2)

- Title states the task; the primary button names the action (`Rename 12 files`, not `OK`); `Esc` cancels,
  `Enter` triggers the default button.
- Show a live **preview** of the result where possible (batch rename, conflict resolution).
- Wizards: breadcrumb/step indicator at the top showing all steps, current step highlighted, endowed progress (§1),
  `Back` always possible, no data lost when going back.
- Labels above or left of fields, consistent per dialog; related options grouped; advanced options in an expander
  that remembers its state – not in a second dialog.

## 6. Keyboard

- Every command lives in the command registry (menus, shortcuts, palette, tooltips read from it).
- Explorer/browser conventions: `Ctrl+T` new tab, `Ctrl+W` close, `Ctrl+Shift+T` reopen, `Ctrl+Tab`/`Ctrl+Shift+Tab`
  cycle, `Ctrl+1…9` jump, `F2` rename, `Alt+←/→` back/forward, `Alt+↑` parent, `Ctrl+L`/`F4` address bar,
  `F5` refresh, `Del`/`Shift+Del`, `Ctrl+Shift+N` new folder, type-ahead in the list.
- Full keyboard operability with a visible focus ring; `Tab` order follows the visual order.

## 7. Implementation rules (GPUI)

- Layout geometry (tab positions, widths) is computed once per frame into reusable buffers – no per-item allocation;
  animated values live in small per-item state keyed by stable ids, not by index.
- Style values (spacing, radii, row heights, durations) come from one theme/metrics module, never as magic numbers
  in widgets.
- Measure: interaction paths must keep frames < 4 ms; check the CPU renderer as well as the GPU renderer.
