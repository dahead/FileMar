//! What reading a settings file left out, and why a settings file could not be imported.

use crate::store::FieldPath;
use std::fmt;

/// A list of the settings whose entries need a name; only a hand-edited file holds entries without one, and they are
/// left out as the file is read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamelessList {
    Tags,
    SavedSearches,
}

impl NamelessList {
    /// The list's key in the settings file.
    pub fn key(self) -> &'static str {
        match self {
            NamelessList::Tags => "tags",
            NamelessList::SavedSearches => "saved_searches",
        }
    }
}

impl fmt::Display for NamelessList {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NamelessList::Tags => filemar_i18n::t("prefs.tags_without_name"),
            NamelessList::SavedSearches => filemar_i18n::t("prefs.searches_without_name"),
        })
    }
}

/// What an imported settings file had that could not be used: values this version cannot read (their fields keep
/// the defaults) and lists that lost entries without a name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LeftOut {
    pub fields: Vec<FieldPath>,
    pub nameless: Vec<NamelessList>,
}

impl LeftOut {
    pub fn is_empty(&self) -> bool {
        self.fields.is_empty() && self.nameless.is_empty()
    }
}

impl fmt::Display for LeftOut {
    /// The fields by their names in the file, the lists in words, separated by commas.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fields = self.fields.iter().map(ToString::to_string);
        let all: Vec<String> = fields.chain(self.nameless.iter().map(ToString::to_string)).collect();
        f.write_str(&all.join(", "))
    }
}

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
            ImportError::NotSettings => f.write_str(filemar_i18n::t("prefs.not_settings_file_filemar")),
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
