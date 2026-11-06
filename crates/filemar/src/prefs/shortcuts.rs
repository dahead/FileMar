//! Keyboard shortcuts page (also F1): every command by menu with its shortcut. Clicking a shortcut records a new
//! one (Esc cancels); a shortcut already in use shows which command has it and can take it over. Changed
//! shortcuts can be reset one by one or all at once.

use super::rows::{Rows, label_column};
use crate::app::Shared;
use crate::commands::{COMMANDS, Cmd, Command, Menu, keymap};
use crate::theme::metrics as m;
use egui::{Event, Key, KeyboardShortcut, Modifiers, RichText, Sense, Stroke, Ui, vec2};
use filemar_core::i18n::t;
use filemar_core::tf;

struct Conflict {
    cmd: Cmd,
    shortcut: KeyboardShortcut,
    other: Cmd,
}

#[derive(Default)]
pub struct Editor {
    recording: Option<Cmd>,
    conflict: Option<Conflict>,
    /// Why the last recorded keys were refused.
    refused: Option<(Cmd, &'static str)>,
}

impl Editor {
    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    pub fn ui(&mut self, r: &mut Rows, ui: &mut Ui, shared: &mut Shared) -> bool {
        let mut changed = self.capture(ui, shared);
        if !r.searching() {
            let intro = tf!(
                "Click a shortcut to change it, then press the new keys (Esc cancels). Every function is also in the menu bar (Alt) and in the command list ({}).",
                Command::get(Cmd::CommandPalette).shortcut_label().unwrap_or_default()
            );
            ui.label(RichText::new(intro).color(r.palette.text_secondary));
            // Always there (disabled without changes), so the rows below never move when it becomes useful.
            ui.add_space(4.0);
            let any = !shared.settings.shortcuts.is_empty();
            if ui.add_enabled(any, egui::Button::new(t("Reset all shortcuts"))).clicked() {
                shared.settings.shortcuts.clear();
                keymap::apply(&shared.settings.shortcuts);
                self.conflict = None;
                changed = true;
            }
        }
        for menu in Menu::ALL {
            r.section(ui, menu.label());
            for command in COMMANDS.iter().filter(|c| c.shown() && c.menu == menu) {
                changed |= self.row(r, ui, shared, command);
            }
        }
        other_keys(r, ui);
        changed
    }

    /// Takes the next key press while recording.
    fn capture(&mut self, ui: &mut Ui, shared: &mut Shared) -> bool {
        let Some(cmd) = self.recording else { return false };
        let pressed = ui.input_mut(|i| {
            let found = i.events.iter().find_map(|e| match e {
                Event::Key { key, pressed: true, repeat: false, modifiers, .. } => Some((*key, *modifiers)),
                _ => None,
            });
            if found.is_some() {
                i.events.retain(|e| !matches!(e, Event::Key { .. } | Event::Text(_)));
            }
            found
        });
        let Some((key, modifiers)) = pressed else { return false };
        self.recording = None;
        if key == Key::Escape && modifiers.is_none() {
            return false;
        }
        let mods = Modifiers {
            alt: modifiers.alt,
            shift: modifiers.shift,
            command: modifiers.command || modifiers.ctrl,
            ..Modifiers::NONE
        };
        let shortcut = KeyboardShortcut::new(mods, key);
        let plain = !mods.command && !mods.alt;
        if plain && is_typing_key(key) {
            self.refused = Some((cmd, t("Letters, digits and Shift alone are for typing: add Ctrl or Alt.")));
            return false;
        }
        match keymap::command_for(shortcut).filter(|c| c.id != cmd) {
            Some(other) => {
                self.conflict = Some(Conflict { cmd, shortcut, other: other.id });
                false
            }
            None => {
                assign(shared, cmd, Some(shortcut));
                true
            }
        }
    }

    fn row(&mut self, r: &mut Rows, ui: &mut Ui, shared: &mut Shared, command: &'static Command) -> bool {
        let current = keymap::shortcut(command.id);
        let current_label = current.map(keymap::label);
        let label = match command.submenu_text() {
            Some(sub) => format!("{sub} › {}", command.text()),
            None => command.text().to_owned(),
        };
        if !r.visible(ui, &[&label, command.label, current_label.as_deref().unwrap_or("")]) {
            return false;
        }
        let mut changed = false;
        let recording = self.recording == Some(command.id);
        let changed_from_default = current != command.default_shortcut;
        ui.horizontal(|ui| {
            label_column(ui, &label, m::SETTINGS_LABEL_WIDTH + 60.0, m::MENU_ITEM_HEIGHT);
            if keycap(ui, current_label.as_deref(), recording, r.palette).clicked() {
                self.recording = if recording { None } else { Some(command.id) };
                self.conflict = None;
                self.refused = None;
            }
            if current.is_some() {
                let remove = ui.add(egui::Button::new("✕").frame(false)).on_hover_text(t("Remove shortcut"));
                if remove.clicked() {
                    assign(shared, command.id, None);
                    changed = true;
                }
            }
            if changed_from_default {
                let tip = match command.default_shortcut {
                    Some(s) => tf!("Reset to {}", keymap::label(s)),
                    None => t("Reset (no shortcut)").to_owned(),
                };
                if ui.add(egui::Button::new("↺").frame(false)).on_hover_text(tip).clicked() {
                    shared.settings.shortcuts.remove(&keymap::id(command.id));
                    changed = true;
                }
            }
        });
        if let Some((cmd, why)) = self.refused
            && cmd == command.id
        {
            ui.label(RichText::new(why).small().color(ui.visuals().warn_fg_color));
        }
        if let Some(conflict) = self.conflict.as_ref().filter(|c| c.cmd == command.id) {
            let text = tf!(
                "{} is already used by “{}”.",
                keymap::label(conflict.shortcut),
                Command::get(conflict.other).text()
            );
            let (shortcut, other) = (conflict.shortcut, conflict.other);
            ui.horizontal(|ui| {
                ui.label(RichText::new(text).small().color(ui.visuals().warn_fg_color));
                if ui.small_button(t("Use it here instead")).clicked() {
                    assign(shared, other, None);
                    assign(shared, command.id, Some(shortcut));
                    self.conflict = None;
                    changed = true;
                }
                if ui.small_button(t("Cancel")).clicked() {
                    self.conflict = None;
                }
            });
        }
        changed
    }
}

/// Sets the shortcut of `cmd` (`None` = none); a value equal to the default removes the override.
fn assign(shared: &mut Shared, cmd: Cmd, shortcut: Option<KeyboardShortcut>) {
    let id = keymap::id(cmd);
    if shortcut == Command::get(cmd).default_shortcut {
        shared.settings.shortcuts.remove(&id);
    } else {
        shared.settings.shortcuts.insert(id, shortcut.map(keymap::format).unwrap_or_default());
    }
    // The keymap must know the change before the next key is recorded (conflict check).
    keymap::apply(&shared.settings.shortcuts);
}

/// Keys that type text when pressed without Ctrl/Alt (type-ahead in the list, text fields).
fn is_typing_key(key: Key) -> bool {
    let name = key.name();
    (name.len() == 1 && name.chars().all(|c| c.is_ascii_alphanumeric()))
        || matches!(key, Key::Num0 | Key::Num1 | Key::Num2 | Key::Num3 | Key::Num4)
        || matches!(key, Key::Num5 | Key::Num6 | Key::Num7 | Key::Num8 | Key::Num9)
}

/// The shortcut as a key cap; while recording it asks for the keys.
fn keycap(ui: &mut Ui, label: Option<&str>, recording: bool, p: &crate::theme::Palette) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(m::KEYCAP_WIDTH, m::MENU_ITEM_HEIGHT - 2.0), Sense::click());
    let visuals = ui.visuals();
    let state = if resp.is_pointer_button_down_on() {
        &visuals.widgets.active
    } else if resp.hovered() {
        &visuals.widgets.hovered
    } else {
        &visuals.widgets.inactive
    };
    let stroke = if recording { Stroke::new(1.5, p.accent) } else { state.bg_stroke };
    ui.painter().rect(rect, m::RADIUS_CONTROL, state.weak_bg_fill, stroke, egui::StrokeKind::Inside);
    let (text, color) = match (recording, label) {
        (true, _) => (t("Press keys …"), p.accent),
        (false, Some(l)) => (l, p.text),
        (false, None) => ("—", p.text_tertiary),
    };
    let font = egui::TextStyle::Body.resolve(ui.style());
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, font, color);
    if recording {
        ui.ctx().request_repaint();
    }
    resp.on_hover_text(t("Click and press the new keys"))
}

/// Keys that are not commands (fixed).
fn other_keys(r: &mut Rows, ui: &mut Ui) {
    r.section(ui, t("Other keys"));
    let rows: [(&str, &str); 6] = [
        ("Alt | F10", t("Show or hide the menu bar")),
        ("A … Z", t("Type a name: jumps to the matching item")),
        ("F5 | F6", t("Copy / move to the other list (while the second list is shown)")),
        (t("Middle click"), t("Close a tab or shell; open a folder in a new tab")),
        ("Esc", t("Close dialogs, menus and the search")),
        (t("Ctrl+C in a shell"), t("Copy the selection, without one: interrupt the program")),
    ];
    for (keys, text) in rows {
        if !r.visible(ui, &[keys, text]) {
            continue;
        }
        ui.horizontal(|ui| {
            label_column(ui, text, m::SETTINGS_LABEL_WIDTH + 60.0, m::MENU_ITEM_HEIGHT);
            ui.label(RichText::new(keys).strong());
        });
    }
}
