//! The first-person view's settings rows: its section of the Special views page (field of view, mouse, head bob,
//! crosshair, labels, pixel size) and its keys on the Keyboard shortcuts page.

use super::PREFS;
use crate::model::{Action, CrosshairColor, CrosshairSize, FOVS, PixelSize};
use filemar_core::view_sections::ViewSections;
use filemar_i18n::{t, tf, tr_mark};
use filemar_ui_base::keys::{BINDABLE, Key};
use filemar_view::settings_rows::{SettingsRows, SettingsSpec, choice_of};

/// The view's rows on the settings pages.
pub(super) const SETTINGS: SettingsSpec = SettingsSpec { page, keys: Some(keys) };

/// The label of an action's key row.
fn action_label(a: Action) -> &'static str {
    t(match a {
        Action::Forward => tr_mark!("fps.key_forward"),
        Action::Back => tr_mark!("fps.key_back"),
        Action::StrafeLeft => tr_mark!("fps.key_strafe_left"),
        Action::StrafeRight => tr_mark!("fps.key_strafe_right"),
        Action::TurnLeft => tr_mark!("fps.key_turn_left"),
        Action::TurnRight => tr_mark!("fps.key_turn_right"),
        Action::Use => tr_mark!("fps.key_use"),
        Action::Fire => tr_mark!("fps.key_fire"),
        Action::PickUp => tr_mark!("fps.key_pick_up"),
        Action::Automap => tr_mark!("fps.key_automap"),
        Action::Inventory => tr_mark!("fps.key_inventory"),
        Action::Find => tr_mark!("fps.key_find"),
        Action::Teleport => tr_mark!("fps.key_teleport"),
        Action::Parent => tr_mark!("fps.key_parent"),
        Action::Leave => tr_mark!("fps.key_leave"),
    })
}

/// Its section of the Special views page.
fn page(r: &mut dyn SettingsRows, views: &ViewSections) {
    r.section(t(super::SPEC.modes[0].label));
    let f = PREFS.get(views);
    let fovs: Vec<(u16, String)> = FOVS.iter().map(|&d| (d, tf!("fps.degrees", d))).collect();
    let fovs: Vec<(u16, &str)> = fovs.iter().map(|(d, l)| (*d, l.as_str())).collect();
    choice_of(r, t("fps.field_of_view"), "", f.fov, &fovs, |s, v| _ = PREFS.change(s, |p| p.fov = v));
    let speeds: Vec<(u8, String)> = (1..=10).map(|n| (n, n.to_string())).collect();
    let speeds: Vec<(u8, &str)> = speeds.iter().map(|(n, l)| (*n, l.as_str())).collect();
    choice_of(r, t("fps.mouse_speed"), t("fps.mouse_speed_help"), f.mouse_speed, &speeds, |s, v| {
        _ = PREFS.change(s, |p| p.mouse_speed = v)
    });
    r.toggle(t("fps.invert_y"), "", f.invert_y, Box::new(|s, v| _ = PREFS.change(s, |p| p.invert_y = v)));
    r.toggle(
        t("fps.head_bob"),
        t("fps.head_bob_help"),
        f.head_bob,
        Box::new(|s, v| _ = PREFS.change(s, |p| p.head_bob = v)),
    );
    let sizes = [
        (CrosshairSize::Small, t("fps.small")),
        (CrosshairSize::Medium, t("fps.medium")),
        (CrosshairSize::Large, t("fps.large")),
    ];
    choice_of(r, t("fps.crosshair_size"), "", f.crosshair, &sizes, |s, v| _ = PREFS.change(s, |p| p.crosshair = v));
    let colors = [
        (CrosshairColor::Accent, t("fps.accent_color")),
        (CrosshairColor::White, t("fps.white")),
        (CrosshairColor::Green, t("fps.green")),
        (CrosshairColor::Yellow, t("fps.yellow")),
    ];
    choice_of(r, t("fps.crosshair_color"), "", f.crosshair_color, &colors, |s, v| {
        _ = PREFS.change(s, |p| p.crosshair_color = v)
    });
    r.toggle(
        t("fps.high_contrast"),
        t("fps.high_contrast_help"),
        f.high_contrast,
        Box::new(|s, v| _ = PREFS.change(s, |p| p.high_contrast = v)),
    );
    let pixels = [(PixelSize::Coarse, t("fps.pixels_coarse")), (PixelSize::Fine, t("fps.pixels_fine"))];
    choice_of(r, t("fps.pixels"), t("fps.pixels_help"), f.pixels, &pixels, |s, v| {
        _ = PREFS.change(s, |p| p.pixels = v)
    });
}

/// The key of every action (Keyboard shortcuts page).
fn keys(r: &mut dyn SettingsRows, views: &ViewSections) {
    let f = PREFS.get(views);
    r.section(t("fps.keys"));
    r.help(t("fps.keys_help"));
    let keys: Vec<(Option<Key>, &str)> = BINDABLE.iter().map(|&k| (Some(k), k.label())).collect();
    for a in Action::ALL {
        // The stored key name becomes a key here, at the settings boundary.
        let current = Key::from_name(f.keys.get(a)).filter(|k| BINDABLE.contains(k));
        choice_of(r, action_label(a), "", current, &keys, move |s, v| {
            if let Some(key) = v {
                _ = PREFS.change(s, |p| p.keys.set(a, key.name()));
            }
        });
    }
}
