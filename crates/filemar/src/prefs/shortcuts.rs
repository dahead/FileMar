//! Keyboard shortcuts page (also F1): every command by menu with its shortcut. Clicking a shortcut records a new
//! one (Esc cancels); a shortcut already in use shows which command has it and can take it over. Changed
//! shortcuts can be reset one by one or all at once.

use super::dialog::SettingsDialog;
use super::parts::shortcuts::{Refusal, Refused, assign};
use super::rows::Rows;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{COMMANDS, Cmd, Command, FixedKey, Menu, keymap};
use crate::widgets::controls::{label_column, small_button};
use crate::widgets::{Tooltip, button};
use filemar_core::keys::{Key, Modifiers};
use filemar_core::settings::Settings;
use filemar_core::shortcuts::CommandId;
use filemar_i18n::t;
use filemar_i18n::tf;
use filemar_platform::MenuBarPlace;
use filemar_ui_base::keys::keyboard;
use filemar_ui_base::theme::Tone;
use filemar_ui_base::theme::{Palette, metrics as m, mix};
use gpui::{
    Context, FontWeight, InteractiveElement as _, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, Window, div, prelude::FluentBuilder as _, px,
};

pub(crate) fn rows(
    d: &mut SettingsDialog,
    r: &mut Rows,
    s: &Settings,
    _window: &mut Window,
    cx: &mut Context<SettingsDialog>,
) {
    let p = r.p();
    if !r.searching() {
        let intro = tf!(
            "prefs.click_shortcut_change_then",
            crate::commands::keymap::shortcut_label(Cmd::CommandPalette, cx).unwrap_or_default()
        );
        r.add(div().text_color(p.text_secondary).child(intro));
        // Always there (disabled without changes), so the rows below never move when it becomes useful.
        let reset = button("reset-all", t("prefs.reset_all_shortcuts"), p);
        let reset = if s.shortcuts.is_empty() {
            crate::widgets::controls::disabled_button("reset-all", t("prefs.reset_all_shortcuts"), p)
        } else {
            reset.on_click(cx.listener(|this, _, _, cx| {
                this.parts_mut().shortcuts.clear_conflict();
                SettingsStore::update(cx, |s| s.shortcuts.clear());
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
    let current = keymap::shortcut(command.id, cx);
    let current_label = current.map(|shortcut| shortcut.label(keyboard()));
    let label = match command.submenu_text() {
        Some(sub) => format!("{sub} › {}", command.text()),
        None => command.text().to_owned(),
    };
    if !r.visible(&[&label, command.label, current_label.as_deref().unwrap_or("")]) {
        return;
    }
    let cmd = command.id;
    // The settings key names the row's controls; every command of the table has one.
    let Some(key) = cmd.command_id() else { return };
    let editor = &d.parts().shortcuts;
    let recording = editor.records(cmd);
    let mut line = div()
        .flex()
        .items_center()
        .gap(px(m::SETTINGS_SPACE_S))
        .child(label_column(label, m::SETTINGS_LABEL_WIDTH + 60.0))
        .child(keycap(&key, current_label.as_deref(), recording, p).on_click(cx.listener(
            move |this, _, window, cx| {
                this.parts_mut().shortcuts.record(if recording { None } else { Some(cmd) });
                window.focus(this.focus(), cx);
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
            Some(s) => tf!("prefs.reset_to", s.label(keyboard())),
            None => t("prefs.reset_no_shortcut").to_owned(),
        };
        line = line.child(
            small_button(SharedString::from(format!("reset-{key}")), "↺", true, p)
                .tooltip(Tooltip::text(tip))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.parts_mut().shortcuts.reset(cmd, cx);
                    cx.notify();
                })),
        );
    }
    r.add(line);
    if let Some(refused) = editor.refused_for(cmd) {
        r.add(div().text_size(px(m::FONT_SMALL)).text_color(Tone::Warning.color(p)).child(refusal_text(refused)));
    }
    if let Some(conflict) = editor.conflict_of(cmd) {
        let text = tf!("prefs.already_used", conflict.shortcut.label(keyboard()), Command::get(conflict.other).text());
        r.add(
            div()
                .flex()
                .items_center()
                .gap(px(m::SETTINGS_SPACE_M))
                .child(div().text_size(px(m::FONT_SMALL)).text_color(Tone::Warning.color(p)).child(text))
                .child(small_button("take-over", t("prefs.use_here_instead"), true, p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        this.parts_mut().shortcuts.take_over(conflict, cx);
                        cx.notify();
                    },
                )))
                .child(small_button("keep", t("common.cancel"), true, p).on_click(cx.listener(|this, _, _, cx| {
                    this.parts_mut().shortcuts.clear_conflict();
                    cx.notify();
                }))),
        );
    }
}

/// The shortcut as a key cap (a Tab stop: Enter or Space starts recording); while recording it asks for the keys.
fn keycap(key: &CommandId, label: Option<&str>, recording: bool, p: &Palette) -> crate::widgets::Control {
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

/// Why the recorded keys were refused, in words.
fn refusal_text(refused: Refused) -> String {
    match refused.why {
        Refusal::TypingKey => {
            let keyboard = keyboard();
            // The modifiers that make a shortcut of a letter; Option types characters on a Mac.
            let other = if keyboard.alt_types() { Modifiers::CTRL } else { Modifiers::ALT };
            tf!("prefs.letters_digits_shift_alone", keyboard.command().label(keyboard), other.label(keyboard))
        }
        Refusal::Fixed(fixed) => tf!("prefs.filemar_keeps_itself", refused.shortcut.label(keyboard()), fixed.reason()),
    }
}

/// Keys that are not commands (fixed).
fn other_keys(r: &mut Rows) {
    r.section(t("prefs.other_keys"));
    let mut rows: Vec<(String, &str)> = Vec::new();
    if filemar_platform::current().capabilities().menu_bar == MenuBarPlace::Window {
        rows.push((FixedKey::MenuBar.keys_label(), t("prefs.use_menu_bar_keyboard")));
    }
    rows.extend([
        (FixedKey::ContextMenu.keys_label(), t("prefs.open_context_menu")),
        (FixedKey::PaneSwitch.keys_label(), t("prefs.move_between_panes_dialogs")),
        (format!("{} … {}", Key::A.label(), Key::Z.label()), t("prefs.type_name_jumps_matching")),
        (t("prefs.middle_click").to_owned(), t("prefs.close_tab_shell_open")),
        (Key::Escape.label().to_owned(), t("prefs.close_dialogs_menus_search")),
    ]);
    if keyboard().copy_interrupts() {
        rows.push((t("prefs.ctrl_c_shell").to_owned(), t("prefs.copy_selection_without_one")));
    }
    for (keys, text) in rows {
        if r.visible(&[&keys, text]) {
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
