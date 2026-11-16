//! Keyboard shortcuts page (also F1): every command by menu with its shortcut. Clicking a shortcut records a new
//! one (Esc cancels); a shortcut already in use shows which command has it and can take it over. Changed
//! shortcuts can be reset one by one or all at once.

use super::SettingsDialog;
use super::rows::{Rows, update_settings};
use crate::commands::key::{Key, KeyboardShortcut};
use crate::commands::{COMMANDS, Cmd, Command, Menu, keymap};
use crate::theme::{Palette, metrics as m, mix};
use crate::widgets::controls::{label_column, small_button, warn_color};
use crate::widgets::{Tooltip, button};
use filemar_core::i18n::t;
use filemar_core::settings::Settings;
use filemar_core::tf;
use gpui::{
    App, Context, FontWeight, InteractiveElement as _, Keystroke, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

#[derive(Clone, Copy)]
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
    refused: Option<(Cmd, String)>,
}

impl Editor {
    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    /// Starts recording a new shortcut for `cmd`, like a click on its key cap (self-test).
    pub fn bench_record(&mut self, cmd: Cmd) {
        self.recording = Some(cmd);
    }

    /// Why the last recorded keys were refused (self-test).
    pub fn bench_refused(&self) -> Option<String> {
        self.refused.as_ref().map(|(_, why)| why.clone())
    }
}

/// Takes a key press while recording; returns true when it ended the recording.
pub fn capture(editor: &mut Editor, ks: &Keystroke, cx: &mut App) -> bool {
    let Some(cmd) = editor.recording else { return false };
    if ks.key == "escape" && !ks.modifiers.modified() {
        editor.recording = None;
        return true;
    }
    // Keys commands never use (and the platform key) keep the recorder waiting.
    let Some(shortcut) = KeyboardShortcut::from_keystroke(ks) else { return false };
    editor.recording = None;
    let mods = shortcut.modifiers;
    if !mods.ctrl && !mods.alt && is_typing_key(shortcut.key) {
        editor.refused = Some((cmd, t("prefs.letters_digits_shift_alone").into()));
        return true;
    }
    // Keys the window handles before the keymap would never run the command.
    let zoom_in = Cmd::Zoom(true);
    let zoom_default = keymap::shortcut(zoom_in) == Command::get(zoom_in).default_shortcut;
    if let Some(why) = crate::app::fixed_use(shortcut, zoom_default && cmd != zoom_in) {
        editor.refused = Some((cmd, tf!("prefs.filemar_keeps_itself", keymap::label(shortcut), why)));
        return true;
    }
    match keymap::rival(cmd, shortcut) {
        Some(other) => editor.conflict = Some(Conflict { cmd, shortcut, other: other.id }),
        None => assign(cx, cmd, Some(shortcut)),
    }
    true
}

/// Sets the shortcut of `cmd` (`None` = none); a value equal to the default removes the override. Saving applies
/// the keymap, so the next recording already checks against the change.
fn assign(cx: &mut App, cmd: Cmd, shortcut: Option<KeyboardShortcut>) {
    let id = keymap::id(cmd);
    update_settings(cx, |s| {
        if shortcut == Command::get(cmd).default_shortcut {
            s.shortcuts.remove(&id);
        } else {
            s.shortcuts.insert(id, shortcut.map(keymap::format).unwrap_or_default());
        }
    });
}

/// Puts `cmd` back to its default shortcut. When another command uses that shortcut now, it is a conflict, as when
/// recording it: the user takes it over or keeps it, never two commands on one shortcut.
fn reset(editor: &mut Editor, cx: &mut App, cmd: Cmd) {
    editor.refused = None;
    editor.conflict = None;
    let default = Command::get(cmd).default_shortcut;
    match default.and_then(|shortcut| keymap::rival(cmd, shortcut).map(|other| (shortcut, other.id))) {
        Some((shortcut, other)) => editor.conflict = Some(Conflict { cmd, shortcut, other }),
        None => assign(cx, cmd, default),
    }
}

/// Keys that type text when pressed without Ctrl/Alt (type-ahead in the list, text fields).
fn is_typing_key(key: Key) -> bool {
    let name = key.name();
    name.len() == 1 && name.chars().all(|c| c.is_ascii_alphanumeric())
}

pub fn rows(
    d: &mut SettingsDialog,
    r: &mut Rows,
    s: &Settings,
    _window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    let p = r.p;
    if !r.searching() {
        let intro = tf!(
            "prefs.click_shortcut_change_then",
            Command::get(Cmd::CommandPalette).shortcut_label().unwrap_or_default()
        );
        r.add(div().text_color(p.text_secondary).child(intro));
        // Always there (disabled without changes), so the rows below never move when it becomes useful.
        let reset = button("reset-all", t("prefs.reset_all_shortcuts"), p);
        let reset = if s.shortcuts.is_empty() {
            crate::widgets::controls::disabled_button("reset-all", t("prefs.reset_all_shortcuts"), p)
        } else {
            reset.on_click(cx.listener(|this, _, _, cx| {
                this.shortcuts.conflict = None;
                update_settings(cx, |s| s.shortcuts.clear());
            }))
        };
        r.add(div().flex().pt(px(m::SETTINGS_SPACE_S)).child(reset));
    }
    for menu in Menu::ALL {
        r.section(menu.label());
        for command in COMMANDS.iter().filter(|c| c.shown() && c.menu == menu) {
            row(d, r, command, p, cx);
        }
    }
    other_keys(r);
}

fn row(
    d: &mut SettingsDialog,
    r: &mut Rows,
    command: &'static Command,
    p: &'static Palette,
    cx: &mut Context<SettingsDialog>,
) {
    let current = keymap::shortcut(command.id);
    let current_label = current.map(keymap::label);
    let label = match command.submenu_text() {
        Some(sub) => format!("{sub} › {}", command.text()),
        None => command.text().to_owned(),
    };
    if !r.visible(&[&label, command.label, current_label.as_deref().unwrap_or("")]) {
        return;
    }
    let editor = &d.shortcuts;
    let cmd = command.id;
    let recording = editor.recording == Some(cmd);
    let key = keymap::id(cmd);
    let mut line = div()
        .flex()
        .items_center()
        .gap(px(m::SETTINGS_SPACE_S))
        .child(label_column(label, m::SETTINGS_LABEL_WIDTH + 60.0))
        .child(keycap(&key, current_label.as_deref(), recording, p).on_click(cx.listener(
            move |this, _, window, cx| {
                let editor = &mut this.shortcuts;
                editor.recording = if recording { None } else { Some(cmd) };
                editor.conflict = None;
                editor.refused = None;
                window.focus(&this.focus, cx);
                cx.notify();
            },
        )));
    if current.is_some() {
        line = line.child(
            small_button(SharedString::from(format!("remove-{key}")), "✕", true, p)
                .tooltip(Tooltip::text(t("prefs.remove_shortcut")))
                .on_click(move |_, _, cx| assign(cx, cmd, None)),
        );
    }
    if current != command.default_shortcut {
        let tip = match command.default_shortcut {
            Some(s) => tf!("prefs.reset_to", keymap::label(s)),
            None => t("prefs.reset_no_shortcut").to_owned(),
        };
        line = line.child(
            small_button(SharedString::from(format!("reset-{key}")), "↺", true, p)
                .tooltip(Tooltip::text(tip))
                .on_click(cx.listener(move |this, _, _, cx| {
                    reset(&mut this.shortcuts, cx, cmd);
                    cx.notify();
                })),
        );
    }
    r.add(line);
    if let Some((refused, why)) = &editor.refused
        && *refused == cmd
    {
        r.add(div().text_size(px(m::FONT_SMALL)).text_color(warn_color(p)).child(why.clone()));
    }
    if let Some(conflict) = editor.conflict.filter(|c| c.cmd == cmd) {
        let text = tf!("prefs.already_used", keymap::label(conflict.shortcut), Command::get(conflict.other).text());
        r.add(
            div()
                .flex()
                .items_center()
                .gap(px(m::SETTINGS_SPACE_M))
                .child(div().text_size(px(m::FONT_SMALL)).text_color(warn_color(p)).child(text))
                .child(small_button("take-over", t("prefs.use_here_instead"), true, p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        assign(cx, conflict.other, None);
                        assign(cx, conflict.cmd, Some(conflict.shortcut));
                        this.shortcuts.conflict = None;
                        cx.notify();
                    },
                )))
                .child(small_button("keep", t("common.cancel"), true, p).on_click(cx.listener(|this, _, _, cx| {
                    this.shortcuts.conflict = None;
                    cx.notify();
                }))),
        );
    }
}

/// The shortcut as a key cap (a Tab stop: Enter or Space starts recording); while recording it asks for the keys.
fn keycap(key: &str, label: Option<&str>, recording: bool, p: &Palette) -> crate::widgets::Control {
    let (text, color) = match (recording, label) {
        (true, _) => (t("prefs.press_keys").to_owned(), p.accent),
        (false, Some(l)) => (l.to_owned(), p.text),
        (false, None) => ("—".to_owned(), p.text_tertiary),
    };
    let id = gpui::ElementId::from(SharedString::from(format!("keycap-{key}")));
    let cap = div()
        .id(id.clone())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .w(px(m::KEYCAP_WIDTH))
        .h(px(m::MENU_ITEM_HEIGHT - 2.0))
        .rounded(px(m::RADIUS_CONTROL as f32))
        .bg(mix(p.layer, p.text, 0.04))
        .border_1()
        .border_color(mix(p.divider, p.text, 0.12))
        .when(recording, |d| d.border_color(p.accent).border_2())
        .hover(|s| s.bg(mix(p.layer, p.text, 0.08)))
        .text_color(color)
        .child(text)
        .tooltip(Tooltip::text(t("prefs.click_press_new_keys")));
    crate::widgets::focus::control(id, cap, crate::widgets::Kind::Button, p)
}

/// Keys that are not commands (fixed).
fn other_keys(r: &mut Rows) {
    r.section(t("prefs.other_keys"));
    let rows: [(&str, &str); 7] = [
        ("Alt | F10", t("prefs.use_menu_bar_keyboard")),
        ("Shift+F10", t("prefs.open_context_menu")),
        ("Tab", t("prefs.move_between_panes_dialogs")),
        ("A … Z", t("prefs.type_name_jumps_matching")),
        (t("prefs.middle_click"), t("prefs.close_tab_shell_open")),
        ("Esc", t("prefs.close_dialogs_menus_search")),
        (t("prefs.ctrl_c_shell"), t("prefs.copy_selection_without_one")),
    ];
    for (keys, text) in rows {
        if r.visible(&[keys, text]) {
            r.add(
                div()
                    .flex()
                    .items_center()
                    .h(px(m::MENU_ITEM_HEIGHT))
                    .child(label_column(text, m::SETTINGS_LABEL_WIDTH + 60.0))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(keys)),
            );
        }
    }
}
