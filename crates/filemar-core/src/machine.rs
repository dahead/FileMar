//! Facts detected about this machine and cached between starts (`machine.toml`): not preferences, so they live
//! apart from the settings and can be deleted at any time (they are detected again).

use serde::{Deserialize, Serialize};
use std::path::Path;

pub const MACHINE_FILE: &str = "machine.toml";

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
    /// The font's family name ("Iosevka", "Segoe UI Variable"): GPUI selects fonts by family, not by file.
    #[serde(default)]
    pub family: String,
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
    pub fn load(dir: &Path) -> (MachineCache, crate::store::Report) {
        crate::store::load(&dir.join(MACHINE_FILE))
    }

    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        crate::store::save(&dir.join(MACHINE_FILE), self)
    }
}
