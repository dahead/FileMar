//! Keys and keyboard shortcuts as values: the keys the app reacts to, their modifiers, and shortcuts in GPUI's
//! keystroke notation ("ctrl-shift-t", the form the settings file stores them in). Key names are GPUI's
//! (`Keystroke::key`). A value type below the widgets and the command registry, so both match keys the same way.
//! [`BINDABLE`] lists the keys a view's settings offer for its actions.

use gpui::Keystroke;

macro_rules! keys {
    ($($variant:ident $name:literal $label:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Key { $($variant),* }

        impl Key {
            pub const ALL: &'static [Key] = &[$(Key::$variant),*];

            /// GPUI's name of the key (`Keystroke::key`), also used in the settings file.
            pub fn name(self) -> &'static str {
                match self { $(Key::$variant => $name),* }
            }

            /// The key's name for people where it needs no translation (keys such as Del or Page Up get a translated
            /// name from the command registry's labels).
            pub fn label(self) -> &'static str {
                match self { $(Key::$variant => $label),* }
            }
        }
    };
}

keys! {
    ArrowDown "down" "↓", ArrowLeft "left" "←", ArrowRight "right" "→", ArrowUp "up" "↑",
    Escape "escape" "Esc", Tab "tab" "Tab", Backspace "backspace" "Backspace", Enter "enter" "Enter",
    Space "space" "Space", Insert "insert" "Ins", Delete "delete" "Del", Home "home" "Home", End "end" "End",
    PageUp "pageup" "Page Up", PageDown "pagedown" "Page Down",
    Comma "," ",", Backslash "\\" "\\", Slash "/" "/", Backtick "`" "`", Minus "-" "-", Period "." ".",
    Plus "+" "+", Equals "=" "=", Semicolon ";" ";", Quote "'" "'", OpenBracket "[" "[", CloseBracket "]" "]",
    Num0 "0" "0", Num1 "1" "1", Num2 "2" "2", Num3 "3" "3", Num4 "4" "4", Num5 "5" "5", Num6 "6" "6", Num7 "7" "7",
    Num8 "8" "8", Num9 "9" "9",
    A "a" "A", B "b" "B", C "c" "C", D "d" "D", E "e" "E", F "f" "F", G "g" "G", H "h" "H", I "i" "I", J "j" "J",
    K "k" "K", L "l" "L", M "m" "M", N "n" "N", O "o" "O", P "p" "P", Q "q" "Q", R "r" "R", S "s" "S", T "t" "T",
    U "u" "U", V "v" "V", W "w" "W", X "x" "X", Y "y" "Y", Z "z" "Z",
    F1 "f1" "F1", F2 "f2" "F2", F3 "f3" "F3", F4 "f4" "F4", F5 "f5" "F5", F6 "f6" "F6", F7 "f7" "F7", F8 "f8" "F8",
    F9 "f9" "F9", F10 "f10" "F10", F11 "f11" "F11", F12 "f12" "F12",
    BrowserBack "back" "Back", BrowserForward "forward" "Forward",
}

impl Key {
    /// The key GPUI calls `name` (`None` for keys commands never use).
    pub fn from_name(name: &str) -> Option<Key> {
        Key::ALL.iter().copied().find(|k| k.name() == name)
    }

    /// The key of a GPUI keystroke (`None` for keys commands never use).
    pub fn of(keystroke: &Keystroke) -> Option<Key> {
        Key::from_name(&keystroke.key)
    }

    /// F1 … F12: shortcuts that act even while a text field has the focus.
    pub fn is_function_key(self) -> bool {
        matches!(
            self,
            Key::F1
                | Key::F2
                | Key::F3
                | Key::F4
                | Key::F5
                | Key::F6
                | Key::F7
                | Key::F8
                | Key::F9
                | Key::F10
                | Key::F11
                | Key::F12
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    /// The platform key never takes part in shortcuts.
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

impl Modifiers {
    pub const NONE: Modifiers = Modifiers { ctrl: false, alt: false, shift: false };
    pub const CTRL: Modifiers = Modifiers { ctrl: true, alt: false, shift: false };
    pub const ALT: Modifiers = Modifiers { ctrl: false, alt: true, shift: false };
    pub const SHIFT: Modifiers = Modifiers { ctrl: false, alt: false, shift: true };

    pub const fn plus(self, other: Modifiers) -> Modifiers {
        Modifiers { ctrl: self.ctrl || other.ctrl, alt: self.alt || other.alt, shift: self.shift || other.shift }
    }

    pub fn from_gpui(m: gpui::Modifiers) -> Modifiers {
        Modifiers { ctrl: m.control, alt: m.alt, shift: m.shift }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct KeyboardShortcut {
    pub modifiers: Modifiers,
    pub key: Key,
}

impl KeyboardShortcut {
    pub const fn new(modifiers: Modifiers, key: Key) -> Self {
        KeyboardShortcut { modifiers, key }
    }

    /// The shortcut a GPUI keystroke stands for (`None` for keys commands never use, and with the platform key).
    /// Ctrl+Shift+= types "+" on US layouts: both spellings of the plus key count as [`Key::Plus`].
    pub fn from_keystroke(ks: &Keystroke) -> Option<KeyboardShortcut> {
        if ks.modifiers.platform {
            return None;
        }
        let mut modifiers = Modifiers::from_gpui(ks.modifiers);
        let key = match Key::from_name(&ks.key)? {
            Key::Equals if modifiers.shift => {
                modifiers.shift = false;
                Key::Plus
            }
            key => key,
        };
        Some(KeyboardShortcut::new(modifiers, key))
    }

    /// The shortcut in GPUI's keystroke notation, as the settings file stores it: "ctrl-alt-shift-<key>" with
    /// [`Key::name`]s ("ctrl-shift-t", "alt-left", "ctrl--" for Ctrl+Minus).
    pub fn notation(self) -> String {
        let mut out = String::new();
        for (on, name) in
            [(self.modifiers.ctrl, "ctrl-"), (self.modifiers.alt, "alt-"), (self.modifiers.shift, "shift-")]
        {
            if on {
                out.push_str(name);
            }
        }
        out.push_str(self.key.name());
        out
    }

    /// Parses [`KeyboardShortcut::notation`]'s text; `None` for "" or anything unknown.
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
}

/// GPUI's names of the keys a view's settings offer for binding an action to (first person, platformer).
pub const BINDABLE: &[&str] = &[
    "a",
    "b",
    "c",
    "d",
    "e",
    "f",
    "g",
    "h",
    "i",
    "j",
    "k",
    "l",
    "m",
    "n",
    "o",
    "p",
    "q",
    "r",
    "s",
    "t",
    "u",
    "v",
    "w",
    "x",
    "y",
    "z",
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "tab",
    "space",
    "backspace",
    "escape",
    "enter",
    "/",
    ".",
    ",",
    ";",
    "-",
    "=",
    "[",
    "]",
    "home",
    "end",
    "pageup",
    "pagedown",
    "insert",
    "delete",
];
