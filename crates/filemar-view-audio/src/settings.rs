//! The audio view's rows on the settings pages: its section of the Special views page, with what the
//! tile of the track in the player shows of its sound and how loud the tracks play. There is one decoder on every system, so no choice of it is shown.

use super::PREFS;
use crate::model::VOLUMES;
use filemar_audio::Volume;
use filemar_core::view_sections::ViewSections;
use filemar_i18n::{t, tf};
use filemar_view::settings_rows::{SettingsRows, SettingsSpec, choice_among, choice_of};

/// The view's rows on the settings pages.
pub(super) const SETTINGS: SettingsSpec = SettingsSpec { page, keys: None };

/// Its section of the Special views page.
fn page(r: &mut dyn SettingsRows, views: &ViewSections) {
    r.section(t(super::SPEC.modes[0].label));
    let p = PREFS.get(views);
    choice_of(r, t("audio.picture"), t("audio.picture_help"), p.picture, |s, v| _ = PREFS.change(s, |p| p.picture = v));
    // The steps, and the stored loudness also where it is none of them (a file another version wrote), so the
    // row shows what is stored.
    let mut volumes = VOLUMES.to_vec();
    if !volumes.contains(&p.volume) {
        volumes.push(p.volume);
        volumes.sort_unstable();
    }
    let labels: Vec<(Volume, String)> =
        volumes.into_iter().map(|v| (v, tf!("format.percent", v.as_percent()))).collect();
    let options: Vec<(Volume, &str)> = labels.iter().map(|(v, label)| (*v, label.as_str())).collect();
    choice_among(r, t("audio.volume"), t("audio.volume_help"), p.volume, &options, |s, v| {
        _ = PREFS.change(s, |p| p.volume = v)
    });
}
