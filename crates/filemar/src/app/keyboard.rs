//! Keyboard handling: command shortcuts from the registry, and Alt / F10 to show the menu bar (Explorer behavior:
//! pressing and releasing Alt alone toggles it; Alt used together with another key does not).

use super::{App, Shared};
use egui::{Event, Key};

#[derive(Default)]
pub(super) struct AltTracker {
    /// Alt is down and nothing else happened since it was pressed.
    alone: bool,
    was_down: bool,
}

impl App {
    pub(super) fn handle_keyboard(&mut self, ctx: &egui::Context, shared: &mut Shared) {
        if self.toggle_menu_bar_with_alt(ctx) {
            self.menu_bar_open = !self.menu_bar_open;
        }
        let typing = ctx.egui_wants_keyboard_input();
        let mut fired = Vec::new();
        let dual = self.second.is_some();
        ctx.input_mut(|i| {
            if i.events.is_empty() {
                return;
            }
            if let Some(cmd) = super::terminal::take_backtick(i) {
                fired.push(cmd);
            }
            if i.consume_key(egui::Modifiers::NONE, Key::F10) {
                self.menu_bar_open = !self.menu_bar_open;
                return;
            }
            if self.menu_bar_open && !typing && i.consume_key(egui::Modifiers::NONE, Key::Escape) {
                self.menu_bar_open = false;
                return;
            }
            // With the second list shown, F5 / F6 copy / move to the other list (commander style).
            if dual && !typing {
                if i.consume_key(egui::Modifiers::NONE, Key::F5) {
                    fired.push(crate::commands::Cmd::CopyToSecondList);
                }
                if i.consume_key(egui::Modifiers::NONE, Key::F6) {
                    fired.push(crate::commands::Cmd::MoveToSecondList);
                }
            }
            // Several shortcuts can arrive in one frame (fast typing, slow frames): run them all.
            'events: loop {
                for (shortcut, cmd) in &self.shortcuts {
                    // While a text field has focus, only shortcuts with Ctrl/Alt reach commands (typing stays typing).
                    let m = shortcut.modifiers;
                    let plain = !m.command && !m.ctrl && !m.alt;
                    if typing && (plain || (!m.shift && is_text_editing(shortcut.logical_key))) {
                        continue;
                    }
                    if i.consume_shortcut(shortcut) {
                        fired.push(*cmd);
                        continue 'events;
                    }
                }
                break;
            }
        });
        for cmd in fired {
            self.run_command(ctx, cmd, shared);
        }
    }

    /// True when Alt was pressed and released on its own.
    fn toggle_menu_bar_with_alt(&mut self, ctx: &egui::Context) -> bool {
        let (alt, other_input) = ctx.input(|i| {
            let other = i.events.iter().any(|e| matches!(e, Event::Key { .. } | Event::PointerButton { .. }))
                || i.modifiers.ctrl
                || i.modifiers.shift;
            (i.modifiers.alt, other)
        });
        let tracker = &mut self.alt;
        let mut toggle = false;
        if alt && !tracker.was_down {
            tracker.alone = !other_input;
        } else if alt && other_input {
            tracker.alone = false;
        } else if !alt && tracker.was_down {
            toggle = tracker.alone && !other_input;
            tracker.alone = false;
        }
        tracker.was_down = alt;
        toggle
    }
}

/// Keys a text field uses itself even with Ctrl (select all, copy, cut, paste, undo).
fn is_text_editing(key: Key) -> bool {
    matches!(key, Key::A | Key::C | Key::X | Key::V | Key::Z | Key::ArrowLeft | Key::ArrowRight)
}
