//! Keys and keyboard shortcuts as values: the keys the app reacts to, their modifiers, and shortcuts in the keystroke
//! notation of the UI toolkit ("ctrl-shift-t", the form the settings file stores them in). Below the settings, the
//! widgets and the command registry, so all of them match keys the same way, and the one place where keys get their
//! names for people. [`BINDABLE`] lists the keys a view's settings offer for its actions. Reading a key press of the
//! toolkit is the UI base's.

use filemar_i18n::{t, tr_mark};

macro_rules! keys {
    ($($variant:ident $name:literal $symbol:literal),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Key { $($variant),* }

        impl Key {
            pub const ALL: &'static [Key] = &[$(Key::$variant),*];

            /// The toolkit's name of the key, also used in the settings file.
            pub fn name(self) -> &'static str {
                match self { $(Key::$variant => $name),* }
            }

            /// What the key cap shows, for keys whose name needs no translation.
            fn symbol(self) -> &'static str {
                match self { $(Key::$variant => $symbol),* }
            }
        }
    };
}

keys! {
    ArrowDown "down" "↓", ArrowLeft "left" "←", ArrowRight "right" "→", ArrowUp "up" "↑",
    Escape "escape" "Esc", Tab "tab" "Tab", Backspace "backspace" "Backspace", Enter "enter" "Enter",
    Space "space" "Space", Insert "insert" "Ins", Delete "delete" "Del", Home "home" "Home", End "end" "End",
    PageUp "pageup" "Page Up", PageDown "pagedown" "Page Down", Menu "menu" "Menu",
    Comma "," ",", Backslash "\\" "\\", Slash "/" "/", Backtick "`" "`", Minus "-" "-", Period "." ".",
    Plus "+" "+", Equals "=" "=", Semicolon ";" ";", Quote "'" "'", OpenBracket "[" "[", CloseBracket "]" "]",
    Tilde "~" "~", Caret "^" "^", Degree "°" "°", DeadCircumflex "dead_circumflex" "^",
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
    /// The key the toolkit calls `name` (`None` for keys the app never reacts to).
    pub fn from_name(name: &str) -> Option<Key> {
        Key::ALL.iter().copied().find(|k| k.name() == name)
    }

    /// The key's name for people, in the UI language: symbols for punctuation and arrows, words for the rest
    /// ("Entf" for Delete in German).
    pub fn label(self) -> &'static str {
        match self {
            Key::Delete => t("cmd.del"),
            Key::Insert => t("cmd.ins"),
            Key::Space => t("cmd.space"),
            Key::Enter => t("cmd.enter"),
            Key::Backspace => t("cmd.backspace"),
            Key::PageUp => t("cmd.page_up"),
            Key::PageDown => t("cmd.page_down"),
            Key::Home => t("cmd.home"),
            Key::End => t("cmd.end"),
            Key::Menu => t("cmd.menu_key"),
            other => other.symbol(),
        }
    }

    /// The key as the Mac's menus write it in a shortcut: a symbol where it has one there, else its name.
    fn mac_symbol(self) -> &'static str {
        match self {
            Key::Backspace => "⌫",
            Key::Delete => "⌦",
            Key::Enter => "↩",
            Key::Escape => "⎋",
            Key::Tab => "⇥",
            Key::PageUp => "⇞",
            Key::PageDown => "⇟",
            Key::Home => "↖",
            Key::End => "↘",
            other => other.label(),
        }
    }

    /// The number of a function key (5 for F5); `None` for every other key.
    pub fn function_number(self) -> Option<u8> {
        Some(match self {
            Key::F1 => 1,
            Key::F2 => 2,
            Key::F3 => 3,
            Key::F4 => 4,
            Key::F5 => 5,
            Key::F6 => 6,
            Key::F7 => 7,
            Key::F8 => 8,
            Key::F9 => 9,
            Key::F10 => 10,
            Key::F11 => 11,
            Key::F12 => 12,
            _ => return None,
        })
    }

    /// F1 … F12: shortcuts that act even while a text field has the focus.
    pub fn is_function_key(self) -> bool {
        self.function_number().is_some()
    }

    /// The digit of a digit key (3 for the key 3); `None` for every other key.
    pub fn digit(self) -> Option<u8> {
        Some(match self {
            Key::Num0 => 0,
            Key::Num1 => 1,
            Key::Num2 => 2,
            Key::Num3 => 3,
            Key::Num4 => 4,
            Key::Num5 => 5,
            Key::Num6 => 6,
            Key::Num7 => 7,
            Key::Num8 => 8,
            Key::Num9 => 9,
            _ => return None,
        })
    }

    /// A … Z.
    pub fn is_letter(self) -> bool {
        matches!(
            self,
            Key::A
                | Key::B
                | Key::C
                | Key::D
                | Key::E
                | Key::F
                | Key::G
                | Key::H
                | Key::I
                | Key::J
                | Key::K
                | Key::L
                | Key::M
                | Key::N
                | Key::O
                | Key::P
                | Key::Q
                | Key::R
                | Key::S
                | Key::T
                | Key::U
                | Key::V
                | Key::W
                | Key::X
                | Key::Y
                | Key::Z
        )
    }

    /// Letters and digits: keys that type text when pressed without Ctrl or Alt (type-ahead in the list, text
    /// fields).
    pub fn types_text(self) -> bool {
        self.is_letter() || self.digit().is_some()
    }

    /// The key left of 1, by what it reports on the common layouts: ` on US layouts (~ shifted), ^ and ° on German
    /// ones (also as a dead key).
    pub fn is_left_of_one(self) -> bool {
        matches!(self, Key::Backtick | Key::Tilde | Key::Caret | Key::Degree | Key::DeadCircumflex)
    }

    /// The key left of 1 with Shift, reported as its shifted character (macOS reports no Shift with it).
    pub fn is_shifted_left_of_one(self) -> bool {
        matches!(self, Key::Tilde | Key::Degree)
    }
}

/// Whose conventions the keyboard follows: which modifier gives commands, which ones type characters, and how
/// shortcuts are written for people.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Keyboard {
    /// Linux and Windows: Ctrl gives commands, and the Windows key takes no part in shortcuts.
    #[default]
    Pc,
    /// macOS: Cmd gives commands, Option types further characters.
    Mac,
}

impl Keyboard {
    /// The modifier of commands: Ctrl, or Cmd on a Mac.
    pub const fn command(self) -> Modifiers {
        match self {
            Keyboard::Pc => Modifiers::CTRL,
            Keyboard::Mac => Modifiers::CMD,
        }
    }

    /// The default shortcut here for one written down for a PC: on a Mac, Cmd takes the place of Ctrl, except for
    /// switching tabs and the shell, which use Ctrl there as well (Cmd+Tab and Cmd+` are the system's).
    pub fn default_for(self, pc: KeyboardShortcut) -> KeyboardShortcut {
        let ctrl_everywhere = matches!(pc.key, Key::Tab | Key::PageUp | Key::PageDown | Key::Backtick);
        match self {
            Keyboard::Mac if pc.modifiers.ctrl && !ctrl_everywhere => {
                let modifiers = Modifiers { ctrl: false, cmd: true, ..pc.modifiers };
                KeyboardShortcut::new(modifiers, pc.key)
            }
            Keyboard::Pc | Keyboard::Mac => pc,
        }
    }

    /// Whether a character key types text with `modifiers` held, so a shortcut needs others.
    pub fn types_with(self, modifiers: Modifiers) -> bool {
        !modifiers.ctrl && !modifiers.cmd && (self.alt_types() || !modifiers.alt)
    }

    /// Alt (Option) types further characters, such as @ on a German Mac.
    pub fn alt_types(self) -> bool {
        match self {
            Keyboard::Pc => false,
            Keyboard::Mac => true,
        }
    }

    /// Copying shares Ctrl+C with interrupting the program in a shell.
    pub fn copy_interrupts(self) -> bool {
        self.command() == Modifiers::CTRL
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The Mac's Cmd key; on Linux and Windows no key press has it.
    pub cmd: bool,
}

impl Modifiers {
    pub const NONE: Modifiers = Modifiers { ctrl: false, alt: false, shift: false, cmd: false };
    pub const CTRL: Modifiers = Modifiers { ctrl: true, ..Modifiers::NONE };
    pub const ALT: Modifiers = Modifiers { alt: true, ..Modifiers::NONE };
    pub const SHIFT: Modifiers = Modifiers { shift: true, ..Modifiers::NONE };
    pub const CMD: Modifiers = Modifiers { cmd: true, ..Modifiers::NONE };

    pub const fn plus(self, other: Modifiers) -> Modifiers {
        Modifiers {
            ctrl: self.ctrl || other.ctrl,
            alt: self.alt || other.alt,
            shift: self.shift || other.shift,
            cmd: self.cmd || other.cmd,
        }
    }

    /// Ctrl, Alt or Cmd is held: more than the Shift that types capitals.
    pub fn beyond_shift(self) -> bool {
        self.ctrl || self.alt || self.cmd
    }

    /// The modifiers as the user reads them: "Strg+Umschalt" in German, "⇧⌘" on a Mac.
    pub fn label(self, keyboard: Keyboard) -> String {
        match keyboard {
            Keyboard::Pc => {
                let names = [
                    (self.ctrl, tr_mark!("cmd.ctrl")),
                    (self.alt, tr_mark!("cmd.alt")),
                    (self.shift, tr_mark!("cmd.shift")),
                    (self.cmd, tr_mark!("cmd.cmd")),
                ];
                names.into_iter().filter(|(on, _)| *on).map(|(_, id)| t(id)).collect::<Vec<_>>().join("+")
            }
            // In the order of the Mac's own menus.
            Keyboard::Mac => {
                let symbols = [(self.ctrl, '⌃'), (self.alt, '⌥'), (self.shift, '⇧'), (self.cmd, '⌘')];
                symbols.into_iter().filter(|(on, _)| *on).map(|(_, symbol)| symbol).collect()
            }
        }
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

    /// The shortcut in the toolkit's keystroke notation, as the settings file stores it: "ctrl-alt-shift-cmd-<key>"
    /// with [`Key::name`]s ("ctrl-shift-t", "alt-left", "ctrl--" for Ctrl+Minus).
    pub fn notation(self) -> String {
        let mut out = String::new();
        for (on, name) in [
            (self.modifiers.ctrl, "ctrl-"),
            (self.modifiers.alt, "alt-"),
            (self.modifiers.shift, "shift-"),
            (self.modifiers.cmd, "cmd-"),
        ] {
            if on {
                out.push_str(name);
            }
        }
        out.push_str(self.key.name());
        out
    }

    /// The shortcut as the user reads it, in the UI language ("Strg+Umschalt+T" in German, "⇧⌘T" on a Mac).
    pub fn label(self, keyboard: Keyboard) -> String {
        let mut out = self.modifiers.label(keyboard);
        match keyboard {
            Keyboard::Pc => {
                if !out.is_empty() {
                    out.push('+');
                }
                out.push_str(self.key.label());
            }
            Keyboard::Mac => out.push_str(self.key.mac_symbol()),
        }
        out
    }

    /// Parses [`KeyboardShortcut::notation`]'s text; `None` for "" or anything unknown.
    pub fn parse(text: &str) -> Option<KeyboardShortcut> {
        let mut modifiers = Modifiers::NONE;
        let mut rest = text;
        // The key is what is left once no modifier prefix matches, so "-" and "+" need no escaping.
        const PREFIXES: [(&str, Modifiers); 4] = [
            ("ctrl-", Modifiers::CTRL),
            ("alt-", Modifiers::ALT),
            ("shift-", Modifiers::SHIFT),
            ("cmd-", Modifiers::CMD),
        ];
        while let Some((m, tail)) =
            PREFIXES.iter().find_map(|&(prefix, m)| rest.strip_prefix(prefix).filter(|t| !t.is_empty()).map(|t| (m, t)))
        {
            modifiers = modifiers.plus(m);
            rest = tail;
        }
        Key::from_name(rest).map(|k| KeyboardShortcut::new(modifiers, k))
    }
}

/// The keys a view's settings offer for binding an action to (first person, platformer).
pub const BINDABLE: &[Key] = &[
    Key::A,
    Key::B,
    Key::C,
    Key::D,
    Key::E,
    Key::F,
    Key::G,
    Key::H,
    Key::I,
    Key::J,
    Key::K,
    Key::L,
    Key::M,
    Key::N,
    Key::O,
    Key::P,
    Key::Q,
    Key::R,
    Key::S,
    Key::T,
    Key::U,
    Key::V,
    Key::W,
    Key::X,
    Key::Y,
    Key::Z,
    Key::Num0,
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
    Key::Tab,
    Key::Space,
    Key::Backspace,
    Key::Escape,
    Key::Enter,
    Key::Slash,
    Key::Period,
    Key::Comma,
    Key::Semicolon,
    Key::Minus,
    Key::Equals,
    Key::OpenBracket,
    Key::CloseBracket,
    Key::Home,
    Key::End,
    Key::PageUp,
    Key::PageDown,
    Key::Insert,
    Key::Delete,
];
