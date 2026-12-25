//! The settings record: every preference with its default, how it is loaded, imported, exported and saved, and the
//! clean-up every read settings get.

use super::floating::Floating;
use super::groups::*;
use super::store::{ImportError, LeftOut, NamelessList};
use crate::shortcuts::Shortcuts;
use crate::store::{ConfigDir, StoredFile};
use crate::view_sections::ViewSections;
use filemar_fs::path::PathCase;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Every preference, grouped by the area of the app that reads it. The groups are flattened: the settings file is
/// one flat list of keys, as it was before the groups.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(flatten)]
    pub appearance: Appearance,
    #[serde(flatten)]
    pub floating: Floating,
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
    /// Changed shortcuts by command; the others keep their default.
    pub shortcuts: Shortcuts,
}

impl Settings {
    // Loading, importing, exporting and saving the settings file, and the clean-up every read settings get.

    /// Loads `settings.toml` from `dir` (defaults if missing or broken). A value that cannot be read – one of a
    /// newer version, a typo – costs its own field only; the report names those. The lists that lost entries without a name (third part) are not shown to the user; the app writes them to
    /// its trace log.
    pub fn load(dir: &ConfigDir, case: PathCase) -> (Settings, crate::store::Report, Vec<NamelessList>) {
        let (mut s, report) = crate::store::load::<Settings>(&dir.file(StoredFile::Settings));
        let nameless = s.drop_nameless();
        (s.normalized(case), report, nameless)
    }

    /// Settings exported with [`Settings::export`]. Unlike [`Settings::load`] a file that is no TOML is an error;
    /// values that cannot be read are left out and named (second part).
    pub fn import(path: &Path, case: PathCase) -> Result<(Settings, LeftOut), ImportError> {
        use crate::store::LoadState;
        let text = std::fs::read_to_string(path).map_err(ImportError::Read)?;
        // The exact reason comes from the TOML reader; the value-by-value reader only says "unreadable".
        toml::from_str::<toml::Table>(&text).map_err(ImportError::Toml)?;
        let (mut s, report) = crate::store::parse::<Settings>(&text, crate::store::Format::Toml);
        let fields = match report.state {
            LoadState::Clean => Vec::new(),
            LoadState::Pruned(fields) => fields,
            LoadState::Unreadable => return Err(ImportError::NotSettings),
        };
        let nameless = s.drop_nameless();
        Ok((s.normalized(case), LeftOut { fields, nameless }))
    }

    /// Writes the settings to `path` (a backup the user keeps).
    pub fn export(&self, path: &Path) -> std::io::Result<()> {
        crate::store::save(path, self)
    }

    /// Leaves out the saved searches without a name and names the fields that lost entries, tags without a valid
    /// name (left out as the list was read) among them (only a hand-edited file has them: the dialogs refuse such
    /// names, and a view of such a tag or search would have no path of its own).
    fn drop_nameless(&mut self) -> Vec<NamelessList> {
        let mut lists = Vec::new();
        if self.list.tags.as_mut().is_some_and(|tags| tags.take_skipped() > 0) {
            lists.push(NamelessList::Tags);
        }
        let searches = &mut self.search.saved_searches;
        let before = searches.len();
        searches.retain(|s| !s.name.is_empty());
        if searches.len() < before {
            lists.push(NamelessList::SavedSearches);
        }
        lists
    }

    /// The clean-up that depends on more than one value: folder colors follow the file system's case rules, and the
    /// saved looks keep to their maximum count. The range of a single value is kept by its type.
    fn normalized(mut self, case: PathCase) -> Settings {
        self.list.folder_colors.set_case(case);
        self.list.trim_folder_views();
        self
    }

    /// `settings.toml` as it is now, for joining it with this process's settings ([`Settings::joined`]); `None` when
    /// it is missing or not all of it can be read (this process's settings are written as they are then). Unlike
    /// [`Settings::load`] it keeps no `.bad` copy. Blocking.
    pub fn reread(dir: &ConfigDir, case: PathCase) -> Option<Settings> {
        let text = std::fs::read_to_string(dir.file(StoredFile::Settings)).ok()?;
        let (mut s, report) = crate::store::parse::<Settings>(&text, crate::store::Format::Toml);
        if !report.is_clean() {
            return None;
        }
        s.drop_nameless();
        Some(s.normalized(case))
    }

    /// `mine` (this process's settings) joined with `theirs` (the file as another process wrote it): each setting
    /// this process changed since `base` (the file as it last saw it) as it has it, every other one as the file
    /// has it. A setting is one key of the file; a list (favorites, tags) counts as one setting.
    pub fn joined(base: &Settings, mine: &Settings, theirs: &Settings, case: PathCase) -> Settings {
        match crate::store::merge::by_keys(base, mine, theirs) {
            Some(joined) => joined.normalized(case),
            None => mine.clone(),
        }
    }

    pub fn save(&self, dir: &ConfigDir) -> std::io::Result<()> {
        crate::store::save(&dir.file(StoredFile::Settings), self)
    }
}
