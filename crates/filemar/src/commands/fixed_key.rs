//! Keys the window keeps for itself: it handles them before it looks at the keymap, so a command given these keys
//! would never run. One answer for the window's key handling and for the shortcut settings, which refuse them and
//! list them as fixed keys.

use filemar_i18n::t;
use filemar_ui_base::keys::{Key, KeyboardShortcut, Modifiers};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FixedKey {
    /// F10 alone gives the menu bar the keyboard (Alt alone too, which is no shortcut).
    MenuBar,
    /// The Menu key or Shift+F10 opens the context menu.
    ContextMenu,
    /// Tab and Shift+Tab move between the panes.
    PaneSwitch,
    /// Ctrl+= zooms in as well (US layouts have "+" on Shift+=), while Zoom in keeps its default shortcut.
    ZoomAlias,
}

impl FixedKey {
    /// The fixed use of `shortcut`; `zoom_alias`: Ctrl+= is Zoom in's second shortcut now. `None`: free for commands.
    pub(crate) fn of(shortcut: KeyboardShortcut, zoom_alias: bool) -> Option<FixedKey> {
        let m = shortcut.modifiers;
        let plain = m == Modifiers::NONE;
        match shortcut.key {
            Key::F10 if plain => Some(FixedKey::MenuBar),
            Key::F10 if m == Modifiers::SHIFT => Some(FixedKey::ContextMenu),
            Key::Menu if plain => Some(FixedKey::ContextMenu),
            Key::Tab if !m.ctrl && !m.alt => Some(FixedKey::PaneSwitch),
            Key::Equals if m == Modifiers::CTRL && zoom_alias => Some(FixedKey::ZoomAlias),
            _ => None,
        }
    }

    /// What the window does with the keys, as the reason a command cannot have them.
    pub(crate) fn reason(self) -> &'static str {
        match self {
            FixedKey::MenuBar => t("app.f10_gives_menu_bar"),
            FixedKey::ContextMenu => t("app.shift_f10_opens_context"),
            FixedKey::PaneSwitch => t("app.tab_moves_between_panes"),
            FixedKey::ZoomAlias => t("app.ctrl_zooms"),
        }
    }

    /// The keys as the user reads them ("Alt | F10").
    pub(crate) fn keys_label(self) -> String {
        let key = |modifiers, key| KeyboardShortcut::new(modifiers, key).label();
        match self {
            FixedKey::MenuBar => format!("{} | {}", t("cmd.alt"), key(Modifiers::NONE, Key::F10)),
            FixedKey::ContextMenu => format!("{} | {}", key(Modifiers::SHIFT, Key::F10), Key::Menu.label()),
            FixedKey::PaneSwitch => key(Modifiers::NONE, Key::Tab),
            FixedKey::ZoomAlias => key(Modifiers::CTRL, Key::Equals),
        }
    }
}
