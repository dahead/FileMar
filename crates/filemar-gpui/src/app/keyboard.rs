//! Shortcuts: a key that no focused control took (list, text field, menu) bubbles up to the window, which looks it
//! up in the keymap (`commands::keymap`, the user's shortcuts) and runs the command.

use super::Root;
use crate::commands::key::KeyboardShortcut;
use crate::commands::keymap;
use gpui::{Context, KeyDownEvent, Window};

impl Root {
    pub(super) fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(cmd) = Self::backtick_command(e) {
            cx.stop_propagation();
            return self.run_command(cmd, window, cx);
        }
        if self.terminal_keeps_key(e, window, cx) {
            return;
        }
        let Some(shortcut) = KeyboardShortcut::from_keystroke(&e.keystroke) else { return };
        let Some(command) = keymap::command_for(shortcut) else { return };
        cx.stop_propagation();
        self.run_command(command.id, window, cx);
    }
}
