//! The General (with startup and background), Appearance and Windows pages and the Expert page's motion. Labels of
//! choices that are also commands (themes, menu bar) come from the command registry, so menus and settings always
//! use the same words.

use super::dialog::SettingsDialog;
use super::parts::os_switch::OsSwitch;
use super::rows::Rows;
use super::theme_card::theme_card;
use crate::app_state::discovery::Discovery;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::widgets::controls::switch;
use filemar_core::settings::{AddressBar, NewTabPosition, ReduceMotion, Settings, Theme};
use filemar_i18n::tr_mark;
use filemar_i18n::{Language, t};
use filemar_ui_base::theme::metrics as m;
use gpui::{
    Context, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _, px,
};

pub(crate) const THEMES: [Theme; 11] = [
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

pub(crate) fn general(r: &mut Rows, s: &Settings, d: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    r.section(t("prefs.startup_background"));
    r.toggle(t("prefs.restore_open_windows_tabs"), "", s.windows.restore_tabs, |s, v| s.windows.restore_tabs = v);
    let label = t("prefs.start_filemar_when_sign");
    let state = &d.parts().os.autostart;
    os_switch(r, state, label, "", t("prefs.could_not_change_autostart"), |d| &mut d.parts_mut().os.autostart, cx);
    background(r, s);
    let label = t("prefs.open_folders_filemar");
    let help = t("prefs.folders_drives_open_filemar");
    let state = &d.parts().os.default_fm;
    os_switch(r, state, label, help, t("prefs.could_not_change_folder"), |d| &mut d.parts_mut().os.default_fm, cx);

    r.section(t("prefs.language"));
    let system = Language::from_code(Discovery::get(cx).system_language()).native_name();
    let follow = filemar_i18n::tf!("prefs.use_system_setting", system);
    let code = Language::all().map(Language::code).find(|&c| c == s.appearance.language).unwrap_or("");
    let options: Vec<(&str, &str)> =
        std::iter::once(("", follow.as_str())).chain(Language::all().map(|l| (l.code(), l.native_name()))).collect();
    r.choice(t("prefs.language_filemar"), "", code, &options, |s, code| s.appearance.language = code.to_owned(), cx);
}

/// The name of `theme` on its card.
fn theme_name(theme: Theme) -> &'static str {
    t(match theme {
        Theme::System => tr_mark!("theme.use_system_setting"),
        Theme::Light => tr_mark!("theme.light"),
        Theme::Dark => tr_mark!("theme.dark"),
        Theme::Graphite => tr_mark!("theme.graphite_dark"),
        Theme::Midnight => tr_mark!("theme.midnight_dark"),
        Theme::Slate => tr_mark!("theme.slate_dark"),
        Theme::Sand => tr_mark!("theme.sand_light"),
        Theme::Sage => tr_mark!("theme.sage_light"),
        Theme::Cyberpunk => tr_mark!("theme.cyberpunk_dark"),
        Theme::Neon => tr_mark!("theme.neon_dark"),
        Theme::Miami => tr_mark!("theme.miami_dark"),
    })
}

pub(crate) fn appearance(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("common.theme"));
    let names: Vec<&str> = THEMES.iter().map(|&th| theme_name(th)).collect();
    let mut texts = names.clone();
    texts.extend([t("common.theme"), t("prefs.colors")]);
    if r.visible(&texts) {
        let p = r.p();
        let mut cards = div().flex().flex_wrap().gap(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S));
        for (&th, name) in THEMES.iter().zip(&names) {
            cards = cards.child(theme_card(th, name, s.appearance.theme == th, p, cx).on_click(move |_, _, cx| {
                SettingsStore::update(cx, |s| s.appearance.theme = th);
            }));
        }
        r.add(cards);
    }

    r.section(t("prefs.menu_bar"));
    r.toggle(
        Command::get(Cmd::AlwaysShowMenuBar).text(),
        t("prefs.otherwise_alt_f10_shows"),
        s.appearance.always_show_menu,
        |s, v| s.appearance.always_show_menu = v,
    );

    r.section(t("prefs.address_bar"));
    let styles =
        [(AddressBar::Breadcrumbs, t("prefs.breadcrumbs_folder_menus")), (AddressBar::Path, t("prefs.path_as_text"))];
    r.choice(
        t("prefs.show_address_as"),
        t("prefs.click_address_types_path"),
        s.appearance.address_bar,
        &styles,
        |s, v| s.appearance.address_bar = v,
        cx,
    );
}

/// Motion and rendering (Expert page).
pub(crate) fn motion(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("prefs.motion_rendering"));
    let motion = [
        (ReduceMotion::Automatic, t("prefs.automatic_fewer_frames_without")),
        (ReduceMotion::On, t("common.on")),
        (ReduceMotion::Off, t("common.off")),
    ];
    r.choice(
        t("prefs.reduce_motion"),
        t("prefs.skips_animations_such_tabs"),
        s.appearance.reduce_motion,
        &motion,
        |s, v| s.appearance.reduce_motion = v,
        cx,
    );
    // No renderer choice: GPUI picks the adapter itself and offers no way to choose one.
}

/// How many folders keep a saved view (Expert page); lowering it forgets the surplus at once.
pub(crate) fn folder_views(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("prefs.views_per_folder"));
    let labels = filemar_core::folder_view::MAX_FOLDER_VIEWS_CHOICES.map(|n| {
        let mut text = String::new();
        filemar_ui_base::format::thousands(n as u64, &mut text);
        (n, text)
    });
    let choices: Vec<(usize, &str)> = labels.iter().map(|(n, text)| (*n, text.as_str())).collect();
    r.choice(
        t("prefs.most_folders_remembered"),
        t("prefs.most_folders_help"),
        s.list.max_folder_views,
        &choices,
        |s, v| {
            s.list.max_folder_views = v;
            s.list.trim_folder_views();
        },
        cx,
    );
}

/// A switch for a setting kept by the OS, disabled until its state is known.
fn os_switch(
    r: &mut Rows,
    state: &OsSwitch,
    label: &str,
    help: &str,
    error: &'static str,
    field: fn(&mut SettingsDialog) -> &mut OsSwitch,
    cx: &mut Context<SettingsDialog>,
) {
    if !r.visible(&[label, help, tr_mark!("prefs.autostart")]) {
        return;
    }
    let on = state.enabled().unwrap_or(false);
    let known = state.enabled().is_some();
    let id = SharedString::from(format!("os-{label}"));
    let control = switch(id, on, known, r.p()).when(known, |d| {
        d.on_click(cx.listener(move |this, _, _, cx| {
            field(this).set(!on);
            cx.notify();
        }))
    });
    let note = match state.error() {
        Some(e) => error.replacen("{}", &e.to_string(), 1),
        None if known => help.to_owned(),
        None => t("prefs.checking").to_owned(),
    };
    r.setting(label, &note, control);
}

/// Running without a window, next to the autostart like in Teams, Slack or Spotify. There is no switch for the tray
/// icon: it is there while filemar runs in the background (`WindowPrefs::tray_icon`).
fn background(r: &mut Rows, s: &Settings) {
    r.toggle_found_by(
        t("prefs.keep_running_background"),
        t("prefs.closing_last_window_leaves"),
        t("prefs.keywords_background"),
        s.windows.run_in_background,
        true,
        |s, v| s.windows.run_in_background = v,
    );
}

pub(crate) fn windows(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("common.tabs"));
    let positions = [
        (NewTabPosition::NextToCurrent, t("prefs.next_current_tab")),
        (NewTabPosition::Left, t("prefs.at_left_end")),
        (NewTabPosition::Right, t("prefs.at_right_end")),
    ];
    r.choice(
        t("prefs.open_new_tabs"),
        t("prefs.new_tab_open_new"),
        s.windows.new_tab_position,
        &positions,
        |s, v| s.windows.new_tab_position = v,
        cx,
    );
    r.toggle(
        t("prefs.ask_before_closing_three"),
        t("prefs.close_other_tabs_close"),
        s.windows.confirm_close_tabs,
        |s, v| s.windows.confirm_close_tabs = v,
    );
    r.toggle(
        t("prefs.show_tab_bar_full"),
        t("prefs.full_screen_f11_shift"),
        s.appearance.fullscreen_show_tabs,
        |s, v| s.appearance.fullscreen_show_tabs = v,
    );
    r.toggle(
        t("prefs.show_full_path_tab"),
        t("prefs.long_paths_shortened_middle"),
        s.windows.tab_title_full_path,
        |s, v| s.windows.tab_title_full_path = v,
    );
}

/// One filemar for every start or one per start (Windows page, below the tab groups).
pub(crate) fn instances(r: &mut Rows, s: &Settings) {
    r.section(t("prefs.instances"));
    r.toggle(
        t("prefs.single_instance_further_starts"),
        t("prefs.otherwise_every_start_runs"),
        s.windows.single_instance,
        |s, v| s.windows.single_instance = v,
    );
}
