//! Facts detected about this machine and cached between starts (`machine.toml`): not preferences, so they live
//! apart from the settings and can be deleted at any time (they are detected again).

use crate::store::{ConfigDir, StoredFile};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;

/// Result of the background GPU probe of an earlier start.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GpuProbe {
    /// Never probed (first start, or the cache was deleted).
    #[default]
    Unknown,
    /// A real (discrete or integrated) GPU: the GPU renderer is worth it. Holds the adapter name.
    Real(String),
    /// Only software adapters (WARP, llvmpipe) or none: stay on the CPU renderer, skip the probe.
    None,
}

/// A font file and the face index inside it (collections like `.ttc` hold several faces).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FontFace {
    pub path: filemar_fs::path::LocalPath,
    pub index: u32,
    /// The font's family (GPUI selects fonts by family, not by file); stored as its name, `""` when unknown.
    #[serde(default, with = "crate::store::text::optional")]
    pub family: Option<FontFamily>,
}

/// A font's family name ("Iosevka", "Segoe UI Variable"), never empty.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FontFamily(String);

impl FontFamily {
    /// The family named `name` (trimmed); `None` for an empty name.
    pub fn new(name: &str) -> Option<FontFamily> {
        let name = name.trim();
        (!name.is_empty()).then(|| FontFamily(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for FontFamily {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// An empty font family name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoFontFamily;

impl FromStr for FontFamily {
    type Err = NoFontFamily;

    fn from_str(name: &str) -> Result<FontFamily, NoFontFamily> {
        FontFamily::new(name).ok_or(NoFontFamily)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MachineCache {
    pub gpu: GpuProbe,
    /// The UI font found by the platform lookup (saves the lookup on later starts).
    pub ui_font: Option<FontFace>,
}

impl MachineCache {
    /// Loads `machine.toml` from `dir` (defaults if missing or broken) and what had to be left out.
    pub fn load(dir: &ConfigDir) -> (MachineCache, crate::store::Report) {
        crate::store::load(&dir.file(StoredFile::MachineCache))
    }

    pub fn save(&self, dir: &ConfigDir) -> std::io::Result<()> {
        crate::store::save(&dir.file(StoredFile::MachineCache), self)
    }
}
