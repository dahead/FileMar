# GPUI code – conventions

The UI in `crates/filemar/src/` is GPUI. It was ported from the egui app (2026-11-08; the egui code is in
the git history before the switch, e.g. `git show 3692785:crates/filemar/src/list/rename.rs`). `docs/fileman-features.md`
lists what the app must do.

## Building and checking

- `cargo build`, `cargo clippy --all-targets`, `cargo fmt --all`, `cargo test` at the repository root (the first build
  fetches Zed's repository). The GPUI crate cannot be cross-checked for Windows from Linux.
- Headless check on Linux (never on the user's desktop):
  ```bash
  scripts/headless.sh start; scripts/headless.sh run --fresh [folder]
  scripts/headless.sh key -M ctrl -k t -m ctrl; scripts/headless.sh click X Y [right]; scripts/headless.sh shot
  ```
  Use a separate `FILEMAR_HEADLESS_DIR` per parallel session so they do not collide.

## Building blocks

- **Shared state:** `crate::shared::Shared` is a GPUI global: `Shared::get(cx)` reads it,
  `cx.update_global::<Shared, _>(|s, cx| …)` changes it (`use gpui::BorrowAppContext as _`). After changing settings
  call `s.save_settings()`; every window observes the global and re-renders.
- **Palette:** `crate::theme::palette(Shared::get(cx).settings.theme, window)` → `&'static Palette` (`window`,
  `layer`, `content`, `popup`, `text`, `text_secondary`, `text_tertiary`, `divider`, `accent`, `dark`).
  `theme::mix(a, b, t)` blends. Sizes and durations only from `theme::metrics` (`m::LIST_ROW_HEIGHT`, …).
- **Texts:** the code holds message ids (`area.name`), the texts are in the catalogs (English too):
  `filemar_core::i18n::t("common.cancel")` / `filemar_core::tf!("common.x_of_y", a, b)`, counts with
  `filemar_core::tn!("common.items", n)`, labels in tables with `tr_mark!("…")` (translated where shown).
  New ids: `cargo run -p filemar-i18n -- update`, then their texts in `crates/filemar-core/i18n/en.po` and `de.po`.
- **Commands:** `crate::commands` is the egui registry ported 1:1 (`Cmd`, `Command::get(cmd).text()`,
  `.shortcut_label()`, `keymap`). Shortcuts are handled by `app/keyboard.rs` (keys that bubble up to the window);
  what a command does is `Root::run_command` in `app/commands.rs` – add arms there.
- **Window:** `crate::app::Root` is one window (the egui `App`): `tabs`, `active_list()`, `open_menu(entries, at,
  window, cx)`, `focus_list`, `activate_tab`. Layout in `app/layout.rs`.
- **Cached bars:** GPUI renders the window's root (`Root::render`) on every frame of the window, so the title bar,
  navigation bar, command bar, navigation pane and status bar are cached views (`app/parts.rs`): GPUI reuses their
  last output until they are notified. They follow `Root` (`cx.notify()` on `Root` builds them again) and a
  refresh of the whole window (`window.refresh()`, `cx.refresh_windows()`, focus changes, drags). What a bar shows
  of a list must be part of `FileList::chrome_stamp` – a list's own `cx.notify()` (hover, scrolling, thumbnails)
  repaints the list alone. State that changes in the background reaches the bars through the repaint waker
  (`cx.refresh_windows()`). The self-test's `render` group checks that a change of the list alone builds no bar.
- **File list:** `crate::list::FileList` is an entity per tab; it emits `ListEvent`s (navigated, shown, context
  menu) that `Root` subscribes to. Loader messages wake it through a channel (`list/loader.rs` `Wake`): background
  threads never touch GPUI state directly – send a message and wake a foreground task (`cx.spawn`).
- **Widgets (`crate::widgets`):** `TextInput` (entity: `cx.new(|cx| TextInput::new(window, cx))`, emits
  `InputEvent::{Changed, Submit, Cancel, Blur, Key}`; `text_field(&input, p, window, cx)` draws its frame; `.multiline(rows)` makes it a field of several lines without
  wrapping, Enter starts a line and Ctrl+Enter submits, framed by `text_area_field`),
  `button`, `primary_button`, `checkbox`, `Tooltip::text("New tab  Ctrl+T")` for `.tooltip(..)`,
  `menu::{PopupMenu, MenuEntry, overlay}` for every popup menu. Add new shared controls here instead of styling
  them inline in several places.
- **Keyboard focus:** buttons, check boxes, radio buttons, chips, links, swatches and drop-downs are
  `widgets::focus::Control`s (chain them like a `Stateful<Div>`): Tab stops with a focus ring after keyboard input;
  GPUI clicks a focused one when Enter or Space is released (a check box or radio button: Space only). A dialog's
  own Enter (its default button) must step aside while `focus::on_button(window)`. The outermost element of a modal
  dialog gets `focus::dialog_keys` (key context `Dialog`, Tab stays inside; `widgets::modal::overlay` does it for
  the hosted dialogs). Controls in the main window's bars and panels are `.passive()`: a click there must not take
  the file list's focus. A control or text field reached by Tab inside `scroll::scroll_y` scrolls into view.
- **Animations:** time-based, interruptible, ease-out, durations from `theme::metrics` (`MOTION_*`); request frames
  only while animating, through `anim::request_frame` (20 frames per second without a graphics card), never
  `window.request_animation_frame()` or GPUI's `with_animation` directly; "Reduce motion" skips to the end state
  (`filemar-ui` skill §4). Looping indicators (spinners, the busy bar) are `anim::looping`: phase from the shared
  clock, standing still with "Reduce motion: On".

## Rules that stay

- `CLAUDE.md` hard rules: 600 lines per file, US English, performance first (no I/O on the UI thread, no per-item
  allocation in hot paths, sort/filter on index vectors), platform code only in `filemar-platform`.
- Load the `filemar-ui` skill (`.claude/skills/filemar-ui/SKILL.md`) before UI work.
