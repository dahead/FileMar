//! Shortcuts: a key that no focused control took (list, text field, menu) bubbles up to the window, which looks it
//! up in the keymap (`commands::keymap`, the user's shortcuts) and runs the command.

use super::Root;
use crate::commands::key::KeyboardShortcut;
use crate::commands::keymap;
use gpui::{Context, KeyDownEvent, Window};

impl Root {
    pub(super) fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(shortcut) = KeyboardShortcut::from_keystroke(&e.keystroke) else { return };
        // While typing into a text field, plain keys (Space, letters, Delete …) are text, not commands.
        let m = shortcut.modifiers;
        let function_key = shortcut.logical_key.name().starts_with('F') && shortcut.logical_key.name().len() > 1;
        if !m.command && !m.alt && !function_key && typing(window) {
            return;
        }
        let Some(command) = keymap::command_for(shortcut) else { return };
        cx.stop_propagation();
        self.run_command(command.id, window, cx);
    }
}

/// A text field has the keyboard focus (its key context is on the focus path).
pub fn typing(window: &Window) -> bool {
    window.context_stack().iter().any(|c| c.contains("TextInput"))
}
