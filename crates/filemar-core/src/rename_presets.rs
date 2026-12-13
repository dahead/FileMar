//! Presets of the batch rename dialog: named [`RenameRecipe`]s. The built-in ones are written here from the rename
//! types (the compiler checks them; Settings can hide them); the user's own are one TOML file each in
//! `<config>/presets/rename/`, the file name (without `.toml`) being the preset's name. Reading and writing do file
//! I/O: callers run them on a worker.

use crate::store::ConfigDir;
use filemar_fs::path::NameRules;
use filemar_fs::rename::{CaseChange, CaseRule, Counter, Digits, RenameRecipe, Replacement, Scope, SearchMode};
use filemar_i18n::tr_mark;
use std::io;
use std::path::{Path, PathBuf};

/// The extension of a preset file.
const EXTENSION: &str = "toml";

/// The name of a preset of the user: usable as a file name (trimmed, not empty, no characters the platform refuses).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PresetName(String);

/// Why a text cannot name a preset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetNameProblem {
    Empty,
    /// Characters the platform does not allow in file names, or a reserved name.
    NotAFileName,
}

impl PresetName {
    pub fn new(text: &str, rules: NameRules) -> Result<PresetName, PresetNameProblem> {
        let text = text.trim();
        if text.is_empty() {
            return Err(PresetNameProblem::Empty);
        }
        if text.starts_with('.') || rules.problem(&format!("{text}.{EXTENSION}")).is_some() {
            return Err(PresetNameProblem::NotAFileName);
        }
        Ok(PresetName(text.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn file_name(&self) -> String {
        format!("{}.{EXTENSION}", self.0)
    }
}

impl std::fmt::Display for PresetName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// The presets that come with filemar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltInPreset {
    SpacesToUnderscores,
    DotsToSpaces,
    CleanDownloads,
    RemoveBrackets,
    RemoveCopySuffixes,
    NumberSequentially,
    DateFirst,
    PhotosByDate,
    LowercaseExtensions,
}

/// A rule that replaces `search` (a regular expression when `regex`) by `replace` in the name.
fn rule(search: &str, replace: &str, regex: bool) -> Replacement {
    let mode = if regex { SearchMode::Regex } else { SearchMode::Text };
    Replacement { search: search.into(), replace: replace.into(), mode, ..Replacement::default() }
}

/// The counter starting at 1 with `digits` digits.
fn counter(digits: u8) -> Counter {
    Counter { start: 1, digits: Digits::new(digits).unwrap_or_default() }
}

impl BuiltInPreset {
    pub const ALL: &'static [BuiltInPreset] = &[
        BuiltInPreset::CleanDownloads,
        BuiltInPreset::RemoveBrackets,
        BuiltInPreset::RemoveCopySuffixes,
        BuiltInPreset::SpacesToUnderscores,
        BuiltInPreset::DotsToSpaces,
        BuiltInPreset::LowercaseExtensions,
        BuiltInPreset::NumberSequentially,
        BuiltInPreset::DateFirst,
        BuiltInPreset::PhotosByDate,
    ];

    /// The message id of its name.
    pub fn label(self) -> &'static str {
        match self {
            BuiltInPreset::SpacesToUnderscores => tr_mark!("rename.preset_spaces_underscores"),
            BuiltInPreset::DotsToSpaces => tr_mark!("rename.preset_dots_spaces"),
            BuiltInPreset::CleanDownloads => tr_mark!("rename.preset_clean_downloads"),
            BuiltInPreset::RemoveBrackets => tr_mark!("rename.preset_remove_brackets"),
            BuiltInPreset::RemoveCopySuffixes => tr_mark!("rename.preset_remove_copy"),
            BuiltInPreset::NumberSequentially => tr_mark!("rename.preset_number"),
            BuiltInPreset::DateFirst => tr_mark!("rename.preset_date_first"),
            BuiltInPreset::PhotosByDate => tr_mark!("rename.preset_photos_date"),
            BuiltInPreset::LowercaseExtensions => tr_mark!("rename.preset_lowercase_ext"),
        }
    }

    pub fn recipe(self) -> RenameRecipe {
        let base = RenameRecipe { replacements: Vec::new(), ..RenameRecipe::default() };
        match self {
            BuiltInPreset::SpacesToUnderscores => RenameRecipe { replacements: vec![rule(" ", "_", false)], ..base },
            // "The.Movie_2020" → "The Movie 2020".
            BuiltInPreset::DotsToSpaces => RenameRecipe { replacements: vec![rule(r"[._]+", " ", true)], ..base },
            // "my-holiday_photo (1)" → "My Holiday Photo".
            BuiltInPreset::CleanDownloads => RenameRecipe {
                replacements: vec![
                    rule(r"\s*\(\d+\)$", "", true),
                    rule(r"[-_+]+", " ", true),
                    rule(r"\s{2,}", " ", true),
                ],
                case: CaseRule { change: CaseChange::Title, scope: Scope::NameOnly },
                ..base
            },
            // "Film [1080p] (2006)" → "Film".
            BuiltInPreset::RemoveBrackets => RenameRecipe {
                replacements: vec![rule(r"\s*(\[[^\]]*\]|\([^)]*\)|\{[^}]*\})", "", true), rule(r"\s{2,}", " ", true)],
                ..base
            },
            // "Report - Copy (2)", "Bericht - Kopie", "Copy of Report", "Report (3)" → "Report".
            BuiltInPreset::RemoveCopySuffixes => RenameRecipe {
                replacements: vec![
                    rule(r"^(Copy of|Kopie von) ", "", true),
                    rule(r" - (Copy|Kopie)( \(\d+\))?$", "", true),
                    rule(r" \(\d+\)$", "", true),
                ],
                ..base
            },
            BuiltInPreset::NumberSequentially => {
                RenameRecipe { pattern: "{name}_{n}".into(), counter: counter(3), ..base }
            }
            BuiltInPreset::DateFirst => RenameRecipe { pattern: "{date} {name}".into(), ..base },
            BuiltInPreset::PhotosByDate => RenameRecipe { pattern: "{date}_{n}".into(), counter: counter(3), ..base },
            BuiltInPreset::LowercaseExtensions => {
                RenameRecipe { case: CaseRule { change: CaseChange::Lower, scope: Scope::ExtensionOnly }, ..base }
            }
        }
    }
}

/// Where a preset comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PresetKind {
    BuiltIn(BuiltInPreset),
    /// A file of the user's.
    Saved(PresetName),
}

impl PresetKind {
    /// The name shown (a built-in one in the UI language).
    pub fn label(&self) -> String {
        match self {
            PresetKind::BuiltIn(b) => filemar_i18n::t(b.label()).to_owned(),
            PresetKind::Saved(name) => name.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenamePreset {
    pub kind: PresetKind,
    pub recipe: RenameRecipe,
}

/// The user's presets as read from their folder.
#[derive(Clone, Debug, Default)]
pub struct SavedPresets {
    /// By name, letter case ignored.
    pub presets: Vec<RenamePreset>,
    /// Files in the folder that are no preset (not TOML, unknown keys, unreadable).
    pub unreadable: Vec<PathBuf>,
}

/// Why a file could not be imported.
#[derive(Debug)]
pub enum ImportError {
    Read(io::Error),
    /// Not a preset: not TOML, or keys a recipe does not have.
    NotAPreset(toml::de::Error),
    /// The file name gives no usable preset name.
    Name(PresetNameProblem),
    Write(io::Error),
}

impl std::fmt::Display for ImportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ImportError::Read(e) | ImportError::Write(e) => e.fmt(f),
            ImportError::NotAPreset(e) => e.fmt(f),
            ImportError::Name(PresetNameProblem::Empty) => f.write_str("empty name"),
            ImportError::Name(PresetNameProblem::NotAFileName) => f.write_str("not a file name"),
        }
    }
}

/// Reads a recipe from preset text.
pub fn parse(text: &str) -> Result<RenameRecipe, toml::de::Error> {
    toml::from_str(text)
}

/// Writes `recipe` to `path` (a preset file anywhere, to pass on).
pub fn export(recipe: &RenameRecipe, path: &Path) -> io::Result<()> {
    crate::store::save(path, recipe)
}

/// The folder of the user's presets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresetFolder(PathBuf);

impl PresetFolder {
    pub fn of(dir: &ConfigDir) -> PresetFolder {
        PresetFolder(dir.as_path().join("presets").join("rename"))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    fn file(&self, name: &PresetName) -> PathBuf {
        self.0.join(name.file_name())
    }

    /// Every preset in the folder (none when it does not exist).
    pub fn read(&self, rules: NameRules) -> SavedPresets {
        let mut out = SavedPresets::default();
        let Ok(entries) = std::fs::read_dir(&self.0) else { return out };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| !e.eq_ignore_ascii_case(EXTENSION)) || !path.is_file() {
                continue;
            }
            let name = path.file_stem().and_then(|s| s.to_str()).and_then(|s| PresetName::new(s, rules).ok());
            let recipe = std::fs::read_to_string(&path).ok().and_then(|text| parse(&text).ok());
            match (name, recipe) {
                (Some(name), Some(recipe)) => out.presets.push(RenamePreset { kind: PresetKind::Saved(name), recipe }),
                _ => out.unreadable.push(path),
            }
        }
        out.presets.sort_by_cached_key(|p| p.kind.label().to_lowercase());
        out
    }

    /// Is there a preset called `name`?
    pub fn contains(&self, name: &PresetName) -> bool {
        self.file(name).is_file()
    }

    /// Saves `recipe` as `name`, replacing a preset of that name.
    pub fn save(&self, name: &PresetName, recipe: &RenameRecipe) -> io::Result<()> {
        std::fs::create_dir_all(&self.0)?;
        crate::store::save(&self.file(name), recipe)
    }

    pub fn delete(&self, name: &PresetName) -> io::Result<()> {
        std::fs::remove_file(self.file(name))
    }

    /// Copies the preset file `from` into the folder under its file name; when that name is taken, under the first
    /// free "name (2)", "name (3)" … Returns the name it got.
    pub fn import(&self, from: &Path, rules: NameRules) -> Result<PresetName, ImportError> {
        let text = std::fs::read_to_string(from).map_err(ImportError::Read)?;
        let recipe = parse(&text).map_err(ImportError::NotAPreset)?;
        let stem = from.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let mut name = PresetName::new(&stem, rules).map_err(ImportError::Name)?;
        let mut n = 2;
        while self.contains(&name) {
            name = PresetName::new(&format!("{stem} ({n})"), rules).map_err(ImportError::Name)?;
            n += 1;
        }
        self.save(&name, &recipe).map_err(ImportError::Write)?;
        Ok(name)
    }
}
