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

/// Commands for the second list (dual pane). Their shortcuts may be those of another command – by default F5 and
/// F6, like Refresh and Next pane: while the second list is shown they win, otherwise the other command does.
pub fn for_second_list(cmd: Cmd) -> bool {
    matches!(cmd, Cmd::CopyToSecondList | Cmd::MoveToSecondList)
}

/// Runs `f` over the shown commands using `shortcut`, in table order.
fn with_using<R>(shortcut: KeyboardShortcut, f: impl FnOnce(&mut dyn Iterator<Item = &'static Command>) -> R) -> R {
    let table = table();
    let found = table.by_shortcut.get(&shortcut).map_or(&[][..], Vec::as_slice);
    f(&mut found.iter().map(|&i| &COMMANDS[i as usize]).filter(|c| c.shown()))
}

/// The ready command `shortcut` runs; `second`: the second list is shown (and no text field has the keyboard).
/// Of two commands with these keys, the one that belongs to that state runs.
pub fn command_in(shortcut: KeyboardShortcut, second: bool) -> Option<&'static Command> {
    with_using(shortcut, |using| {
        let first = using.next()?;
        if for_second_list(first.id) == second {
            return Some(first);
        }
        // `&mut dyn Iterator` is an iterator itself (`find` needs a sized receiver).
        for c in using {
            if for_second_list(c.id) == second {
                return Some(c);
            }
        }
        Some(first)
    })
}

/// The ready command using `shortcut` without the second list, if any.
pub fn command_for(shortcut: KeyboardShortcut) -> Option<&'static Command> {
    command_in(shortcut, false)
}

/// The ready command of the same kind as `cmd` (for the second list or not) using `shortcut`: the one a new
/// shortcut of `cmd` would collide with.
pub fn rival(cmd: Cmd, shortcut: KeyboardShortcut) -> Option<&'static Command> {
    let kind = for_second_list(cmd);
    with_using(shortcut, |mut using| Iterator::find(&mut using, |c| for_second_list(c.id) == kind))
}

/// The shortcut of `cmd` when pressing it runs `cmd` in this state (`second` as for [`command_in`]): what menus
/// and tooltips show.
pub fn applying(cmd: Cmd, second: bool) -> Option<KeyboardShortcut> {
    shortcut(cmd).filter(|&s| command_in(s, second).is_some_and(|c| c.id == cmd))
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
        out.push_str(t("Ctrl"));
        out.push('+');
    }
    if s.modifiers.alt {
        out.push_str(t("Alt"));
        out.push('+');
    }
    if s.modifiers.shift {
        out.push_str(t("Shift"));
        out.push('+');
    }
    out.push_str(key_label(s.key));
    out
}

/// A key's name for people: symbols for punctuation and arrows, words for the rest.
pub fn key_label(key: Key) -> &'static str {
    use filemar_core::i18n::t;
    match key {
        Key::Delete => t("Del"),
        Key::Insert => t("Ins"),
        Key::Space => t("Space"),
        Key::Enter => t("Enter"),
        Key::Backspace => t("Backspace"),
        Key::PageUp => t("Page Up"),
        Key::PageDown => t("Page Down"),
        Key::Home => t("Home"),
        Key::End => t("End"),
        other => other.label(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F5 / F6 by default: Refresh / Next pane, with the second list Copy / Move to it. (The keymap is the
    /// process's: this test only reads it, like every other test.)
    #[test]
    fn the_second_list_takes_its_keys_while_it_is_shown() {
        let f5 = KeyboardShortcut::new(Modifiers::NONE, Key::F5);
        let f6 = KeyboardShortcut::new(Modifiers::NONE, Key::F6);
        let run = |s, second| command_in(s, second).map(|c| c.id);
        assert_eq!(run(f5, false), Some(Cmd::Refresh));
        assert_eq!(run(f6, false), Some(Cmd::FocusNextPane));
        assert_eq!(run(f5, true), Some(Cmd::CopyToSecondList));
        assert_eq!(run(f6, true), Some(Cmd::MoveToSecondList));
        assert_eq!(run(KeyboardShortcut::new(Modifiers::SHIFT, Key::F6), true), Some(Cmd::FocusPreviousPane));
        // Menus show the key only where it runs the command.
        assert_eq!(applying(Cmd::Refresh, false), Some(f5));
        assert_eq!(applying(Cmd::Refresh, true), None);
        assert_eq!(applying(Cmd::MoveToSecondList, true), Some(f6));
        assert_eq!(applying(Cmd::MoveToSecondList, false), None);
        assert_eq!(applying(Cmd::NewTab, true), shortcut(Cmd::NewTab));
        // The shortcut editor: F5 for a second-list command collides with the other second-list command only.
        assert_eq!(rival(Cmd::MoveToSecondList, f5).map(|c| c.id), Some(Cmd::CopyToSecondList));
        assert_eq!(rival(Cmd::NewTab, f5).map(|c| c.id), Some(Cmd::Refresh));
    }

    /// The table by shortcut answers what a walk over every command answers (the walk was the old lookup).
    #[test]
    fn lookup_by_shortcut_agrees_with_a_walk_over_the_commands() {
        let walk = |s: KeyboardShortcut, second: bool| {
            let mut using = COMMANDS.iter().filter(|c| c.shown() && shortcut(c.id) == Some(s));
            let first = using.next()?;
            if for_second_list(first.id) == second {
                return Some(first.id);
            }
            using.find(|c| for_second_list(c.id) == second).or(Some(first)).map(|c| c.id)
        };
        for c in COMMANDS.iter() {
            assert_eq!(Command::get(c.id).id, c.id);
            let Some(s) = shortcut(c.id) else { continue };
            for second in [false, true] {
                assert_eq!(command_in(s, second).map(|c| c.id), walk(s, second), "{}", format(s));
            }
        }
    }

    /// Every value the app builds a parametrized command with has its entry, so [`Command::get`] never falls back.
    #[test]
    fn every_parametrized_command_is_in_the_table() {
        use filemar_core::copy_path::PathFormat;
        use filemar_core::listing::{group::GroupBy, sort::SortKey};
        use filemar_core::settings::{Theme, ViewMode};
        let views = [ViewMode::Details, ViewMode::List, ViewMode::Tiles, ViewMode::MediumIcons, ViewMode::LargeIcons];
        let keys = [
            SortKey::Name,
            SortKey::Modified,
            SortKey::Type,
            SortKey::Size,
            SortKey::Created,
            SortKey::Accessed,
            SortKey::Changed,
        ];
        let groups = [
            GroupBy::None,
            GroupBy::Type,
            GroupBy::Modified,
            GroupBy::Size,
            GroupBy::Created,
            GroupBy::Accessed,
            GroupBy::Changed,
        ];
        // The full path is `Cmd::CopyPath`.
        let formats =
            [PathFormat::Name, PathFormat::Folder, PathFormat::Quoted, PathFormat::Uri, PathFormat::ForwardSlashes];
        let colors = (0..=8).chain([super::super::NO_FOLDER_COLOR]);
        let all: Vec<Cmd> = views
            .into_iter()
            .map(Cmd::View)
            .chain(Theme::ALL.into_iter().map(Cmd::Theme))
            .chain(keys.into_iter().map(Cmd::SortBy))
            .chain(groups.into_iter().map(Cmd::GroupBy))
            .chain(formats.into_iter().map(Cmd::CopyPathAs))
            .chain([true, false].into_iter().flat_map(|b| [Cmd::Zoom(b), Cmd::SortDescending(b)]))
            .chain(colors.map(Cmd::FolderColor))
            .chain((1..=9).map(Cmd::SwitchTab))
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
