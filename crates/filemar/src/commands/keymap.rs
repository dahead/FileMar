//! The shortcuts in effect: the table's defaults with the user's changes from the settings applied. One keymap for
//! the whole process, the [`Keymap`] GPUI global, set at the start before any window exists.

use super::cmd::Cmd;
use super::table::{COMMANDS, Command, index};
use crate::tabs::Half;
use filemar_core::folder_colors::PaletteColor;
use filemar_core::step::Step;
use filemar_core::zoom::ZoomStep;
use filemar_fs::listing::SortDirection;
use filemar_ui_base::keys::{Key, KeyboardShortcut};
use gpui::{App, Global};
use std::collections::{BTreeMap, HashMap};

/// The shortcuts in effect both ways: per entry of [`COMMANDS`] (same order) and the commands per shortcut (in
/// table order). Built from the defaults, rebuilt by [`apply`] when the user's shortcuts change.
struct Table {
    by_command: Vec<Option<KeyboardShortcut>>,
    by_shortcut: HashMap<KeyboardShortcut, Vec<u16>>,
    /// The overrides this table was built from.
    overrides: BTreeMap<String, String>,
}

impl Table {
    fn build(overrides: &BTreeMap<String, String>) -> Self {
        let by_command: Vec<Option<KeyboardShortcut>> = COMMANDS
            .iter()
            .map(|c| match overrides.get(&id(c.id)) {
                Some(text) => KeyboardShortcut::parse(text),
                None => c.default_shortcut,
            })
            .collect();
        let mut by_shortcut: HashMap<KeyboardShortcut, Vec<u16>> = HashMap::new();
        for (i, s) in by_command.iter().enumerate() {
            if let Some(s) = s
                && COMMANDS[i].ready
            {
                by_shortcut.entry(*s).or_default().push(i as u16);
            }
        }
        Table { by_command, by_shortcut, overrides: overrides.clone() }
    }
}

/// The keymap of the process.
pub(crate) struct Keymap(Table);

impl Global for Keymap {}

impl Keymap {
    /// The keymap of the defaults with `overrides` applied.
    pub(crate) fn new(overrides: &BTreeMap<String, String>) -> Self {
        Keymap(Table::build(overrides))
    }
}

fn table(cx: &App) -> &Table {
    &cx.global::<Keymap>().0
}

/// Stable id of a command for the settings file, e.g. `NewTab`, `View(Details)`, `SwitchTab(3)`; a view's command
/// is stored under the key its spec gives (`FsnPrune`, `PlatDrop(true)`).
pub(crate) fn id(cmd: Cmd) -> String {
    match cmd {
        Cmd::ForView(vc) => match crate::app::views::registry().command(vc) {
            Some(spec) => spec.key.to_owned(),
            None => format!("{cmd:?}"),
        },
        _ => stored_argument_id(cmd).unwrap_or_else(|| format!("{cmd:?}")),
    }
}

/// The id of a command whose argument the settings file keeps in another form: a bool (`Zoom(true)` for zooming
/// in), a palette position (`FolderColor(0)` for red, `FolderColor(255)` for no color) or a mode's stored name
/// (`View(Details)`).
fn stored_argument_id(cmd: Cmd) -> Option<String> {
    let (name, argument) = match cmd {
        Cmd::GoToDifference(step) => ("GoToDifference", (step == Step::Next).to_string()),
        Cmd::CopyDifferences(to) => ("CopyDifferences", (to == Half::Right).to_string()),
        Cmd::Zoom(zoom) => ("Zoom", (zoom == ZoomStep::In).to_string()),
        Cmd::SortDirection(direction) => ("SortDescending", (direction == SortDirection::Descending).to_string()),
        Cmd::FolderColor(color) => ("FolderColor", stored_color_position(color).to_string()),
        Cmd::View(mode) => ("View", mode.as_str().to_owned()),
        _ => return None,
    };
    Some(format!("{name}({argument})"))
}

/// The palette position a folder color command is stored with.
fn stored_color_position(color: Option<PaletteColor>) -> u8 {
    match color {
        Some(PaletteColor::Red) => 0,
        Some(PaletteColor::Orange) => 1,
        Some(PaletteColor::Yellow) => 2,
        Some(PaletteColor::Green) => 3,
        Some(PaletteColor::Teal) => 4,
        Some(PaletteColor::Blue) => 5,
        Some(PaletteColor::Purple) => 6,
        Some(PaletteColor::Pink) => 7,
        Some(PaletteColor::Gray) => 8,
        None => u8::MAX,
    }
}

/// Builds the keymap from the defaults and `overrides` (command id -> shortcut text, "" = none); nothing to do
/// when they did not change.
pub(crate) fn apply(overrides: &BTreeMap<String, String>, cx: &mut App) {
    if table(cx).overrides == *overrides {
        return;
    }
    cx.set_global(Keymap::new(overrides));
}

/// The shortcut of `cmd` in effect.
pub(crate) fn shortcut(cmd: Cmd, cx: &App) -> Option<KeyboardShortcut> {
    index(cmd).and_then(|i| table(cx).by_command[i])
}

/// The ready commands using `shortcut`, in table order.
fn with_using<R>(
    shortcut: KeyboardShortcut,
    cx: &App,
    f: impl FnOnce(&mut dyn Iterator<Item = &'static Command>) -> R,
) -> R {
    let table = table(cx);
    let found = table.by_shortcut.get(&shortcut).map_or(&[][..], Vec::as_slice);
    f(&mut found.iter().map(|&i| &COMMANDS[i as usize]).filter(|c| c.shown()))
}

/// The ready command `shortcut` runs (the first in table order, should two share it).
pub(crate) fn command_for(shortcut: KeyboardShortcut, cx: &App) -> Option<&'static Command> {
    with_using(shortcut, cx, |using| using.next())
}

/// A ready command other than `cmd` using `shortcut`: the one a new shortcut of `cmd` would collide with.
pub(crate) fn rival(cmd: Cmd, shortcut: KeyboardShortcut, cx: &App) -> Option<&'static Command> {
    with_using(shortcut, cx, |mut using| Iterator::find(&mut using, |c| c.id != cmd))
}

/// The shortcut of `cmd` when pressing it runs `cmd`: what menus and tooltips show.
pub(crate) fn applying(cmd: Cmd, cx: &App) -> Option<KeyboardShortcut> {
    shortcut(cmd, cx).filter(|&s| command_for(s, cx).is_some_and(|c| c.id == cmd))
}

/// The shortcut as the user reads it, in the UI language ("Strg+Umschalt+T" in German).
pub(crate) fn label(s: KeyboardShortcut) -> String {
    use filemar_i18n::t;
    let mut out = String::new();
    if s.modifiers.ctrl {
        out.push_str(t("cmd.ctrl"));
        out.push('+');
    }
    if s.modifiers.alt {
        out.push_str(t("cmd.alt"));
        out.push('+');
    }
    if s.modifiers.shift {
        out.push_str(t("cmd.shift"));
        out.push('+');
    }
    out.push_str(key_label(s.key));
    out
}

/// A key's name for people: symbols for punctuation and arrows, words for the rest.
pub(crate) fn key_label(key: Key) -> &'static str {
    use filemar_i18n::t;
    match key {
        Key::Delete => t("cmd.del"),
        Key::Insert => t("cmd.ins"),
        Key::Space => t("cmd.space"),
        Key::Enter => t("cmd.enter"),
        Key::Backspace => t("cmd.backspace"),
        Key::PageUp => t("cmd.page_up"),
        Key::PageDown => t("cmd.page_down"),
        Key::Home => t("cmd.home"),
        Key::End => t("cmd.end"),
        other => other.label(),
    }
}

/// What the window does with `shortcut` before it looks at the keymap, so a command given these keys would never
/// run: the menu bar (F10), the context menu (Shift+F10), the panes (Tab, Shift+Tab) and, while Zoom in keeps its
/// default shortcut (`zoom_default`), Ctrl+= as a second Zoom in. `None`: free for commands. The window's
/// `key_down` checks the same keys in the same order.
pub(crate) fn fixed_use(shortcut: KeyboardShortcut, zoom_default: bool) -> Option<&'static str> {
    use filemar_i18n::t;
    let m = shortcut.modifiers;
    match shortcut.key {
        Key::F10 if !m.ctrl && !m.alt && !m.shift => Some(t("app.f10_gives_menu_bar")),
        Key::F10 if !m.ctrl && !m.alt => Some(t("app.shift_f10_opens_context")),
        Key::Tab if !m.ctrl && !m.alt => Some(t("app.tab_moves_between_panes")),
        Key::Equals if m.ctrl && !m.alt && !m.shift && zoom_default => Some(t("app.ctrl_zooms")),
        _ => None,
    }
}

/// The shortcut in effect for `cmd`, as the user reads it.
pub(crate) fn shortcut_label(cmd: Cmd, cx: &App) -> Option<String> {
    applying(cmd, cx).map(label)
}
