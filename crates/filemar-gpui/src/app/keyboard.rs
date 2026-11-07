//! Shortcuts: a key that no focused control took (list, text field, menu) bubbles up to the window, which looks it
//! up in the keymap (`commands::keymap`, the user's shortcuts) and runs the command.

use super::Root;
use crate::commands::key::KeyboardShortcut;
use crate::commands::keymap;
use gpui::{Context, KeyDownEvent, Window};

impl Root {
    pub(super) fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A modal dialog keeps the keys to itself.
        if self.has_dialog() {
            return;
        }
        let Some(shortcut) = KeyboardShortcut::from_keystroke(&e.keystroke) else { return };
        let Some(command) = keymap::command_for(shortcut) else { return };
        cx.stop_propagation();
        self.run_command(command.id, window, cx);
    }
}
