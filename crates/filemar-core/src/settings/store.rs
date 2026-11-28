//! Loading, importing, exporting and saving the settings file, and the clean-up every read settings get.

use super::{Column, Settings, ViewMode};
use crate::paths::PathCase;
use std::path::Path;

/// Why a settings file could not be imported.
#[derive(Debug)]
pub enum ImportError {
    Read(std::io::Error),
    /// The file is no TOML (the reader's exact reason).
    Toml(toml::de::Error),
    /// TOML, but not filemar's settings.
    NotSettings,
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImportError::Read(e) => e.fmt(f),
            ImportError::Toml(e) => e.fmt(f),
            ImportError::NotSettings => f.write_str(crate::i18n::t("prefs.not_settings_file_filemar")),
        }
    }
}

impl std::error::Error for ImportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ImportError::Read(e) => Some(e),
            ImportError::Toml(e) => Some(e),
            ImportError::NotSettings => None,
        }
    }
}

impl Settings {
    /// newer version, a typo – costs its own field only; the report names those.
    pub fn load(dir: &Path, case: PathCase) -> (Settings, crate::store::Report) {
        let (mut s, mut report) = crate::store::load_reporting::<Settings>(&dir.join(crate::store::SETTINGS_FILE));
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
            "tags" => crate::i18n::t("prefs.tags_without_name").to_owned(),
            _ => crate::i18n::t("prefs.searches_without_name").to_owned(),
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
        if let Some(tags) = &mut self.tags {
            let before = tags.len();
            tags.retain(|d| !d.name.is_empty());
            if tags.len() < before {
                fields.push("tags".to_owned());
            }
        }
        let before = self.saved_searches.len();
        self.saved_searches.retain(|s| !s.name.is_empty());
        if self.saved_searches.len() < before {
            fields.push("saved_searches".to_owned());
        }
        fields
    }

    fn normalized(mut self, case: PathCase) -> Settings {
        self.folder_colors.set_case(case);
        self.large_icon_size = crate::zoom::clamp(ViewMode::LargeIcons, self.large_icon_size);
        self.scroll_lines = self.scroll_lines.clamp(1, 10);
        self.trim_folder_views();
        self.sidebar_zoom = crate::zoom::pane_clamp(self.sidebar_zoom);
        self.preview_zoom = crate::zoom::pane_clamp(self.preview_zoom);
        for view in [ViewMode::Details, ViewMode::List, ViewMode::Tiles, ViewMode::MediumIcons] {
            self.set_icon_size(view, self.icon_size(view));
        }
        // Keeps the first of each column, wherever the duplicates are (the list is a handful long).
        let mut seen: Vec<Column> = Vec::with_capacity(self.columns.len());
        self.columns.retain(|c| {
            !seen.contains(c) && {
                seen.push(*c);
                true
            }
        });
        if !self.columns.contains(&Column::Name) {
            self.columns.insert(0, Column::Name);
        }
        self
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        crate::store::save(&dir.join(crate::store::SETTINGS_FILE), self)
    }
}
