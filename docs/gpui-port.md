# GPUI port – conventions

The egui app in `crates/filemar/src/` is ported module by module to GPUI in `crates/filemar-gpui/src/` (`PLAN.md`
phase 17). The egui code is the functional reference: port **every** behavior of a module, not a simplified version.
`docs/fileman-features.md` lists what the app must do. Same module names and file layout where possible
(`crates/filemar/src/list/rename.rs` → `crates/filemar-gpui/src/list/rename.rs`).

## Building and checking

- `crates/filemar-gpui` is its own cargo workspace: run `cargo build`, `cargo clippy`, `cargo fmt` **inside that
  folder**. `cargo test -p filemar-core --test loc_limit` at the repository root checks the 600-line limit for
  every file (aim for ≤ 400 lines; split by responsibility).
- Headless check on Linux (never on the user's desktop):
  ```bash
  export FILEMAR_HEADLESS_BIN=$PWD/crates/filemar-gpui/target/debug/filemar-gpui   # in every shell call
  scripts/headless.sh start; scripts/headless.sh run --fresh [folder]
  scripts/headless.sh key -M ctrl -k t -m ctrl; scripts/headless.sh click X Y [right]; scripts/headless.sh shot
  ```
  The egui app runs the same way without `FILEMAR_HEADLESS_BIN` – compare screenshots with it. Use a separate
  `FILEMAR_HEADLESS_DIR` per worktree/agent so sessions do not collide.
- Windows code cannot be cross-checked from Linux for the GPUI crate; keep platform code in `filemar-platform`.

## Building blocks of the skeleton

- **Shared state:** `crate::shared::Shared` is a GPUI global: `Shared::get(cx)` reads it,
  `cx.update_global::<Shared, _>(|s, cx| …)` changes it (`use gpui::BorrowAppContext as _`). After changing settings
  call `s.save_settings()`; every window observes the global and re-renders.
- **Palette:** `crate::theme::palette(Shared::get(cx).settings.theme, window)` → `&'static Palette` (`window`,
  `layer`, `content`, `popup`, `text`, `text_secondary`, `text_tertiary`, `divider`, `accent`, `dark`).
  `theme::mix(a, b, t)` blends. Sizes and durations only from `theme::metrics` (`m::LIST_ROW_HEIGHT`, …).
- **Texts:** `filemar_core::i18n::t("US English")` / `filemar_core::tf!("{} items", n)`; every new visible text
  needs a German entry in `crates/filemar-core/src/i18n/de/*.rs`.
- **Commands:** `crate::commands` is the egui registry ported 1:1 (`Cmd`, `Command::get(cmd).text()`,
  `.shortcut_label()`, `keymap`). Shortcuts are handled by `app/keyboard.rs` (keys that bubble up to the window);
  what a command does is `Root::run_command` in `app/commands.rs` – add arms there.
- **Window:** `crate::app::Root` is one window (the egui `App`): `tabs`, `active_list()`, `open_menu(entries, at,
  window, cx)`, `focus_list`, `activate_tab`. Layout in `app/layout.rs`.
- **File list:** `crate::list::FileList` is an entity per tab; it emits `ListEvent`s (navigated, shown, context
  menu) that `Root` subscribes to. Loader messages wake it through a channel (`list/loader.rs` `Wake`): background
  threads never touch GPUI state directly – send a message and wake a foreground task (`cx.spawn`).
- **Widgets (`crate::widgets`):** `TextInput` (entity: `cx.new(|cx| TextInput::new(window, cx))`, emits
  `InputEvent::{Changed, Submit, Cancel, Blur, Key}`; `text_field(&input, p, window, cx)` draws its frame),
  `button`, `primary_button`, `flat_button`, `checkbox`, `Tooltip::text("New tab  Ctrl+T")` for `.tooltip(..)`,
  `menu::{PopupMenu, MenuEntry, overlay}` for every popup menu. Add new shared controls here instead of styling
  them inline in several places.
- **Animations:** time-based, interruptible, ease-out, durations from `theme::metrics` (`MOTION_*`); request frames
  only while animating (`window.request_animation_frame()`); "Reduce motion" skips to the end state
  (`filemar-ui` skill §4).

## Rules that stay

- `CLAUDE.md` hard rules: 600 lines per file, US English, performance first (no I/O on the UI thread, no per-item
  allocation in hot paths, sort/filter on index vectors), platform code only in `filemar-platform`.
- Load the `filemar-ui` skill (`.claude/skills/filemar-ui/SKILL.md`) before UI work.
- Prefer moving egui-free code over (copy the file, replace `egui::Context` repaint calls by a wake callback).
