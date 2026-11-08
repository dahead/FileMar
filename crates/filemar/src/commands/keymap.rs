//! The shortcuts in effect: the table's defaults with the user's changes from the settings applied. One keymap for
//! the whole process (all windows run on the UI thread; the lock is never contended).

use super::key::{Key, KeyboardShortcut, Modifiers};
use super::{COMMANDS, Cmd, Command};
use std::collections::BTreeMap;
use std::sync::RwLock;

/// Shortcut per entry of [`COMMANDS`] (same order); empty until [`apply`] ran, then the defaults are used.
static KEYMAP: RwLock<Vec<Option<KeyboardShortcut>>> = RwLock::new(Vec::new());

/// Stable id of a command for the settings file, e.g. `NewTab`, `View(Details)`, `SwitchTab(3)`.
pub fn id(cmd: Cmd) -> String {
    format!("{cmd:?}")
}

fn index(cmd: Cmd) -> usize {
    COMMANDS.iter().position(|c| c.id == cmd).expect("every Cmd is in the table")
}

/// Builds the keymap from the defaults and `overrides` (command id -> shortcut text, "" = none).
pub fn apply(overrides: &BTreeMap<String, String>) {
    let map = COMMANDS
        .iter()
        .map(|c| match overrides.get(&id(c.id)) {
            Some(text) => parse(text),
            None => c.default_shortcut,
        })
        .collect();
    *KEYMAP.write().unwrap_or_else(|e| e.into_inner()) = map;
}

/// The shortcut of `cmd` in effect.
pub fn shortcut(cmd: Cmd) -> Option<KeyboardShortcut> {
    let map = KEYMAP.read().unwrap_or_else(|e| e.into_inner());
    let i = index(cmd);
    if map.is_empty() { COMMANDS[i].default_shortcut } else { map[i] }
}

/// The ready command using `shortcut`, if any.
pub fn command_for(shortcut: KeyboardShortcut) -> Option<&'static Command> {
    COMMANDS.iter().filter(|c| c.shown()).find(|c| self::shortcut(c.id) == Some(shortcut))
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
