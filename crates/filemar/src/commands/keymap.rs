//! The shortcuts in effect: the table's defaults with the user's changes from the settings applied. One keymap for
//! the whole process (all windows run on the UI thread; the lock is never contended).

use super::key::{Key, KeyboardShortcut, Modifiers};
use super::{COMMANDS, Cmd, Command};
use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, RwLock};

/// Position of every command in [`COMMANDS`].
static INDEX: LazyLock<HashMap<Cmd, u16>> =
    LazyLock::new(|| COMMANDS.iter().enumerate().map(|(i, c)| (c.id, i as u16)).collect());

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
                Some(text) => parse(text),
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

static KEYMAP: LazyLock<RwLock<Table>> = LazyLock::new(|| RwLock::new(Table::build(&BTreeMap::new())));

fn table() -> std::sync::RwLockReadGuard<'static, Table> {
    KEYMAP.read().unwrap_or_else(|e| e.into_inner())
}

/// Stable id of a command for the settings file, e.g. `NewTab`, `View(Details)`, `SwitchTab(3)`.
pub fn id(cmd: Cmd) -> String {
    format!("{cmd:?}")
}

/// The position of `cmd` in [`COMMANDS`]; `None` for a parametrized command whose value has no entry (a bug).
pub(super) fn index(cmd: Cmd) -> Option<usize> {
    INDEX.get(&cmd).map(|&i| i as usize)
}

/// Builds the keymap from the defaults and `overrides` (command id -> shortcut text, "" = none); nothing to do
/// when they did not change.
pub fn apply(overrides: &BTreeMap<String, String>) {
    if table().overrides == *overrides {
        return;
    }
    let built = Table::build(overrides);
    *KEYMAP.write().unwrap_or_else(|e| e.into_inner()) = built;
}

/// The shortcut of `cmd` in effect.
pub fn shortcut(cmd: Cmd) -> Option<KeyboardShortcut> {
    index(cmd).and_then(|i| table().by_command[i])
}

/// The ready commands using `shortcut`, in table order.
fn with_using<R>(shortcut: KeyboardShortcut, f: impl FnOnce(&mut dyn Iterator<Item = &'static Command>) -> R) -> R {
    let table = table();
    let found = table.by_shortcut.get(&shortcut).map_or(&[][..], Vec::as_slice);
    f(&mut found.iter().map(|&i| &COMMANDS[i as usize]).filter(|c| c.shown()))
}

/// The ready command `shortcut` runs (the first in table order, should two share it).
pub fn command_for(shortcut: KeyboardShortcut) -> Option<&'static Command> {
    with_using(shortcut, |using| using.next())
}

/// A ready command other than `cmd` using `shortcut`: the one a new shortcut of `cmd` would collide with.
pub fn rival(cmd: Cmd, shortcut: KeyboardShortcut) -> Option<&'static Command> {
    with_using(shortcut, |mut using| Iterator::find(&mut using, |c| c.id != cmd))
}

/// The shortcut of `cmd` when pressing it runs `cmd`: what menus and tooltips show.
pub fn applying(cmd: Cmd) -> Option<KeyboardShortcut> {
    shortcut(cmd).filter(|&s| command_for(s).is_some_and(|c| c.id == cmd))
}

/// Shortcut text for the settings file in GPUI's keystroke notation: "ctrl-alt-shift-<key>" with [`Key::name`]s
/// ("ctrl-shift-t", "alt-left", "ctrl--" for Ctrl+Minus).
pub fn format(s: KeyboardShortcut) -> String {
    let mut out = String::new();
    for (on, name) in [(s.modifiers.ctrl, "ctrl-"), (s.modifiers.alt, "alt-"), (s.modifiers.shift, "shift-")] {
        if on {
            out.push_str(name);
        }
    }
    out.push_str(s.key.name());
    out
}

/// Parses [`format`]'s text; `None` for "" or anything unknown.
pub fn parse(text: &str) -> Option<KeyboardShortcut> {
    let mut modifiers = Modifiers::NONE;
    let mut rest = text;
    // The key is what is left once no modifier prefix matches, so "-" and "+" need no escaping.
    const PREFIXES: [(&str, Modifiers); 3] =
        [("ctrl-", Modifiers::CTRL), ("alt-", Modifiers::ALT), ("shift-", Modifiers::SHIFT)];
    while let Some((m, tail)) =
        PREFIXES.iter().find_map(|&(prefix, m)| rest.strip_prefix(prefix).filter(|t| !t.is_empty()).map(|t| (m, t)))
    {
        modifiers = modifiers.plus(m);
        rest = tail;
    }
    Key::from_name(rest).map(|k| KeyboardShortcut::new(modifiers, k))
}

/// The shortcut as the user reads it, in the UI language ("Strg+Umschalt+T" in German).
pub fn label(s: KeyboardShortcut) -> String {
    use filemar_core::i18n::t;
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
pub fn key_label(key: Key) -> &'static str {
    use filemar_core::i18n::t;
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

#[cfg(test)]
mod tests {
    use super::*;

    /// F5 to F8 by default: Refresh, Next pane, Copy / Move to the other half, whether a split view is shown or not.
    /// (The keymap is the process's: this test only reads it, like every other test.)
    #[test]
    fn function_keys_run_one_command_each() {
        let f = |key| command_for(KeyboardShortcut::new(Modifiers::NONE, key)).map(|c| c.id);
        assert_eq!(f(Key::F5), Some(Cmd::Refresh));
        assert_eq!(f(Key::F6), Some(Cmd::FocusNextPane));
        assert_eq!(f(Key::F7), Some(Cmd::CopyToOtherHalf));
        assert_eq!(f(Key::F8), Some(Cmd::MoveToOtherHalf));
        assert_eq!(applying(Cmd::Refresh), shortcut(Cmd::Refresh));
        let f5 = KeyboardShortcut::new(Modifiers::NONE, Key::F5);
        assert_eq!(rival(Cmd::NewTab, f5).map(|c| c.id), Some(Cmd::Refresh));
        assert_eq!(rival(Cmd::Refresh, f5).map(|c| c.id), None);
    }

    /// The table by shortcut answers what a walk over every command answers (the walk was the old lookup).
    #[test]
    fn lookup_by_shortcut_agrees_with_a_walk_over_the_commands() {
        let walk = |s: KeyboardShortcut| COMMANDS.iter().find(|c| c.shown() && shortcut(c.id) == Some(s)).map(|c| c.id);
        for c in COMMANDS.iter() {
            assert_eq!(Command::get(c.id).id, c.id);
            let Some(s) = shortcut(c.id) else { continue };
            assert_eq!(command_for(s).map(|c| c.id), walk(s), "{}", format(s));
        }
    }

    /// Every value the app builds a parametrized command with has its entry, so [`Command::get`] never falls back.
    #[test]
    fn every_parametrized_command_is_in_the_table() {
        use filemar_core::compare::CompareMode;
        use filemar_core::listing::{group::GroupBy, sort::SortKey};
        use filemar_core::settings::{Theme, ViewMode};
        let views = [
            ViewMode::Details,
            ViewMode::List,
            ViewMode::Tiles,
            ViewMode::MediumIcons,
            ViewMode::LargeIcons,
            ViewMode::Landscape,
        ];
        let keys = [
            SortKey::Name,
            SortKey::Modified,
            SortKey::Type,
            SortKey::Size,
            SortKey::Created,
            SortKey::Accessed,
            SortKey::Changed,
            SortKey::Compare,
            SortKey::Tags,
        ];
        let groups = [
            GroupBy::None,
            GroupBy::Type,
            GroupBy::Modified,
            GroupBy::Size,
            GroupBy::Created,
            GroupBy::Accessed,
            GroupBy::Changed,
            GroupBy::Tags,
        ];
        let colors = (0..=8).chain([super::super::NO_FOLDER_COLOR]);
        let all: Vec<Cmd> =
            views
                .into_iter()
                .map(Cmd::View)
                .chain(Theme::ALL.into_iter().map(Cmd::Theme))
                .chain(keys.into_iter().map(Cmd::SortBy))
                .chain(groups.into_iter().map(Cmd::GroupBy))
                .chain([CompareMode::Fast, CompareMode::Content, CompareMode::Size].map(Cmd::CompareMode))
                .chain([true, false].into_iter().flat_map(|b| {
                    [Cmd::Zoom(b), Cmd::SortDescending(b), Cmd::GoToDifference(b), Cmd::CopyDifferences(b)]
                }))
                .chain(colors.map(Cmd::FolderColor))
                .chain((1..=9).map(Cmd::SwitchTab))
                .chain((1..=9).map(Cmd::ToggleTag))
                .collect();
        for cmd in all {
            assert!(index(cmd).is_some(), "{cmd:?} is not in the command table");
        }
    }

    #[test]
    fn format_writes_gpui_keystroke_notation() {
        let s = KeyboardShortcut::new(Modifiers::CTRL.plus(Modifiers::SHIFT), Key::T);
        assert_eq!(format(s), "ctrl-shift-t");
    }

    #[test]
    fn parse_reads_what_format_writes_for_every_key() {
        let mods = Modifiers::CTRL.plus(Modifiers::ALT).plus(Modifiers::SHIFT);
        for &key in Key::ALL {
            for m in [Modifiers::NONE, Modifiers::CTRL, Modifiers::ALT, mods] {
                let s = KeyboardShortcut::new(m, key);
                assert_eq!(parse(&format(s)), Some(s), "{}", format(s));
            }
        }
    }

    #[test]
    fn parse_refuses_unknown_text() {
        assert_eq!(parse("Ctrl+Shift+T").or(parse("ctrl-")).or(parse("hyper-t")).or(parse("")), None);
    }
}
