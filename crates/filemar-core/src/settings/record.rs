//! The settings record: every preference with its default, how it is loaded, imported, exported and saved, and the
//! clean-up every read settings get.

use super::groups::*;
use super::store::ImportError;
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

    /// The clean-up that depends on more than one value: folder colors follow the file system's case rules, and the
    /// saved looks keep to their maximum count. The range of a single value is kept by its type.
    fn normalized(mut self, case: PathCase) -> Settings {
        self.list.folder_colors.set_case(case);
        self.list.trim_folder_views();
        self
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        crate::store::save(&dir.join(crate::store::SETTINGS_FILE), self)
    }
}
