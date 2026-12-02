//! The platformer view's settings rows: its section of the Special views page (pixel size, label contrast, the
//! cleanup mode) and its keys on the Keyboard shortcuts page.

use super::PREFS;
use filemar_core::view_sections::ViewSections;
use filemar_i18n::{t, tr_mark};
use filemar_scenes::plat::{Action, PlatPixels};
use filemar_ui_base::keys::BINDABLE;
use filemar_view::settings_rows::{SettingsRows, SettingsSpec, choice_of};

/// The view's rows on the settings pages.
pub(super) const SETTINGS: SettingsSpec = SettingsSpec { page, keys: Some(keys) };

/// The label of an action's key row.
fn action_label(a: Action) -> &'static str {
    t(match a {
        Action::Left => tr_mark!("plat.key_left"),
        Action::Right => tr_mark!("plat.key_right"),
        Action::Jump => tr_mark!("plat.key_jump"),
        Action::Interact => tr_mark!("plat.key_interact"),
        Action::Enter => tr_mark!("plat.key_enter"),
        Action::Tag => tr_mark!("plat.key_tag"),
        Action::PickUp => tr_mark!("plat.key_pick_up"),
        Action::Drop => tr_mark!("plat.key_drop"),
        Action::Discard => tr_mark!("plat.key_discard"),
        Action::Map => tr_mark!("plat.key_map"),
        Action::Find => tr_mark!("plat.key_find"),
        Action::Travel => tr_mark!("plat.key_travel"),
        Action::Backpack => tr_mark!("plat.key_backpack"),
        Action::Overview => tr_mark!("plat.key_overview"),
        Action::Parent => tr_mark!("plat.key_parent"),
        Action::Leave => tr_mark!("plat.key_leave"),
    })
}

/// Its section of the Special views page.
fn page(r: &mut dyn SettingsRows, views: &ViewSections) {
    r.section(t(super::SPEC.modes[0].label));
    let p = PREFS.get(views);
    let pixels = [
        (PlatPixels::Large, t("plat.pixels_large")),
        (PlatPixels::Medium, t("plat.pixels_medium")),
        (PlatPixels::Small, t("plat.pixels_small")),
    ];
    choice_of(r, t("plat.pixels"), t("plat.pixels_help"), p.pixels, &pixels, |s, v| {
        _ = PREFS.change(s, |p| p.pixels = v)
    });
    r.toggle(
        t("plat.high_contrast"),
        t("plat.high_contrast_help"),
        p.high_contrast,
        Box::new(|s, v| _ = PREFS.change(s, |p| p.high_contrast = v)),
    );
    r.toggle(
        t("cmd.plat_cleanup"),
        t("plat.cleanup_help"),
        p.cleanup,
        Box::new(|s, v| _ = PREFS.change(s, |p| p.cleanup = v)),
    );
}

/// The key of every action (Keyboard shortcuts page).
fn keys(r: &mut dyn SettingsRows, views: &ViewSections) {
    let p = PREFS.get(views);
    r.section(t("plat.keys"));
    r.help(t("plat.keys_help"));
    let keys: Vec<(&'static str, &str)> = BINDABLE.iter().map(|&k| (k, k)).collect();
    for a in Action::ALL {
        let current = BINDABLE.iter().copied().find(|k| *k == p.keys.get(a)).unwrap_or("");
        choice_of(r, action_label(a), "", current, &keys, move |s, v| _ = PREFS.change(s, |p| p.keys.set(a, v)));
    }
}
