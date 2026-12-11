//! The column view's rows on the settings pages: its section of the Special views page, with the click that makes
//! a side column change the folder.

use super::PREFS;
use filemar_core::view_sections::ViewSections;
use filemar_i18n::t;
use filemar_view::settings_rows::{SettingsRows, SettingsSpec, choice_of};

/// The view's rows on the settings pages.
pub(super) const SETTINGS: SettingsSpec = SettingsSpec { page, keys: None };

/// Its section of the Special views page.
fn page(r: &mut dyn SettingsRows, views: &ViewSections) {
    r.section(t(super::SPEC.modes[0].label));
    let p = PREFS.get(views);
    choice_of(r, t("columns.side_click"), t("columns.side_click_help"), p.side_click, |s, v| {
        _ = PREFS.change(s, |p| p.side_click = v)
    });
}
