//! Keyboard shortcuts page (also F1): every command by menu with its shortcut, then the commands of the running
//! plugins. Clicking a shortcut records a new one (Esc cancels); a shortcut already in use shows which command has
//! it and can take it over. Changed shortcuts can be reset one by one or all at once.

use super::SettingsDialog;
use super::rows::{Rows, update_settings};
use crate::commands::key::{Key, KeyboardShortcut};
use crate::commands::{COMMANDS, Cmd, Command, Menu, keymap};
use crate::shared::Shared;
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

/// A command whose shortcut can be set: built in, or of a plugin (filemar's id `plugin.<plugin>.<command>`).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Target {
    Cmd(Cmd),
    Plugin(String),
}

impl Target {
    /// The id in the settings' `shortcuts`.
    fn key(&self) -> String {
        match self {
            Target::Cmd(cmd) => keymap::id(*cmd),
            Target::Plugin(key) => key.clone(),
        }
    }

    /// The shortcut without the user's change.
    fn default_shortcut(&self, cx: &App) -> Option<KeyboardShortcut> {
        match self {
            Target::Cmd(cmd) => Command::get(*cmd).default_shortcut,
            Target::Plugin(key) => Shared::get(cx).plugins.contributions.command(key)?.default_shortcut,
        }
    }

    /// The command's name for messages.
    fn text(&self, cx: &App) -> String {
        match self {
            Target::Cmd(cmd) => Command::get(*cmd).text().to_owned(),
            Target::Plugin(key) => {
                let plugins = &Shared::get(cx).plugins;
                plugins
                    .contributions
                    .command(key)
                    .map_or_else(|| key.clone(), |c| format!("{} › {}", plugins.name(&c.plugin), c.title))
            }
        }
    }
}

#[derive(Clone)]
struct Conflict {
    target: Target,
    shortcut: KeyboardShortcut,
    other: Target,
}

#[derive(Default)]
pub struct Editor {
    recording: Option<Target>,
    conflict: Option<Conflict>,
    /// Why the last recorded keys were refused.
    refused: Option<(Target, String)>,
}

impl Editor {
    pub fn recording(&self) -> bool {
        self.recording.is_some()
    }

    /// Starts recording a new shortcut for `cmd`, like a click on its key cap (self-test).
    pub fn bench_record(&mut self, cmd: Cmd) {
        self.recording = Some(Target::Cmd(cmd));
    }

    /// Why the last recorded keys were refused (self-test).
    pub fn bench_refused(&self) -> Option<String> {
        self.refused.as_ref().map(|(_, why)| why.clone())
    }
}

/// Takes a key press while recording; returns true when it ended the recording.
pub fn capture(editor: &mut Editor, ks: &Keystroke, cx: &mut App) -> bool {
    let Some(target) = editor.recording.clone() else { return false };
    if ks.key == "escape" && !ks.modifiers.modified() {
        editor.recording = None;
        return true;
    }
    // Keys commands never use (and the platform key) keep the recorder waiting.
    let Some(shortcut) = KeyboardShortcut::from_keystroke(ks) else { return false };
    editor.recording = None;
    let mods = shortcut.modifiers;
    if !mods.ctrl && !mods.alt && is_typing_key(shortcut.key) {
        editor.refused = Some((target, t("Letters, digits and Shift alone are for typing: add Ctrl or Alt.").into()));
        return true;
    }
    // Keys the window handles before the keymap would never run the command.
    let zoom_in = Cmd::Zoom(true);
    let zoom_default = keymap::shortcut(zoom_in) == Command::get(zoom_in).default_shortcut;
    if let Some(why) = crate::app::fixed_use(shortcut, zoom_default && target != Target::Cmd(zoom_in)) {
        editor.refused = Some((target, tf!("filemar keeps {} for itself: {}", keymap::label(shortcut), why)));
        return true;
    }
    match owner(&target, shortcut, cx).filter(|other| *other != target) {
        Some(other) => editor.conflict = Some(Conflict { target, shortcut, other }),
        None => assign(cx, &target, Some(shortcut)),
    }
    true
}

/// The command that `shortcut` runs now and `target` would take it from: a built-in one first, as the keyboard
/// does. A command for the second list shares keys with other commands (F5, F6), so it only collides with its kind.
fn owner(target: &Target, shortcut: KeyboardShortcut, cx: &App) -> Option<Target> {
    let built_in = match target {
        Target::Cmd(cmd) => keymap::rival(*cmd, shortcut),
        Target::Plugin(_) => keymap::command_for(shortcut),
    };
    if let Some(command) = built_in {
        return Some(Target::Cmd(command.id));
    }
    let shared = Shared::get(cx);
    let command = shared.plugins.contributions.command_for(shortcut, &shared.settings.shortcuts)?;
    Some(Target::Plugin(command.key.clone()))
}

/// Sets the shortcut of `target` (`None` = none); a value equal to the default removes the override. Saving applies
/// the keymap, so the next recording already checks against the change.
fn assign(cx: &mut App, target: &Target, shortcut: Option<KeyboardShortcut>) {
    let (id, default) = (target.key(), target.default_shortcut(cx));
    update_settings(cx, |s| {
        if shortcut == default {
            s.shortcuts.remove(&id);
        } else {
            s.shortcuts.insert(id, shortcut.map(keymap::format).unwrap_or_default());
        }
    });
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
            "Click a shortcut to change it, then press the new keys (Esc cancels). Every function is also in the menu bar (Alt) and in the command list ({}).",
            Command::get(Cmd::CommandPalette).shortcut_label().unwrap_or_default()
        );
        r.add(div().text_color(p.text_secondary).child(intro));
        // Always there (disabled without changes), so the rows below never move when it becomes useful.
        let reset = button("reset-all", t("Reset all shortcuts"), p);
        let reset = if s.shortcuts.is_empty() {
            crate::widgets::controls::disabled_button("reset-all", t("Reset all shortcuts"), p)
        } else {
            reset.on_click(cx.listener(|this, _, _, cx| {
                this.shortcuts.conflict = None;
                update_settings(cx, |s| s.shortcuts.clear());
            }))
        };
        r.add(div().flex().pt(px(4.0)).child(reset));
    }
    for menu in Menu::ALL {
        r.section(menu.label());
        for command in COMMANDS.iter().filter(|c| c.shown() && c.menu == menu) {
            let label = match command.submenu_text() {
                Some(sub) => format!("{sub} › {}", command.text()),
                None => command.text().to_owned(),
            };
            let current = keymap::shortcut(command.id);
            let spec = Spec { target: Target::Cmd(command.id), label, search: command.label, current };
            row(d, r, spec, s, p, cx);
        }
    }
    plugin_rows(d, r, s, p, cx);
    other_keys(r);
}

/// The commands of the running plugins (Settings → Plugins lists the plugins themselves).
fn plugin_rows(
    d: &mut SettingsDialog,
    r: &mut Rows,
    s: &Settings,
    p: &'static Palette,
    cx: &mut Context<SettingsDialog>,
) {
    let plugins = &Shared::get(cx).plugins;
    let specs: Vec<Spec> = plugins
        .contributions
        .commands()
        .iter()
        .map(|c| Spec {
            target: Target::Plugin(c.key.clone()),
            label: format!("{} › {}", plugins.name(&c.plugin), c.title),
            search: "",
            current: plugins.contributions.shortcut(c, &s.shortcuts),
        })
        .collect();
    if specs.is_empty() {
        return;
    }
    r.section(t("Plugins"));
    for spec in specs {
        row(d, r, spec, s, p, cx);
    }
}

/// One row of the page.
struct Spec {
    target: Target,
    label: String,
    /// More text the search finds the row by.
    search: &'static str,
    /// The shortcut in effect.
    current: Option<KeyboardShortcut>,
}

fn row(
    d: &mut SettingsDialog,
    r: &mut Rows,
    spec: Spec,
    s: &Settings,
    p: &'static Palette,
    cx: &mut Context<SettingsDialog>,
) {
    let Spec { target, label, search, current } = spec;
    let current_label = current.map(keymap::label);
    if !r.visible(&[&label, search, current_label.as_deref().unwrap_or("")]) {
        return;
    }
    let editor = &d.shortcuts;
    let recording = editor.recording.as_ref() == Some(&target);
    let key = target.key();
    let click = target.clone();
    let mut line =
        div().flex().items_center().gap(px(4.0)).child(label_column(label, m::SETTINGS_LABEL_WIDTH + 60.0)).child(
            keycap(&key, current_label.as_deref(), recording, p).on_click(cx.listener(move |this, _, window, cx| {
                let editor = &mut this.shortcuts;
                editor.recording = if recording { None } else { Some(click.clone()) };
                editor.conflict = None;
                editor.refused = None;
                window.focus(&this.focus, cx);
                cx.notify();
            })),
        );
    if current.is_some() {
        let remove = target.clone();
        line = line.child(
            small_button(SharedString::from(format!("remove-{key}")), "✕", true, p)
                .tooltip(Tooltip::text(t("Remove shortcut")))
                .on_click(move |_, _, cx| assign(cx, &remove, None)),
        );
    }
    let default = target.default_shortcut(cx);
    let changed = match &target {
        Target::Cmd(_) => current != default,
        Target::Plugin(key) => s.shortcuts.contains_key(key),
    };
    if changed {
        let tip = match default {
            Some(s) => tf!("Reset to {}", keymap::label(s)),
            None => t("Reset (no shortcut)").to_owned(),
        };
        let id = key.clone();
        line = line.child(
            small_button(SharedString::from(format!("reset-{key}")), "↺", true, p)
                .tooltip(Tooltip::text(tip))
                .on_click(move |_, _, cx| update_settings(cx, |s| _ = s.shortcuts.remove(&id))),
        );
    }
    r.add(line);
    if let Some((refused, why)) = &editor.refused
        && *refused == target
    {
        r.add(div().text_size(px(m::FONT_SMALL)).text_color(warn_color(p)).child(why.clone()));
    }
    if let Some(conflict) = editor.conflict.clone().filter(|c| c.target == target) {
        let text = tf!("{} is already used by “{}”.", keymap::label(conflict.shortcut), conflict.other.text(cx));
        r.add(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(div().text_size(px(m::FONT_SMALL)).text_color(warn_color(p)).child(text))
                .child(small_button("take-over", t("Use it here instead"), true, p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        assign(cx, &conflict.other, None);
                        assign(cx, &conflict.target, Some(conflict.shortcut));
                        this.shortcuts.conflict = None;
                        cx.notify();
                    },
                )))
                .child(small_button("keep", t("Cancel"), true, p).on_click(cx.listener(|this, _, _, cx| {
                    this.shortcuts.conflict = None;
                    cx.notify();
                }))),
        );
    }
}

/// The shortcut as a key cap (a Tab stop: Enter or Space starts recording); while recording it asks for the keys.
fn keycap(key: &str, label: Option<&str>, recording: bool, p: &Palette) -> crate::widgets::Control {
    let (text, color) = match (recording, label) {
        (true, _) => (t("Press keys …").to_owned(), p.accent),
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
        .tooltip(Tooltip::text(t("Click and press the new keys")));
    crate::widgets::focus::control(id, cap, crate::widgets::Kind::Button, p)
}

/// Keys that are not commands (fixed).
fn other_keys(r: &mut Rows) {
    r.section(t("Other keys"));
    let rows: [(&str, &str); 7] = [
        ("Alt | F10", t("Use the menu bar with the keyboard (shows it when hidden)")),
        ("Shift+F10", t("Open the context menu")),
        ("Tab", t("Move between the panes; in dialogs between their fields and buttons")),
        ("A … Z", t("Type a name: jumps to the matching item")),
        (t("Middle click"), t("Close a tab or shell; open a folder in a new tab")),
        ("Esc", t("Close dialogs, menus and the search")),
        (t("Ctrl+C in a shell"), t("Copy the selection, without one: interrupt the program")),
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
