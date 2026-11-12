//! Shortcuts: a key that no focused control took (list, text field, menu) bubbles up to the window, which looks it
//! up in the keymap (`commands::keymap`, the user's shortcuts) and runs the command.

use super::Root;
use crate::commands::Cmd;
use crate::commands::key::{Key, KeyboardShortcut};
use crate::commands::keymap;
use gpui::{Context, KeyDownEvent, Window};

impl Root {
    pub(super) fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A modal dialog keeps the keys to itself.
        if self.has_dialog() {
            return;
        }
        // Text selected in the operations panel: Ctrl+C copies it (a click anywhere else drops the selection).
        if self.fops.panel_open && crate::widgets::selectable::handle_key(&self.fops.selection, e, cx) {
            cx.stop_propagation();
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
        // Exactly F10 toggles the menu bar (Shift+F10 opens the context menu).
        if exact("f10") {
            self.menu_bar.open = !self.menu_bar.open;
            cx.stop_propagation();
            cx.notify();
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
        // With the second list shown: F5 / F6 copy / move to the other list (commander style) – unless a text
        // field has the keyboard.
        if self.second.is_some() && !typing(window) && !m.control && !m.alt && !m.platform {
            let cmd = match ks.key.as_str() {
                "f5" if !m.shift => Some(crate::commands::Cmd::CopyToSecondList),
                "f6" if !m.shift => Some(crate::commands::Cmd::MoveToSecondList),
                _ => None,
            };
            if let Some(cmd) = cmd {
                cx.stop_propagation();
                self.run_command(cmd, window, cx);
                return;
            }
        }
        let Some(shortcut) = KeyboardShortcut::from_keystroke(&e.keystroke) else { return };
        let text_input = typing(window) && field_key(shortcut, e.prefer_character_input);
        let Some(command) = keymap::command_for(shortcut).or_else(|| crate::commands::alias_command(shortcut)) else {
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
        cx.stop_propagation();
        self.run_command(command.id, window, cx);
    }
}

/// While a text field has the keyboard: `shortcut` belongs to the field, not to a command. Plain keys (Space,
/// letters, Delete …) are text; the editing keys stay there with their modifiers – also undo and redo (Ctrl+Z,
/// Ctrl+Y, Ctrl+Shift+Z), so they never undo or redo a file operation while the user types; and a key that types
/// a character with its modifiers (`types_character`: AltGr, which arrives as Ctrl+Alt on Windows) is text.
fn field_key(shortcut: KeyboardShortcut, types_character: bool) -> bool {
    let m = shortcut.modifiers;
    let plain = !m.ctrl && !m.alt && !shortcut.key.is_function_key();
    let editing = !m.shift
        && matches!(
            shortcut.key,
            Key::A | Key::C | Key::X | Key::V | Key::Z | Key::Y | Key::ArrowLeft | Key::ArrowRight
        );
    let redo = shortcut.key == Key::Z && m.ctrl && m.shift && !m.alt;
    types_character || plain || editing || redo
}

/// A text field has the keyboard focus (its key context is on the focus path).
pub fn typing(window: &Window) -> bool {
    window.context_stack().iter().any(|c| c.contains("TextInput"))
}

#[cfg(test)]
mod tests {
    use super::field_key;
    use crate::commands::key::{Key, KeyboardShortcut, Modifiers};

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
    }
}
