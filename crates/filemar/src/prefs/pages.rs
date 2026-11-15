//! The General (with startup and background), Appearance and Windows pages. Labels of choices that are also commands (themes, menu bar) come from
//! the command registry, so menus and settings always use the same words.

use super::SettingsDialog;
use super::autostart::OsSwitch;
use super::rows::{Rows, update_settings};
use super::theme_card::theme_card;
use crate::commands::{Cmd, Command};
use crate::shared::Shared;
use crate::widgets::checkbox;
use filemar_core::i18n::{Language, t};
use filemar_core::settings::{NewTabPosition, ReduceMotion, Settings, Theme};
use filemar_core::tr_mark;
use gpui::{
    Context, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _, px,
};

pub const THEMES: [Theme; 11] = [
    Theme::System,
    Theme::Light,
    Theme::Dark,
    Theme::Graphite,
    Theme::Midnight,
    Theme::Slate,
    Theme::Sand,
    Theme::Sage,
    Theme::Cyberpunk,
    Theme::Neon,
    Theme::Miami,
];

pub fn general(r: &mut Rows, s: &Settings, d: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    r.section(t("Startup and background"));
    r.toggle(t("Restore open windows and tabs"), "", s.restore_tabs, |s, v| s.restore_tabs = v);
    let label = t("Start filemar when you sign in");
    os_switch(r, &d.autostart, label, "", t("Could not change the autostart entry: {}"), |d| &mut d.autostart, cx);
    background(r, s, d.autostart.enabled == Some(true));
    let label = t("Open folders with filemar");
    let help = t("Folders and drives open in filemar instead of the system's file manager. Can be undone at any time.");
    os_switch(
        r,
        &d.default_fm,
        label,
        help,
        t("Could not change the folder association: {}"),
        |d| &mut d.default_fm,
        cx,
    );

    r.section(t("Language"));
    let system = Language::from_code(&Shared::get(cx).system_language).native_name();
    let follow = filemar_core::tf!("Use system setting ({})", system);
    let code = Language::all().map(Language::code).find(|&c| c == s.language).unwrap_or("");
    let options: Vec<(&str, &str)> =
        std::iter::once(("", follow.as_str())).chain(Language::all().map(|l| (l.code(), l.native_name()))).collect();
    r.choice(t("Language of filemar"), "", code, &options, |s, code| s.language = code.to_owned(), cx);
}

pub fn appearance(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("Theme"));
    let names: Vec<&str> = THEMES.iter().map(|&th| Command::get(Cmd::Theme(th)).text()).collect();
    let mut texts = names.clone();
    texts.extend([t("Theme"), t("Colors")]);
    if r.visible(&texts) {
        let p = r.p;
        let mut cards = div().flex().flex_wrap().gap(px(12.0));
        for (&th, name) in THEMES.iter().zip(&names) {
            cards = cards.child(theme_card(th, name, s.theme == th, p).on_click(move |_, _, cx| {
                update_settings(cx, |s| s.theme = th);
            }));
        }
        r.add(cards);
    }

    r.section(t("Menu bar"));
    r.toggle(
        Command::get(Cmd::AlwaysShowMenuBar).text(),
        t("Otherwise Alt or F10 shows it. Every function of filemar is in the menu bar."),
        s.always_show_menu,
        |s, v| s.always_show_menu = v,
    );

    r.section(t("Motion and rendering"));
    let motion = [
        (ReduceMotion::Automatic, t("Automatic (fewer frames without a graphics card)")),
        (ReduceMotion::On, t("On")),
        (ReduceMotion::Off, t("Off")),
    ];
    r.choice(
        t("Reduce motion"),
        t("On skips animations such as tabs sliding aside and groups collapsing. Automatic keeps them without a graphics card, at 20 frames per second, and turns off menu effects."),
        s.reduce_motion,
        &motion,
        |s, v| s.reduce_motion = v,
        cx,
    );
    // No renderer choice: GPUI always renders through the graphics API (the system's software driver without a
    // graphics card). `Settings::renderer` stays in the settings file but has no UI.
}

/// A check box for a setting kept by the OS, disabled until its state is known.
fn os_switch(
    r: &mut Rows,
    switch: &OsSwitch,
    label: &str,
    help: &str,
    error: &'static str,
    field: fn(&mut SettingsDialog) -> &mut OsSwitch,
    cx: &mut Context<SettingsDialog>,
) {
    if !r.visible(&[label, help, tr_mark!("autostart")]) {
        return;
    }
    let on = switch.enabled.unwrap_or(false);
    let known = switch.enabled.is_some();
    let p = r.p;
    let id = SharedString::from(format!("os-{label}"));
    let box_ = checkbox(id, on, label.to_owned(), p).when(!known, |d| d.text_color(p.text_tertiary)).when(known, |d| {
        d.on_click(cx.listener(move |this, _, _, cx| {
            field(this).set(!on);
            cx.notify();
        }))
    });
    r.add(box_);
    match &switch.error {
        Some(e) => r.help(&error.replacen("{}", e, 1)),
        None if known => r.help(help),
        None => r.help(t("Checking …")),
    }
}

/// Running without a window, next to the autostart like in Teams, Slack or Spotify. There is no switch for the tray
/// icon: it is there while one of these options needs it (`Settings::tray_icon`).
fn background(r: &mut Rows, s: &Settings, autostart: bool) {
    let words = t("tray icon notification area background close");
    r.toggle_found_by(
        t("Start minimized"),
        t("Only when filemar starts at sign-in: its windows wait in the notification area."),
        words,
        s.start_minimized,
        autostart,
        |s, v| s.start_minimized = v,
    );
    r.toggle_found_by(
        t("When the last window is closed, keep filemar running in the background"),
        t("Its icon stays in the notification area; folders opened from outside then appear at once."),
        words,
        s.keep_running_in_tray,
        true,
        |s, v| s.keep_running_in_tray = v,
    );
    r.toggle_found_by(
        t("Minimize to the notification area instead of the taskbar"),
        "",
        words,
        s.minimize_to_tray,
        true,
        |s, v| s.minimize_to_tray = v,
    );
}

pub fn windows(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("Tabs"));
    let positions = [
        (NewTabPosition::NextToCurrent, t("Next to the current tab")),
        (NewTabPosition::Left, t("At the left end")),
        (NewTabPosition::Right, t("At the right end")),
    ];
    r.choice(
        t("Open new tabs"),
        t("New tab, “Open in new tab” and middle click. Pinned tabs stay in front; a reopened tab returns to where it was."),
        s.new_tab_position,
        &positions,
        |s, v| s.new_tab_position = v,
        cx,
    );
    r.toggle(
        t("Ask before closing three or more tabs at once"),
        t("Close other tabs, close tabs to the right and close group."),
        s.confirm_close_tabs,
        |s, v| s.confirm_close_tabs = v,
    );
    r.toggle(
        t("Show the full path in tab titles"),
        t("Long paths are shortened in the middle; the folder name stays visible."),
        s.tab_title_full_path,
        |s, v| s.tab_title_full_path = v,
    );

    r.section(t("Instances"));
    r.toggle(
        t("Single instance – further starts open in the running filemar"),
        t("Otherwise every start runs its own filemar. Takes effect after restarting filemar."),
        s.single_instance,
        |s, v| s.single_instance = v,
    );
}
