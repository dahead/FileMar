//! The column view's rows on the settings pages: its section of the Special views page, with the click that makes
//! a side column change the folder and the standard width of a column (the width of every column whose folder has
//! none of its own).

use super::PREFS;
use crate::model::ColumnWidth;
use filemar_core::view_sections::ViewSections;
use filemar_i18n::t;
use filemar_view::settings_rows::{SettingsRows, SettingsSpec, choice_among, choice_of};

/// The view's rows on the settings pages.
pub(super) const SETTINGS: SettingsSpec = SettingsSpec { page, keys: None };

/// Its section of the Special views page.
fn page(r: &mut dyn SettingsRows, views: &ViewSections) {
    r.section(t(super::SPEC.modes[0].label));
    let p = PREFS.get(views);
    // The steps, and the stored width also where it is none of them (an earlier version stored the width a divider
    // was dragged to), so the row shows what is stored.
    let mut widths = ColumnWidth::STEPS.to_vec();
    if !widths.contains(&p.width()) {
        widths.push(p.width());
        widths.sort_by(|a, b| a.as_points().total_cmp(&b.as_points()));
    }
    let labels: Vec<(ColumnWidth, String)> = widths.into_iter().map(|w| (w, format!("{}", w.as_points()))).collect();
    let options: Vec<(ColumnWidth, &str)> = labels.iter().map(|(w, label)| (*w, label.as_str())).collect();
    choice_among(r, t("columns.width"), t("columns.width_help"), p.width(), &options, |s, v| {
        _ = PREFS.change(s, |p| p.set_width(v))
    });
    choice_of(r, t("columns.side_click"), t("columns.side_click_help"), p.side_click, |s, v| {
        _ = PREFS.change(s, |p| p.side_click = v)
    });
}
