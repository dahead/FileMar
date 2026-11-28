//! The platformer view's settings: its section of the Special views page (pixel size, label contrast, the cleanup
//! mode) and its keys on the Keyboard shortcuts page.

use super::dialog::SettingsDialog;
use super::rows::Rows;
use crate::commands::{Cmd, Command};
use filemar_core::settings::{Settings, ViewMode};
use filemar_i18n::t;
use filemar_i18n::tr_mark;
use filemar_scenes::fps::KEYS;
use filemar_scenes::plat::{Action, PlatPixels};
use gpui::Context;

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

pub(super) fn view(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    r.section(Command::get(Cmd::View(ViewMode::Platformer)).text());
    let p = &s.plat;
    let pixels = [
        (PlatPixels::Large, t("plat.pixels_large")),
        (PlatPixels::Medium, t("plat.pixels_medium")),
        (PlatPixels::Small, t("plat.pixels_small")),
    ];
    r.choice(t("plat.pixels"), t("plat.pixels_help"), p.pixels, &pixels, |s, v| s.plat.pixels = v, cx);
    r.toggle(t("plat.high_contrast"), t("plat.high_contrast_help"), p.high_contrast, |s, v| s.plat.high_contrast = v);
    r.toggle(Command::get(Cmd::PlatCleanup).text(), t("plat.cleanup_help"), p.cleanup, |s, v| s.plat.cleanup = v);
}

/// The key of every action (Keyboard shortcuts page).
pub(super) fn keys(r: &mut Rows, s: &Settings, cx: &mut Context<SettingsDialog>) {
    let p = &s.plat;
    r.section(t("plat.keys"));
    r.help(t("plat.keys_help"));
    let keys: Vec<(&'static str, &'static str)> = KEYS.iter().map(|&k| (k, k)).collect();
    for a in Action::ALL {
        let current = KEYS.iter().copied().find(|k| *k == p.keys.get(a)).unwrap_or("");
        r.choice(action_label(a), "", current, &keys, move |s, v: &'static str| s.plat.keys.set(a, v), cx);
    }
}
