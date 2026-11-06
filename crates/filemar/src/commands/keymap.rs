//! The shortcuts in effect: the table's defaults with the user's changes from the settings applied. One keymap for
//! the whole process (all windows run on the UI thread; the lock is never contended).

use super::{COMMANDS, Cmd, Command};
use egui::{Key, KeyboardShortcut, Modifiers};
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

/// Shortcut text for the settings file: "Ctrl+Alt+Shift+Key" with egui's key names.
pub fn format(s: KeyboardShortcut) -> String {
    let mut out = String::new();
    for (on, name) in [(s.modifiers.command || s.modifiers.ctrl, "Ctrl"), (s.modifiers.alt, "Alt")] {
        if on {
            out.push_str(name);
            out.push('+');
        }
    }
    if s.modifiers.shift {
        out.push_str("Shift+");
    }
    out.push_str(s.logical_key.name());
    out
}

/// Parses [`format`]'s text; `None` for "" or anything unknown.
pub fn parse(text: &str) -> Option<KeyboardShortcut> {
    let (mods, key) = text.rsplit_once('+').unwrap_or(("", text));
    let mut modifiers = Modifiers::NONE;
    for m in mods.split('+').filter(|m| !m.is_empty()) {
        match m {
            "Ctrl" => modifiers = modifiers.plus(Modifiers::COMMAND),
            "Alt" => modifiers = modifiers.plus(Modifiers::ALT),
            "Shift" => modifiers = modifiers.plus(Modifiers::SHIFT),
            _ => return None,
        }
    }
    Key::from_name(key).map(|k| KeyboardShortcut::new(modifiers, k))
}

/// The shortcut as the user reads it, in the UI language ("Strg+Umschalt+T" in German).
pub fn label(s: KeyboardShortcut) -> String {
    use filemar_core::i18n::t;
    let mut out = String::new();
    if s.modifiers.command || s.modifiers.ctrl {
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
    out.push_str(key_label(s.logical_key));
    out
}

/// A key's name for people: symbols for punctuation, words for the rest.
pub fn key_label(key: Key) -> &'static str {
    use filemar_core::i18n::t;
    match key {
        Key::Backtick => "`",
        Key::Comma => ",",
        Key::Period => ".",
        Key::Minus => "-",
        Key::Plus => "+",
        Key::Equals => "=",
        Key::Slash => "/",
        Key::Backslash => "\\",
        Key::Semicolon => ";",
        Key::OpenBracket => "[",
        Key::CloseBracket => "]",
        Key::Quote => "'",
        Key::ArrowLeft => "←",
        Key::ArrowRight => "→",
        Key::ArrowUp => "↑",
        Key::ArrowDown => "↓",
        Key::Delete => t("Del"),
        Key::Insert => t("Ins"),
        Key::Escape => "Esc",
        Key::Space => t("Space"),
        Key::Enter => t("Enter"),
        Key::Backspace => t("Backspace"),
        Key::PageUp => t("Page Up"),
        Key::PageDown => t("Page Down"),
        Key::Home => t("Home"),
        Key::End => t("End"),
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        other => other.name(),
    }
}
