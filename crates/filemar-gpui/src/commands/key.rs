//! Keys and shortcuts of the command registry. The names are egui's (`Key::name`), so the shortcuts saved by the
//! egui app (`settings.shortcuts`, "Ctrl+Shift+T") keep working; [`Key::from_gpui`] maps GPUI's key names.

use gpui::Keystroke;

macro_rules! keys {
    ($($variant:ident $name:literal $gpui:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Key { $($variant),* }

        impl Key {
            pub const ALL: &'static [Key] = &[$(Key::$variant),*];

            /// egui's name, used in the settings file.
            pub fn name(self) -> &'static str {
                match self { $(Key::$variant => $name),* }
            }

            /// GPUI's name of the key (`Keystroke::key`).
            pub fn gpui_name(self) -> &'static str {
                match self { $(Key::$variant => $gpui),* }
            }
        }
    };
}

keys! {
    ArrowDown "Down" "down", ArrowLeft "Left" "left", ArrowRight "Right" "right", ArrowUp "Up" "up",
    Escape "Escape" "escape", Tab "Tab" "tab", Backspace "Backspace" "backspace", Enter "Enter" "enter",
    Space "Space" "space", Insert "Insert" "insert", Delete "Delete" "delete", Home "Home" "home", End "End" "end",
    PageUp "PageUp" "pageup", PageDown "PageDown" "pagedown",
    Comma "Comma" ",", Backslash "Backslash" "\\", Slash "Slash" "/", Backtick "Backtick" "`", Minus "Minus" "-",
    Period "Period" ".", Plus "Plus" "+", Equals "Equals" "=", Semicolon "Semicolon" ";", Quote "Quote" "'",
    OpenBracket "OpenBracket" "[", CloseBracket "CloseBracket" "]",
    Num0 "0" "0", Num1 "1" "1", Num2 "2" "2", Num3 "3" "3", Num4 "4" "4", Num5 "5" "5", Num6 "6" "6", Num7 "7" "7",
    Num8 "8" "8", Num9 "9" "9",
    A "A" "a", B "B" "b", C "C" "c", D "D" "d", E "E" "e", F "F" "f", G "G" "g", H "H" "h", I "I" "i", J "J" "j",
    K "K" "k", L "L" "l", M "M" "m", N "N" "n", O "O" "o", P "P" "p", Q "Q" "q", R "R" "r", S "S" "s", T "T" "t",
    U "U" "u", V "V" "v", W "W" "w", X "X" "x", Y "Y" "y", Z "Z" "z",
    F1 "F1" "f1", F2 "F2" "f2", F3 "F3" "f3", F4 "F4" "f4", F5 "F5" "f5", F6 "F6" "f6", F7 "F7" "f7", F8 "F8" "f8",
    F9 "F9" "f9", F10 "F10" "f10", F11 "F11" "f11", F12 "F12" "f12",
    BrowserBack "BrowserBack" "back", BrowserForward "BrowserForward" "forward",
}

impl Key {
    /// Parses egui's names and their aliases ("ArrowDown", "Esc", "+").
    pub fn from_name(name: &str) -> Option<Key> {
        let alias = match name {
            "ArrowDown" => Some(Key::ArrowDown),
            "ArrowLeft" => Some(Key::ArrowLeft),
            "ArrowRight" => Some(Key::ArrowRight),
            "ArrowUp" => Some(Key::ArrowUp),
            "Esc" => Some(Key::Escape),
            "Return" => Some(Key::Enter),
            "Equal" => Some(Key::Equals),
            _ => None,
        };
        alias
            .or_else(|| Key::ALL.iter().copied().find(|k| k.name().eq_ignore_ascii_case(name) || k.gpui_name() == name))
    }

    /// The key of a GPUI keystroke (`None` for keys commands never use).
    pub fn from_gpui(key: &str) -> Option<Key> {
        Key::ALL.iter().copied().find(|k| k.gpui_name() == key)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    /// Ctrl (Windows, Linux); the platform key never takes part in shortcuts.
    pub command: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Modifiers {
    pub const NONE: Modifiers = Modifiers { command: false, alt: false, shift: false };
    pub const COMMAND: Modifiers = Modifiers { command: true, alt: false, shift: false };
    pub const ALT: Modifiers = Modifiers { command: false, alt: true, shift: false };
    pub const SHIFT: Modifiers = Modifiers { command: false, alt: false, shift: true };

    pub const fn plus(self, other: Modifiers) -> Modifiers {
        Modifiers {
            command: self.command || other.command,
            alt: self.alt || other.alt,
            shift: self.shift || other.shift,
        }
    }

    pub fn any(self) -> bool {
        self.command || self.alt || self.shift
    }

    pub fn from_gpui(m: gpui::Modifiers) -> Modifiers {
        Modifiers { command: m.control, alt: m.alt, shift: m.shift }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyboardShortcut {
    pub modifiers: Modifiers,
    pub logical_key: Key,
}

impl KeyboardShortcut {
    pub const fn new(modifiers: Modifiers, logical_key: Key) -> Self {
        KeyboardShortcut { modifiers, logical_key }
    }

    /// The shortcut a GPUI keystroke stands for (`None` for keys commands never use, and with the platform key).
    /// Ctrl+Shift+= types "+" on US layouts: both spellings of the plus key count as [`Key::Plus`].
    pub fn from_keystroke(ks: &Keystroke) -> Option<KeyboardShortcut> {
        if ks.modifiers.platform {
            return None;
        }
        let mut modifiers = Modifiers::from_gpui(ks.modifiers);
        let key = match Key::from_gpui(&ks.key)? {
            Key::Equals if modifiers.shift => {
                modifiers.shift = false;
                Key::Plus
            }
            key => key,
        };
        Some(KeyboardShortcut::new(modifiers, key))
    }
}
