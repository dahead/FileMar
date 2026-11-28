//! The first-person view's settings: its section of the Special views page (field of view, mouse, head bob,
//! crosshair, labels, pixel size) and its keys on the Keyboard shortcuts page.

use super::dialog::SettingsDialog;
use super::rows::Rows;
use crate::commands::{Cmd, Command};
use filemar_core::settings::{Settings, ViewMode};
use filemar_i18n::t;
use filemar_i18n::{tf, tr_mark};
use filemar_scenes::fps::{Action, CrosshairColor, CrosshairSize, FOVS, KEYS, PixelSize};
use gpui::Context;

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

pub(super) fn view(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(Command::get(Cmd::View(ViewMode::Fps)).text());
    let f = &s.fps;
    let fovs: Vec<(u16, String)> = FOVS.iter().map(|&d| (d, tf!("fps.degrees", d))).collect();
    let fovs: Vec<(u16, &str)> = fovs.iter().map(|(d, l)| (*d, l.as_str())).collect();
    r.choice(t("fps.field_of_view"), "", f.fov, &fovs, |s, v| s.fps.fov = v, cx);
    let speeds: Vec<(u8, String)> = (1..=10).map(|n| (n, n.to_string())).collect();
    let speeds: Vec<(u8, &str)> = speeds.iter().map(|(n, l)| (*n, l.as_str())).collect();
    r.choice(t("fps.mouse_speed"), t("fps.mouse_speed_help"), f.mouse_speed, &speeds, |s, v| s.fps.mouse_speed = v, cx);
    r.toggle(t("fps.invert_y"), "", f.invert_y, |s, v| s.fps.invert_y = v);
    r.toggle(t("fps.head_bob"), t("fps.head_bob_help"), f.head_bob, |s, v| s.fps.head_bob = v);
    let sizes = [
        (CrosshairSize::Small, t("fps.small")),
        (CrosshairSize::Medium, t("fps.medium")),
        (CrosshairSize::Large, t("fps.large")),
    ];
    r.choice(t("fps.crosshair_size"), "", f.crosshair, &sizes, |s, v| s.fps.crosshair = v, cx);
    let colors = [
        (CrosshairColor::Accent, t("fps.accent_color")),
        (CrosshairColor::White, t("fps.white")),
        (CrosshairColor::Green, t("fps.green")),
        (CrosshairColor::Yellow, t("fps.yellow")),
    ];
    r.choice(t("fps.crosshair_color"), "", f.crosshair_color, &colors, |s, v| s.fps.crosshair_color = v, cx);
    r.toggle(t("fps.high_contrast"), t("fps.high_contrast_help"), f.high_contrast, |s, v| s.fps.high_contrast = v);
    let pixels = [(PixelSize::Coarse, t("fps.pixels_coarse")), (PixelSize::Fine, t("fps.pixels_fine"))];
    r.choice(t("fps.pixels"), t("fps.pixels_help"), f.pixels, &pixels, |s, v| s.fps.pixels = v, cx);
}

/// The key of every action (Keyboard shortcuts page).
pub(super) fn keys(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    let f = &s.fps;
    r.section(t("fps.keys"));
    r.help(t("fps.keys_help"));
    let keys: Vec<(&'static str, &'static str)> = KEYS.iter().map(|&k| (k, k)).collect();
    for a in Action::ALL {
        let current = KEYS.iter().copied().find(|k| *k == f.keys.get(a)).unwrap_or("");
        r.choice(action_label(a), "", current, &keys, move |s, v: &'static str| s.fps.keys.set(a, v), cx);
    }
}
