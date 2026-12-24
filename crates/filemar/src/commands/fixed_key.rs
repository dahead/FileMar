//! Keys the window keeps for itself: it handles them before it looks at the keymap, so a command given these keys
//! would never run. One answer for the window's key handling and for the shortcut settings, which refuse them and
//! list them as fixed keys.

use filemar_core::keys::{Key, KeyboardShortcut, Modifiers};
use filemar_i18n::{t, tf};
use filemar_platform::MenuBarPlace;
use filemar_ui_base::keys::keyboard;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FixedKey {
    /// F10 alone gives the window's menu bar the keyboard (Alt alone too, which is no shortcut); free where the
    /// system shows the menu bar.
    MenuBar,
    /// The Menu key or Shift+F10 opens the context menu.
    ContextMenu,
    /// Tab and Shift+Tab move between the panes.
    PaneSwitch,
    /// Ctrl+= (Cmd+= on a Mac) zooms in as well (US layouts have "+" on Shift+=), while Zoom in keeps its default shortcut.
    ZoomAlias,
}

impl FixedKey {
    /// The fixed use of `shortcut`; `zoom_alias`: Ctrl+= is Zoom in's second shortcut now. `None`: free for commands.
    pub(crate) fn of(shortcut: KeyboardShortcut, zoom_alias: bool) -> Option<FixedKey> {
        let m = shortcut.modifiers;
        let plain = m == Modifiers::NONE;
        let menu_bar = filemar_platform::current().capabilities().menu_bar;
        match shortcut.key {
            Key::F10 if plain && menu_bar == MenuBarPlace::Window => Some(FixedKey::MenuBar),
            Key::F10 if m == Modifiers::SHIFT => Some(FixedKey::ContextMenu),
            Key::Menu if plain => Some(FixedKey::ContextMenu),
            Key::Tab if !m.beyond_shift() => Some(FixedKey::PaneSwitch),
            Key::Equals if m == keyboard().command() && zoom_alias => Some(FixedKey::ZoomAlias),
            _ => None,
        }
    }

    /// What the window does with the keys, as the reason a command cannot have them.
    pub(crate) fn reason(self) -> String {
        match self {
            FixedKey::MenuBar => t("app.f10_gives_menu_bar").to_owned(),
            FixedKey::ContextMenu => t("app.shift_f10_opens_context").to_owned(),
            FixedKey::PaneSwitch => t("app.tab_moves_between_panes").to_owned(),
            FixedKey::ZoomAlias => tf!("app.ctrl_zooms", self.keys_label()),
        }
    }

    /// The keys as the user reads them ("Alt | F10").
    pub(crate) fn keys_label(self) -> String {
        let key = |modifiers, key| KeyboardShortcut::new(modifiers, key).label(keyboard());
        match self {
            FixedKey::MenuBar => format!("{} | {}", Modifiers::ALT.label(keyboard()), key(Modifiers::NONE, Key::F10)),
            FixedKey::ContextMenu => format!("{} | {}", key(Modifiers::SHIFT, Key::F10), Key::Menu.label()),
            FixedKey::PaneSwitch => key(Modifiers::NONE, Key::Tab),
            FixedKey::ZoomAlias => key(keyboard().command(), Key::Equals),
        }
    }
}
