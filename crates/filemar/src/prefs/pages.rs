//! The General (with startup and background), Appearance and Windows pages and the Expert page's motion. Labels of
//! choices that are also commands (themes, menu bar) come from the command registry, so menus and settings always
//! use the same words.

use super::dialog::SettingsDialog;
use super::parts::fields::LookSliders;
use super::parts::os_switch::OsSetting;
use super::rows::Rows;
use super::setting_id::{AppSetting, SettingId};
use super::theme_card::theme_card;
use crate::app_state::discovery::Discovery;
use crate::app_state::settings_store::SettingsStore;
use crate::commands::{Cmd, Command};
use crate::widgets::controls::switch;
use crate::widgets::slider::{Slider, SliderEvent};
use filemar_core::settings::{
    AddressBar, ContextMenuStyle, InterfaceLook, NewTabPosition, Parallax, ReduceMotion, SeeThrough, Settings, Theme,
};
use filemar_i18n::{Choice, Language, LanguageChoice, t, tf};
use filemar_ui_base::theme::metrics as m;
use gpui::{
    AppContext as _, Context, ParentElement as _, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _, px,
};

pub(crate) fn general(r: &mut Rows, s: &Settings, d: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    r.section(t("prefs.system_file_manager"));
    os_switch(r, d, OsSetting::DefaultFileManager, cx);

    r.section(t("prefs.startup_background"));
    let label = t("prefs.restore_open_windows_tabs");
    r.toggle(AppSetting::RestoreTabs, label, "", s.windows.restore_tabs, |s, v| s.windows.restore_tabs = v);
    os_switch(r, d, OsSetting::Autostart, cx);
    background(r, s);

    r.section(t("prefs.language"));
    let system = Discovery::get(cx).system_language().native_name();
    let follow = filemar_i18n::tf!("prefs.use_system_setting", system);
    let options: Vec<(LanguageChoice, &str)> = std::iter::once((LanguageChoice::System, follow.as_str()))
        .chain(Language::all().map(|l| (LanguageChoice::Fixed(l), l.native_name())))
        .collect();
    let choice = &s.appearance.language;
    let label = t("prefs.language_filemar");
    r.choice_among(AppSetting::Language, label, "", choice, &options, |s, choice| s.appearance.language = choice, cx);
}

/// The look, with the sliders of a look that has a room behind its panes.
fn look(r: &mut Rows, s: &Settings, d: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    r.section(t("prefs.look"));
    r.choice(
        AppSetting::InterfaceLook,
        t("prefs.look_controls"),
        t("prefs.look_help"),
        s.appearance.look,
        |s, v: InterfaceLook| s.appearance.look = v,
        cx,
    );
    if r.p().stage().is_none() {
        return;
    }
    let sliders = d.parts_mut().fields.look_sliders.get_or_insert_with(|| look_sliders(s, cx));
    let (parallax, see_through) = (sliders.parallax.clone(), sliders.see_through.clone());
    parallax.update(cx, |slider, cx| slider.set_value(s.appearance.parallax, cx));
    see_through.update(cx, |slider, cx| slider.set_value(s.appearance.see_through, cx));
    let (label, help) = (t("prefs.parallax"), t("prefs.parallax_help"));
    if r.visible(&[label, help]) {
        r.setting(label, help, parallax);
    }
    let (label, help) = (t("prefs.see_through"), t("prefs.see_through_help"));
    if r.visible(&[label, help]) {
        r.setting(label, help, see_through);
    }
}

fn look_sliders(s: &Settings, cx: &mut Context<SettingsDialog>) -> LookSliders {
    let parallax = cx.new(|cx| Slider::new(s.appearance.parallax, cx));
    let see_through = cx.new(|cx| Slider::new(s.appearance.see_through, cx));
    let subs = [
        cx.subscribe(&parallax, |_, _, e: &SliderEvent<Parallax>, cx| {
            if let SliderEvent::Committed(parallax) = *e {
                SettingsStore::update(cx, |s| s.appearance.parallax = parallax);
            }
        }),
        cx.subscribe(&see_through, |_, _, e: &SliderEvent<SeeThrough>, cx| {
            if let SliderEvent::Committed(see_through) = *e {
                SettingsStore::update(cx, |s| s.appearance.see_through = see_through);
            }
        }),
    ];
    LookSliders::new(parallax, see_through, subs)
}

pub(crate) fn appearance(r: &mut Rows, s: &Settings, d: &mut SettingsDialog, cx: &mut Context<SettingsDialog>) {
    look(r, s, d, cx);
    r.section(t("common.theme"));
    let names: Vec<&str> = Theme::ALL.iter().map(|&th| t(th.label())).collect();
    let mut texts = names.clone();
    texts.extend([t("common.theme"), t("prefs.colors")]);
    if r.visible(&texts) {
        let p = r.p();
        let mut cards = div().flex().flex_wrap().gap(px(m::SETTINGS_SPACE_M + m::SETTINGS_SPACE_S));
        for (&th, name) in Theme::ALL.iter().zip(&names) {
            cards = cards.child(theme_card(th, name, s.appearance.theme == th, p, cx).on_click(move |_, _, cx| {
                SettingsStore::update(cx, |s| s.appearance.theme = th);
            }));
        }
        r.add(cards);
    }

    // Where the system shows the menu bar, there is nothing to choose.
    let always_show = Command::get(Cmd::AlwaysShowMenuBar);
    if always_show.shown() {
        r.section(t("prefs.menu_bar"));
        r.toggle(
            AppSetting::AlwaysShowMenuBar,
            always_show.text(),
            t("prefs.otherwise_alt_f10_shows"),
            s.appearance.always_show_menu,
            |s, v| s.appearance.always_show_menu = v,
        );
    }

    r.section(t("prefs.address_bar"));
    r.choice(
        AppSetting::AddressBar,
        t("prefs.show_address_as"),
        t("prefs.click_address_types_path"),
        s.appearance.address_bar,
        |s, v: AddressBar| s.appearance.address_bar = v,
        cx,
    );

    r.section(t("prefs.context_menu"));
    r.choice(
        AppSetting::ContextMenuStyle,
        t("prefs.context_menu_style"),
        t("prefs.context_menu_style_help"),
        s.appearance.context_menu,
        |s, v: ContextMenuStyle| s.appearance.context_menu = v,
        cx,
    );
}

/// Motion and rendering (Expert page).
pub(crate) fn motion(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("prefs.motion_rendering"));
    r.choice(
        AppSetting::ReduceMotion,
        t("prefs.reduce_motion"),
        t("prefs.skips_animations_such_tabs"),
        s.appearance.reduce_motion,
        |s, v: ReduceMotion| s.appearance.reduce_motion = v,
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
    r.choice_among(
        AppSetting::MaxFolderViews,
        t("prefs.most_folders_remembered"),
        t("prefs.most_folders_help"),
        &s.list.max_folder_views,
        &choices,
        |s, v| {
            s.list.max_folder_views = v;
            s.list.trim_folder_views();
        },
        cx,
    );
}

/// The switch of a setting kept by the OS, disabled until its state is known.
fn os_switch(r: &mut Rows, d: &SettingsDialog, setting: OsSetting, cx: &mut Context<SettingsDialog>) {
    let (id, label, help) = match setting {
        OsSetting::Autostart => (AppSetting::Autostart, t("prefs.start_filemar_when_sign"), ""),
        OsSetting::DefaultFileManager => {
            let os = filemar_platform::current().capabilities().os;
            (AppSetting::DefaultFileManager, t("prefs.default_file_manager"), t(os.default_file_manager_help()))
        }
    };
    if !r.visible(&[label, help, t("prefs.autostart")]) {
        return;
    }
    let state = d.parts().os.get(setting);
    let on = state.enabled().unwrap_or(false);
    let known = state.enabled().is_some();
    let control = switch(SettingId::from(id), on, known, r.p()).when(known, |d| {
        d.on_click(cx.listener(move |this, _, _, cx| {
            this.parts_mut().os.get_mut(setting).set(!on);
            cx.notify();
        }))
    });
    let note = match (state.error(), setting) {
        (Some(e), OsSetting::Autostart) => tf!("prefs.could_not_change_autostart", e),
        (Some(e), OsSetting::DefaultFileManager) => tf!("prefs.could_not_change_folder", e),
        (None, _) if known => help.to_owned(),
        (None, _) => t("prefs.checking").to_owned(),
    };
    r.setting(label, &note, control);
}

/// Running without a window, next to the autostart like in Teams, Slack or Spotify. There is no switch for the tray
/// icon: it is there while filemar runs in the background (`WindowPrefs::tray_icon`).
fn background(r: &mut Rows, s: &Settings) {
    r.toggle_found_by(
        AppSetting::RunInBackground,
        t("prefs.keep_running_background"),
        t("prefs.closing_last_window_leaves"),
        t("prefs.keywords_background"),
        s.windows.run_in_background,
        |s, v| s.windows.run_in_background = v,
    );
}

pub(crate) fn windows(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(t("common.tabs"));
    r.choice(
        AppSetting::NewTabPosition,
        t("prefs.open_new_tabs"),
        t("prefs.new_tab_open_new"),
        s.windows.new_tab_position,
        |s, v: NewTabPosition| s.windows.new_tab_position = v,
        cx,
    );
    r.toggle(
        AppSetting::ConfirmCloseTabs,
        t("prefs.ask_before_closing_three"),
        t("prefs.close_other_tabs_close"),
        s.windows.confirm_close_tabs,
        |s, v| s.windows.confirm_close_tabs = v,
    );
    r.toggle(
        AppSetting::FullScreenTabs,
        t("prefs.show_tab_bar_full"),
        t("prefs.full_screen_f11_shift"),
        s.appearance.fullscreen_show_tabs,
        |s, v| s.appearance.fullscreen_show_tabs = v,
    );
    r.toggle(
        AppSetting::TabTitleFullPath,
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
        AppSetting::SingleInstance,
        t("prefs.single_instance_further_starts"),
        t("prefs.otherwise_every_start_runs"),
        s.windows.single_instance,
        |s, v| s.windows.single_instance = v,
    );
}
