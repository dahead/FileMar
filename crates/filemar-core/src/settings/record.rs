//! The settings record: every preference with its default, how it is loaded, imported, exported and saved, and the
//! clean-up every read settings get.

use super::groups::*;
use super::store::ImportError;
use crate::kinds::*;
use crate::view_sections::ViewSections;
use filemar_fs::path::PathCase;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// Every preference, grouped by the area of the app that reads it. The groups are flattened: the settings file is
/// one flat list of keys, as it was before the groups.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(flatten)]
    pub appearance: Appearance,
    #[serde(flatten)]
    pub list: ListPrefs,
    #[serde(flatten)]
    pub search: SearchPrefs,
    #[serde(flatten)]
    pub layout: Layout,
    #[serde(flatten)]
    pub navigation: NavPrefs,
    #[serde(flatten)]
    pub windows: WindowPrefs,
    #[serde(flatten)]
    pub terminal: TerminalPrefs,
    #[serde(flatten)]
    pub tools: ToolPrefs,
    #[serde(flatten)]
    pub updates: UpdatePrefs,
    /// The views' own preferences, one section per view id that only that view reads (`view_sections`).
    #[serde(skip_serializing_if = "ViewSections::is_empty")]
    pub views: ViewSections,
    /// Changed shortcuts: command id -> shortcut in GPUI's keystroke notation ("ctrl-shift-t"; "" = none). Others keep
    /// their default.
    pub shortcuts: BTreeMap<String, String>,
}

impl Settings {
    // Loading, importing, exporting and saving the settings file, and the clean-up every read settings get.

    /// newer version, a typo – costs its own field only; the report names those.
    pub fn load(dir: &Path, case: PathCase) -> (Settings, crate::store::Report) {
        let (mut s, mut report) = crate::store::load::<Settings>(&dir.join(crate::store::SETTINGS_FILE));
        report.unusable = s.drop_nameless();
        (s.normalized(case), report)
    }

    /// Settings exported with [`Settings::export`]. Unlike [`Settings::load`] a file that is no TOML is an error;
    /// values that cannot be read are left out and named (second part).
    pub fn import(path: &Path, case: PathCase) -> Result<(Settings, Vec<String>), ImportError> {
        let text = std::fs::read_to_string(path).map_err(ImportError::Read)?;
        // The exact reason comes from the TOML reader; the value-by-value reader only says "unreadable".
        toml::from_str::<toml::Table>(&text).map_err(ImportError::Toml)?;
        let (mut s, mut report) = crate::store::parse::<Settings>(&text, crate::store::Format::Toml);
        if report.unreadable {
            return Err(ImportError::NotSettings);
        }
        // The question names them in words; the other fields it lists by their names in the file.
        report.dropped.extend(s.drop_nameless().iter().map(|field| match field.as_str() {
            "tags" => filemar_i18n::t("prefs.tags_without_name").to_owned(),
            _ => filemar_i18n::t("prefs.searches_without_name").to_owned(),
        }));
        Ok((s.normalized(case), report.dropped))
    }

    /// Writes the settings to `path` (a backup the user keeps).
    pub fn export(&self, path: &Path) -> std::io::Result<()> {
        crate::store::save(path, self)
    }

    /// Leaves out the tags and saved searches without a name (only a hand-edited file has them: the dialogs refuse
    /// empty names, and a view of such a tag or search would have no path of its own); returns the fields that lost
    /// entries.
    fn drop_nameless(&mut self) -> Vec<String> {
        let mut fields = Vec::new();
        if let Some(tags) = &mut self.list.tags {
            let before = tags.len();
            tags.retain(|d| !d.name.is_empty());
            if tags.len() < before {
                fields.push("tags".to_owned());
            }
        }
        let searches = &mut self.search.saved_searches;
        let before = searches.len();
        searches.retain(|s| !s.name.is_empty());
        if searches.len() < before {
            fields.push("saved_searches".to_owned());
        }
        fields
    }

    fn normalized(mut self, case: PathCase) -> Settings {
        let list = &mut self.list;
        list.folder_colors.set_case(case);
        list.large_icon_size = crate::zoom::clamp(ModeId::LARGE_ICONS, list.large_icon_size);
        list.scroll_lines = list.scroll_lines.clamp(1, 10);
        list.trim_folder_views();
        self.layout.sidebar_zoom = crate::zoom::pane_clamp(self.layout.sidebar_zoom);
        self.layout.preview_zoom = crate::zoom::pane_clamp(self.layout.preview_zoom);
        for view in [ModeId::DETAILS, ModeId::LIST, ModeId::TILES, ModeId::MEDIUM_ICONS] {
            list.set_icon_size(view, list.icon_size(view));
        }
        // Keeps the first of each column, wherever the duplicates are (the list is a handful long).
        let mut seen: Vec<Column> = Vec::with_capacity(list.columns.len());
        list.columns.retain(|c| {
            !seen.contains(c) && {
                seen.push(*c);
                true
            }
        });
        if !list.columns.contains(&Column::Name) {
            list.columns.insert(0, Column::Name);
        }
        self
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        crate::store::save(&dir.join(crate::store::SETTINGS_FILE), self)
    }
}
