//! The picture view's rows on the settings pages: its section of the Special views page with the shape of the tiles.

use super::PREFS;
use filemar_core::view_sections::ViewSections;
use filemar_i18n::t;
use filemar_view::settings_rows::{SettingsRows, SettingsSpec, choice_of};

/// The view's rows on the settings pages.
pub(super) const SETTINGS: SettingsSpec = SettingsSpec { page, keys: None };

/// Its section of the Special views page.
fn page(r: &mut dyn SettingsRows, views: &ViewSections) {
    r.section(t(super::SPEC.modes[0].label));
    let form = PREFS.get(views).form;
    choice_of(r, t("cmd.picture_tiles"), t("picture.tiles_help"), form, |s, v| _ = PREFS.change(s, |p| p.form = v));
}
