//! Shortcuts: a key that no focused control took (list, text field, menu) bubbles up to the window, which looks it
//! up in the keymap (`commands::keymap`, the user's shortcuts) and runs the command.

use super::Root;
use crate::commands::Cmd;
use crate::commands::key::{Key, KeyboardShortcut};
use crate::commands::keymap;
use gpui::{Context, KeyDownEvent, Window};

impl Root {
    pub(super) fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A modal dialog or the tab bar's overlays keep the keys to themselves: no shortcut, no menu bar.
        if self.is_modal() {
            return;
        }
        // Text selected in an operation's card: Ctrl+C copies it (a click anywhere else drops the selection).
        if crate::ops::Operations::get(cx).has_cards(&self.id)
            && crate::widgets::selectable::handle_key(&self.fops.selection, e, cx)
        {
            cx.stop_propagation();
            return;
        }
        if self.menu_bar_key(e, window, cx) {
            return;
        }
        if let Some(cmd) = Self::backtick_command(e) {
            cx.stop_propagation();
            return self.run_command(cmd, window, cx);
        }
        if self.terminal_keeps_key(e, window, cx) {
            return;
        }
        self.alt_used();
        let ks = &e.keystroke;
        let m = ks.modifiers;
        let exact = |key: &str| ks.key == key && !m.control && !m.alt && !m.shift && !m.platform;
        // Exactly F10 gives the menu bar the keyboard (Shift+F10 opens the context menu).
        if exact("f10") {
            cx.stop_propagation();
            self.toggle_bar_keyboard(window, cx);
            return;
        }
        if exact("escape") && self.menu_bar.open && !typing(window) {
            self.menu_bar.open = false;
            cx.stop_propagation();
            cx.notify();
            return;
        }
        // Ctrl+= zooms in as well (US layouts have "+" on Shift+=), while Zoom in keeps its default shortcut.
        let zoom_in = crate::commands::Cmd::Zoom(true);
        if ks.key == "="
            && m.control
            && !m.shift
            && !m.alt
            && keymap::shortcut(zoom_in) == crate::commands::Command::get(zoom_in).default_shortcut
        {
            cx.stop_propagation();
            self.run_command(zoom_in, window, cx);
            return;
        }
        if self.context_menu_key(e, window, cx) {
            return;
        }
        // Tab / Shift+Tab move between the panes like F6 (FileMan); not while renaming (the shell keeps its Tab).
        if ks.key == "tab" && !m.control && !m.alt && !m.platform && !self.renaming(cx) {
            cx.stop_propagation();
            self.cycle_focus(!m.shift, window, cx);
            return;
        }
        let Some(shortcut) = KeyboardShortcut::from_keystroke(&e.keystroke) else { return };
        let text_input = typing(window) && field_key(shortcut, e.prefer_character_input);
        // With the second list shown, its commands take their keys (F5 / F6 copy / move to the other list,
        // commander style) – unless a text field has the keyboard.
        let second = self.second.is_some() && !typing(window);
        let command = keymap::command_in(shortcut, second).or_else(|| crate::commands::alias_command(shortcut));
        let Some(command) = command else {
            // Plugin commands come after the built-in ones.
            if let Some(key) = Self::plugin_shortcut(shortcut, cx).filter(|_| !text_input) {
                cx.stop_propagation();
                self.run_plugin_command(&key, None, cx);
            }
            return;
        };
        // F6 leaves a text field as well (focus cycle).
        let pane = matches!(command.id, Cmd::FocusNextPane | Cmd::FocusPreviousPane);
        if text_input && !pane {
            return;
        }
        // A plugin's surface has the keyboard: commands on the list's items would act on a list the user does not
        // look at.
        if in_surface(window) && crate::commands::scope::about_items(command.id) {
            return;
        }
        cx.stop_propagation();
        self.run_command(command.id, window, cx);
    }
}

/// What the window does with `shortcut` before it looks at the keymap, so a command given these keys would never
/// run: the menu bar (F10), the context menu (Shift+F10), the panes (Tab, Shift+Tab) and, while Zoom in keeps its
/// default shortcut (`zoom_default`), Ctrl+= as a second Zoom in. `None`: free for commands. `key_down` above
/// checks the same keys in the same order.
pub fn fixed_use(shortcut: KeyboardShortcut, zoom_default: bool) -> Option<&'static str> {
    use filemar_core::i18n::t;
    let m = shortcut.modifiers;
    match shortcut.key {
        Key::F10 if !m.ctrl && !m.alt && !m.shift => Some(t("F10 gives the menu bar the keyboard.")),
        Key::F10 if !m.ctrl && !m.alt => Some(t("Shift+F10 opens the context menu.")),
        Key::Tab if !m.ctrl && !m.alt => Some(t("Tab moves between the panes.")),
        Key::Equals if m.ctrl && !m.alt && !m.shift && zoom_default => Some(t("Ctrl+= zooms in.")),
        _ => None,
    }
}

/// While a text field has the keyboard: `shortcut` belongs to the field, not to a command. Plain keys (Space,
/// letters, Delete …) are text; the editing keys stay there with their modifiers – also undo and redo (Ctrl+Z,
/// Ctrl+Y, Ctrl+Shift+Z), so they never undo or redo a file operation while the user types; and a key that types
/// a character with its modifiers (`types_character`: AltGr, which arrives as Ctrl+Alt on Windows) is text.
fn field_key(shortcut: KeyboardShortcut, types_character: bool) -> bool {
    let m = shortcut.modifiers;
    let plain = !m.ctrl && !m.alt && !shortcut.key.is_function_key();
    // Alt+Left / Right are not the field's: Back / Forward.
    let arrow = matches!(shortcut.key, Key::ArrowLeft | Key::ArrowRight) && !m.alt;
    let editing = !m.shift && (arrow || matches!(shortcut.key, Key::A | Key::C | Key::X | Key::V | Key::Z | Key::Y));
    let redo = shortcut.key == Key::Z && m.ctrl && m.shift && !m.alt;
    types_character || plain || editing || redo
}

/// A plugin's surface has the keyboard focus (API 0.9).
fn in_surface(window: &Window) -> bool {
    window.context_stack().iter().any(|c| c.contains("Surface"))
}

/// A text field has the keyboard focus (its key context is on the focus path).
pub fn typing(window: &Window) -> bool {
    window.context_stack().iter().any(|c| c.contains("TextInput"))
}

#[cfg(test)]
mod tests {
    use super::{field_key, fixed_use};
    use crate::commands::key::{Key, KeyboardShortcut, Modifiers};

    #[test]
    fn fixed_keys_are_known() {
        let key = |m, k| KeyboardShortcut::new(m, k);
        let ctrl = Modifiers::CTRL;
        assert!(fixed_use(key(Modifiers::NONE, Key::F10), false).is_some());
        assert!(fixed_use(key(Modifiers::SHIFT, Key::F10), false).is_some());
        assert!(fixed_use(key(Modifiers::NONE, Key::Tab), false).is_some());
        assert!(fixed_use(key(Modifiers::SHIFT, Key::Tab), false).is_some());
        // Ctrl+= is Zoom in's second key only while Zoom in keeps its default.
        assert!(fixed_use(key(ctrl, Key::Equals), true).is_some());
        assert!(fixed_use(key(ctrl, Key::Equals), false).is_none());
        // Free for commands.
        assert!(fixed_use(key(ctrl, Key::Tab), true).is_none());
        assert!(fixed_use(key(ctrl, Key::F10), true).is_none());
        assert!(fixed_use(key(Modifiers::NONE, Key::F5), true).is_none());
    }

    const CTRL_SHIFT: Modifiers = Modifiers { ctrl: true, alt: false, shift: true };
    const CTRL_ALT: Modifiers = Modifiers { ctrl: true, alt: true, shift: false };

    #[test]
    fn a_text_field_keeps_its_keys() {
        let key = |m, k| KeyboardShortcut::new(m, k);
        // Typing and editing.
        assert!(field_key(key(Modifiers::NONE, Key::A), false));
        assert!(field_key(key(Modifiers::SHIFT, Key::A), false));
        assert!(field_key(key(Modifiers::CTRL, Key::V), false));
        // Undo and both spellings of redo: never a file operation's undo / redo.
        assert!(field_key(key(Modifiers::CTRL, Key::Z), false));
        assert!(field_key(key(Modifiers::CTRL, Key::Y), false));
        assert!(field_key(key(CTRL_SHIFT, Key::Z), false));
        // AltGr+Q types "@" on a German layout: text, whatever is assigned to Ctrl+Alt+Q.
        assert!(field_key(key(CTRL_ALT, Key::Q), true));
        // Commands still work from a field.
        assert!(!field_key(key(CTRL_ALT, Key::Q), false));
        assert!(!field_key(key(Modifiers::CTRL, Key::T), false));
        assert!(!field_key(key(CTRL_SHIFT, Key::T), false));
        assert!(!field_key(key(Modifiers::NONE, Key::F5), false));
        // Ctrl+Left is a word move in the field, Alt+Left is Back.
        assert!(field_key(key(Modifiers::CTRL, Key::ArrowLeft), false));
        assert!(!field_key(key(Modifiers::ALT, Key::ArrowLeft), false));
        assert!(!field_key(key(Modifiers::ALT, Key::ArrowRight), false));
    }
}
