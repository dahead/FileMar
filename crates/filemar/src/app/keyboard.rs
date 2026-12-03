//! Shortcuts: a key that no focused control took (list, text field, menu) bubbles up to the window, which looks it
//! up in the keymap (`commands::keymap`, the user's shortcuts) and runs the command.

use super::Root;
use super::menus;
use super::menus::Menus;
use super::part::{MenuRequest, WindowRequest};
use super::terminal_actions::Shells;
use crate::commands::Cmd;
use crate::commands::keymap;
use filemar_ui_base::keys::{Key, KeyboardShortcut};
use gpui::{App, Context, KeyDownEvent, Window};

impl Root {
    pub(super) fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A modal dialog or the tab bar's overlays keep the keys to themselves: no shortcut, no menu bar.
        if self.is_modal() {
            return;
        }
        // Text selected in an operation's card: Ctrl+C copies it (a click anywhere else drops the selection).
        if crate::ops::Operations::get(cx).tasks().cards(self.link.id()).next().is_some()
            && crate::widgets::selectable::handle_key(self.transfers.cards.selection(), e, cx)
        {
            cx.stop_propagation();
            return;
        }
        let focused = self.focus.is_focused(window);
        if self.with_part(menus::at, window, cx, |m, wcx| m.bar_key(e, focused, wcx)) {
            return;
        }
        if let Some(cmd) = super::terminal::backtick_command(e, cx) {
            cx.stop_propagation();
            return self.run_command(cmd, window, cx);
        }
        if Shells::terminal_keeps_key(&self.workspace.tabs, e, window, cx) {
            return;
        }
        self.with_part(menus::at, window, cx, |m, _| m.bar_mut().alt_used());
        let ks = &e.keystroke;
        let m = ks.modifiers;
        let exact = |key: Key| Key::of(ks) == Some(key) && !m.control && !m.alt && !m.shift && !m.platform;
        // Exactly F10 gives the menu bar the keyboard (Shift+F10 opens the context menu).
        if exact(Key::F10) {
            cx.stop_propagation();
            self.with_part(menus::at, window, cx, Menus::toggle_bar_keyboard);
            return;
        }
        if exact(Key::Escape) && !typing(window) && self.with_part(menus::at, window, cx, |m, _| m.bar_mut().hide()) {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        // Ctrl+= zooms in as well (US layouts have "+" on Shift+=), while Zoom in keeps its default shortcut.
        let zoom_in = crate::commands::Cmd::Zoom(filemar_core::zoom::ZoomStep::In);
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
        let ops_dialog = self.transfers.dialogs.is_open();
        if let Some(at) = super::context_menu::key_anchor(e, ops_dialog, self.win_read(), window, cx) {
            self.ask(WindowRequest::Menu(MenuRequest::List(at, super::context_menu::ItemMenu::Own)), window, cx);
            cx.stop_propagation();
            return;
        }
        // Tab / Shift+Tab move between the panes like F6; not while renaming (the shell keeps its Tab).
        if Key::of(ks) == Some(Key::Tab)
            && !m.control
            && !m.alt
            && !m.platform
            && !self.shown_lists().any(|l| l.read(cx).is_renaming())
        {
            cx.stop_propagation();
            self.cycle_focus(crate::widgets::focus::tab_step(m), window, cx);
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

/// The item command `e` runs on the navigation pane's row (`Some(None)`: the key is taken and does nothing; `None`:
/// not an item command's key); `renaming`: a row is being renamed.
pub(super) fn item_command_key(renaming: bool, e: &KeyDownEvent, cx: &App) -> Option<Option<Cmd>> {
    let shortcut = KeyboardShortcut::from_keystroke(&e.keystroke)?;
    // Text keys go on to the field's input handler (stopping them here would swallow the character).
    if renaming && field_key(shortcut, e.prefer_character_input) {
        return None;
    }
    let command = keymap::command_for(shortcut, cx)?;
    if !command.acts_on_items() {
        return None;
    }
    Some((!renaming || command.id == Cmd::Rename).then_some(command.id))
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
pub(super) fn typing(window: &Window) -> bool {
    window.context_stack().iter().any(|c| c.contains("TextInput"))
}
