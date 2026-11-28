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
        if let Some(cmd) = Self::backtick_command(e, cx) {
            cx.stop_propagation();
            return self.run_command(cmd, window, cx);
        }
        if self.terminal_keeps_key(e, window, cx) {
            return;
        }
        self.alt_used();
        let ks = &e.keystroke;
        let m = ks.modifiers;
        let exact = |key: Key| Key::of(ks) == Some(key) && !m.control && !m.alt && !m.shift && !m.platform;
        // Exactly F10 gives the menu bar the keyboard (Shift+F10 opens the context menu).
        if exact(Key::F10) {
            cx.stop_propagation();
            self.toggle_bar_keyboard(window, cx);
            return;
        }
        if exact(Key::Escape) && self.menu_bar.open && !typing(window) {
            self.menu_bar.open = false;
            cx.stop_propagation();
            cx.notify();
            return;
        }
        // Ctrl+= zooms in as well (US layouts have "+" on Shift+=), while Zoom in keeps its default shortcut.
        let zoom_in = crate::commands::Cmd::Zoom(true);
        if Key::of(ks) == Some(Key::Equals)
            && m.control
            && !m.shift
            && !m.alt
            && keymap::shortcut(zoom_in, cx) == crate::commands::Command::get(zoom_in).default_shortcut
        {
            cx.stop_propagation();
            self.run_command(zoom_in, window, cx);
            return;
        }
        if self.context_menu_key(e, window, cx) {
            return;
        }
        // Tab / Shift+Tab move between the panes like F6; not while renaming (the shell keeps its Tab).
        if Key::of(ks) == Some(Key::Tab) && !m.control && !m.alt && !m.platform && !self.renaming(cx) {
            cx.stop_propagation();
            self.cycle_focus(!m.shift, window, cx);
            return;
        }
        let Some(shortcut) = KeyboardShortcut::from_keystroke(&e.keystroke) else { return };
        let text_input = typing(window) && field_key(shortcut, e.prefer_character_input);
        let command = keymap::command_for(shortcut, cx)
            .or_else(|| crate::commands::alias_command(shortcut, |cmd| self.command_enabled(cmd, cx), cx));
        let Some(command) = command else {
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

/// What the window does with `shortcut` before it looks at the keymap, so a command given these keys would never
/// run: the menu bar (F10), the context menu (Shift+F10), the panes (Tab, Shift+Tab) and, while Zoom in keeps its
/// default shortcut (`zoom_default`), Ctrl+= as a second Zoom in. `None`: free for commands. `key_down` above
/// checks the same keys in the same order.
pub fn fixed_use(shortcut: KeyboardShortcut, zoom_default: bool) -> Option<&'static str> {
    use filemar_core::i18n::t;
    let m = shortcut.modifiers;
    match shortcut.key {
        Key::F10 if !m.ctrl && !m.alt && !m.shift => Some(t("app.f10_gives_menu_bar")),
        Key::F10 if !m.ctrl && !m.alt => Some(t("app.shift_f10_opens_context")),
        Key::Tab if !m.ctrl && !m.alt => Some(t("app.tab_moves_between_panes")),
        Key::Equals if m.ctrl && !m.alt && !m.shift && zoom_default => Some(t("app.ctrl_zooms")),
        _ => None,
    }
}

/// While a text field has the keyboard: `shortcut` belongs to the field, not to a command. Plain keys (Space,
/// letters, Delete …) are text; the editing keys stay there with their modifiers – also undo and redo (Ctrl+Z,
/// Ctrl+Y, Ctrl+Shift+Z), so they never undo or redo a file operation while the user types; and a key that types
/// a character with its modifiers (`types_character`: AltGr, which arrives as Ctrl+Alt on Windows) is text.
pub(super) fn field_key(shortcut: KeyboardShortcut, types_character: bool) -> bool {
    let m = shortcut.modifiers;
    let plain = !m.ctrl && !m.alt && !shortcut.key.is_function_key();
    // Alt+Left / Right are not the field's: Back / Forward.
    let arrow = matches!(shortcut.key, Key::ArrowLeft | Key::ArrowRight) && !m.alt;
    let editing = !m.shift && (arrow || matches!(shortcut.key, Key::A | Key::C | Key::X | Key::V | Key::Z | Key::Y));
    let redo = shortcut.key == Key::Z && m.ctrl && m.shift && !m.alt;
    types_character || plain || editing || redo
}

/// A text field has the keyboard focus (its key context is on the focus path).
pub fn typing(window: &Window) -> bool {
    window.context_stack().iter().any(|c| c.contains("TextInput"))
}
