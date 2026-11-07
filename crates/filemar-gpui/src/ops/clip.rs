//! Items cut to the clipboard, as a GPUI global: every window's lists show them faded (`theme::metrics::
//! HIDDEN_OPACITY`) until they are pasted or something else goes to the clipboard. Lists read it with
//! [`CutMark::get`] and rebuild their per-item set only when [`CutMark::version`] changed.

use gpui::{App, Global};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct CutMark {
    /// Folder of the cut items (empty: nothing is cut).
    pub folder: PathBuf,
    /// Names of the cut items in `folder`.
    pub names: HashSet<String>,
    /// Bumped with every change, so lists know when to look again.
    pub version: u64,
}

impl Global for CutMark {}

impl CutMark {
    /// The cut items (an empty mark before anything was cut).
    pub fn get(cx: &App) -> Option<&CutMark> {
        cx.try_global::<CutMark>()
    }

    /// The version lists compare with (0: nothing was ever cut).
    pub fn version_of(cx: &App) -> u64 {
        Self::get(cx).map_or(0, |c| c.version)
    }

    /// Whether item `name` of `folder` is cut (`folder` compared with the platform's path case).
    pub fn is_cut(&self, folder: &Path, name: &str, case: filemar_core::paths::PathCase) -> bool {
        !self.names.is_empty() && case.path_key(&self.folder) == case.path_key(folder) && self.names.contains(name)
    }

    /// Marks the items of `folder` named `names` as cut (`None`: nothing is cut any more). Every window
    /// observing the global re-renders.
    pub fn set(cut: Option<(PathBuf, Vec<String>)>, cx: &mut App) {
        let version = Self::version_of(cx) + 1;
        let mark = match cut {
            Some((folder, names)) => CutMark { folder, names: names.into_iter().collect(), version },
            None => CutMark { version, ..Default::default() },
        };
        cx.set_global(mark);
    }
}
