//! Key presses as GPUI reports them, read as the app's key values (`filemar_core::keys`): [`Pressed::of`] gives the
//! [`Key`] or the [`KeyboardShortcut`] of a GPUI keystroke, so widgets, views and the keymap read presses the same way;
//! [`AsKeystroke`] turns a shortcut back into the keystroke GPUI shows (a menu row's hint).

use filemar_core::keys::{Key, Keyboard, KeyboardShortcut, Modifiers};
use gpui::Keystroke;

/// The conventions of the keyboard filemar runs with.
pub fn keyboard() -> Keyboard {
    filemar_platform::current().capabilities().os.keyboard()
}

/// The modifiers GPUI reports held, as the app's.
pub fn modifiers(held: &gpui::Modifiers) -> Modifiers {
    Modifiers { ctrl: held.control, alt: held.alt, shift: held.shift, cmd: held.platform }
}

/// A key value read from a GPUI keystroke.
pub trait Pressed: Sized {
    /// The value `keystroke` stands for (`None` for keys the app never reacts to).
    fn of(keystroke: &Keystroke) -> Option<Self>;
}

impl Pressed for Key {
    fn of(keystroke: &Keystroke) -> Option<Key> {
        Key::from_name(&keystroke.key)
    }
}

impl Pressed for KeyboardShortcut {
    /// `None` also with the Windows key of a PC, which never takes part in shortcuts; on a Mac that is Cmd. Ctrl+Shift+= types "+" on US layouts:
    /// both spellings of the plus key count as [`Key::Plus`].
    fn of(keystroke: &Keystroke) -> Option<KeyboardShortcut> {
        let m = keystroke.modifiers;
        if m.platform && keyboard() == Keyboard::Pc {
            return None;
        }
        let mut modifiers = modifiers(&m);
        let key = match Key::from_name(&keystroke.key)? {
            Key::Equals if modifiers.shift => {
                modifiers.shift = false;
                Key::Plus
            }
            key => key,
        };
        Some(KeyboardShortcut::new(modifiers, key))
    }
}

/// A key value as the GPUI keystroke that presses it.
pub trait AsKeystroke {
    /// The keystroke [`Pressed::of`] reads as this value again.
    fn keystroke(self) -> Keystroke;
}

impl AsKeystroke for KeyboardShortcut {
    fn keystroke(self) -> Keystroke {
        let m = self.modifiers;
        Keystroke {
            modifiers: gpui::Modifiers {
                control: m.ctrl,
                alt: m.alt,
                shift: m.shift,
                platform: m.cmd,
                ..gpui::Modifiers::default()
            },
            key: self.key.name().into(),
            key_char: None,
        }
    }
}
