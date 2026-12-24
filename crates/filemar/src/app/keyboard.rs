//! Shortcuts: a key that no focused control took (list, text field, menu) bubbles up to the window, which looks it
//! up in the keymap (`commands::keymap`, the user's shortcuts) and runs the command. An Esc no one took takes what
//! filemar cut or copied off the clipboard again.

use super::Root;
use super::file_ops::{self, Transfers};
use super::menus;
use super::menus::Menus;
use super::part::{MenuRequest, WindowRequest};
use super::terminal_actions::Shells;
use crate::commands::keymap;
use crate::commands::{Cmd, FixedKey};
use filemar_core::keys::{Key, KeyboardShortcut, Modifiers};
use filemar_core::zoom::{ZoomChange, ZoomStep};
use filemar_ui_base::keys::{Pressed, keyboard};
use gpui::{App, Context, KeyDownEvent, Window};

impl Root {
    pub(super) fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // A modal dialog or the tab bar's overlays keep the keys to themselves: no shortcut, no menu bar. A Tab
        // that nothing inside them took (nothing has the keyboard) moves into the topmost one.
        if self.is_modal() {
            if let Some(trap) = self.modal_trap().cloned()
                && crate::widgets::focus::tab_into(&trap, e, window, cx)
            {
                cx.stop_propagation();
            }
            return;
        }
        // Text selected in an operation's card: Ctrl+C copies it (a click anywhere else drops the selection).
        if crate::ops::Operations::get(cx).tasks().cards(&self.id).next().is_some()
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
        let Some(shortcut) = KeyboardShortcut::of(&e.keystroke) else { return };
        if shortcut == KeyboardShortcut::new(Modifiers::NONE, Key::Escape)
            && !typing(window)
            && self.with_part(menus::at, window, cx, |m, _| m.bar_mut().hide())
        {
            cx.stop_propagation();
            cx.notify();
            return;
        }
        // The preview pane has no items: Esc gives the keyboard back to the list, and the keys of commands on the
        // picked items do nothing there (they would act on the list's selection out of the user's sight).
        let in_preview = self.panes.preview().pane_focused(window, cx);
        if in_preview && shortcut == KeyboardShortcut::new(Modifiers::NONE, Key::Escape) {
            cx.stop_propagation();
            self.focus_list(window, cx);
            cx.notify();
            return;
        }
        let zoom_in = Cmd::Zoom(ZoomChange::Step(ZoomStep::In));
        match FixedKey::of(shortcut, keymap::keeps_default(zoom_in, cx)) {
            Some(FixedKey::MenuBar) => {
                cx.stop_propagation();
                self.with_part(menus::at, window, cx, Menus::toggle_bar_keyboard);
                return;
            }
            Some(FixedKey::ZoomAlias) => {
                cx.stop_propagation();
                self.run_command(zoom_in, window, cx);
                return;
            }
            Some(FixedKey::ContextMenu) => {
                let ops_dialog = self.transfers.dialogs.is_open();
                if let Some(at) = super::context_menu::key_anchor(ops_dialog, self.win_read(), window, cx) {
                    let menu = MenuRequest::List(at, super::context_menu::ItemMenu::Own);
                    self.ask(WindowRequest::Menu(menu), window, cx);
                    cx.stop_propagation();
                    return;
                }
            }
            // Not while renaming (the shell keeps its Tab).
            Some(FixedKey::PaneSwitch) if !self.shown_lists().any(|l| l.read(cx).is_renaming()) => {
                cx.stop_propagation();
                self.cycle_focus(crate::widgets::focus::tab_step(e.keystroke.modifiers), window, cx);
                return;
            }
            Some(FixedKey::PaneSwitch) | None => {}
        }
        let text_input = typing(window) && field_key(shortcut, e.prefer_character_input);
        let command = keymap::command_for(shortcut, cx)
            .or_else(|| crate::commands::alias_command(shortcut, |cmd| self.command_enabled(cmd, cx), cx));
        let Some(command) = command else {
            // Esc that nothing else took: what filemar cut or copied leaves the clipboard again.
            if shortcut == KeyboardShortcut::new(Modifiers::NONE, Key::Escape)
                && !text_input
                && !self.transfers.dialogs.is_open()
                && self.with_part(file_ops::at, window, cx, Transfers::cancel_clipboard)
            {
                cx.stop_propagation();
            }
            return;
        };
        // F6 leaves a text field as well (focus cycle).
        let pane = matches!(command.id, Cmd::FocusNextPane | Cmd::FocusPreviousPane);
        if text_input && !pane {
            return;
        }
        if in_preview && command.acts_on_items() {
            cx.stop_propagation();
            return;
        }
        cx.stop_propagation();
        self.run_command(command.id, window, cx);
    }
}

/// The item command `e` runs on the navigation pane's row (`Some(None)`: the key is taken and does nothing; `None`:
/// not an item command's key); `renaming`: a row is being renamed.
pub(super) fn item_command_key(renaming: bool, e: &KeyDownEvent, cx: &App) -> Option<Option<Cmd>> {
    let shortcut = KeyboardShortcut::of(&e.keystroke)?;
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
/// a character with its modifiers (`types_character`: AltGr, which arrives as Ctrl+Alt on Windows) is text. On a Mac,
/// Option types characters and moves by words, so its keys are the field's as well.
pub(super) fn field_key(shortcut: KeyboardShortcut, types_character: bool) -> bool {
    let m = shortcut.modifiers;
    let plain = keyboard().types_with(m) && !shortcut.key.is_function_key();
    // Deleting back to a word's or the line's start, never the picked items.
    let erases = shortcut.key == Key::Backspace;
    // Alt+Left / Right are not the field's: Back / Forward.
    let arrow = matches!(shortcut.key, Key::ArrowLeft | Key::ArrowRight) && !m.alt;
    let editing = !m.shift && (arrow || matches!(shortcut.key, Key::A | Key::C | Key::X | Key::V | Key::Z | Key::Y));
    let redo = shortcut.key == Key::Z && m == keyboard().command().plus(Modifiers::SHIFT);
    types_character || plain || erases || editing || redo
}

/// A text field has the keyboard focus (its key context is on the focus path).
pub(super) fn typing(window: &Window) -> bool {
    crate::widgets::KeyContext::TextInput.is_active(window)
}
