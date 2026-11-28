//! Why a settings file could not be imported.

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
