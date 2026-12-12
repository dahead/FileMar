//! Items cut to the clipboard, as a GPUI global: every window's lists show them faded (`theme::metrics::
//! HIDDEN_OPACITY`) until they are pasted or something else goes to the clipboard. Lists read it with
//! [`CutMark::get`] and rebuild their per-item set only when [`CutMark::version`] changed. Also the local files
//! filemar put on the clipboard last ([`OwnClip`]), which Esc takes off again.

use filemar_platform::ClipboardFiles;
use gpui::{App, Global};
use std::collections::HashSet;
use std::path::PathBuf;

/// What is cut, and the version of that.
#[derive(Default)]
pub(crate) struct CutMark {
    /// The cut items (`None`: nothing is cut).
    pub(crate) items: Option<CutItems>,
    pub(crate) version: CutVersion,
}

/// Items cut to the clipboard: names in one folder.
pub(crate) struct CutItems {
    pub(crate) folder: PathBuf,
    pub(crate) names: HashSet<String>,
}

/// Counted up with every change of the cut mark, so lists know when to look again; the default is "never cut".
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct CutVersion(u64);

impl CutVersion {
    pub(crate) fn get(self) -> u64 {
        self.0
    }
}

impl Global for CutMark {}

impl CutMark {
    /// The cut mark (`None` before anything was cut).
    pub(crate) fn get(cx: &App) -> Option<&CutMark> {
        cx.try_global::<CutMark>()
    }

    /// The version lists compare with.
    pub(crate) fn version_of(cx: &App) -> CutVersion {
        Self::get(cx).map_or_else(CutVersion::default, |c| c.version)
    }

    /// Marks `items` as cut (`None`: nothing is cut any more). Every window observing the global re-renders.
    pub(crate) fn set(items: Option<CutItems>, cx: &mut App) {
        let version = CutVersion(Self::version_of(cx).0 + 1);
        cx.set_global(CutMark { items, version });
    }
}

/// The local files filemar put on the system clipboard last (cut or copied), as a GPUI global: Esc takes them off
/// again while the clipboard still holds them; a paste after a cut or another cut or copy forgets them.
#[derive(Default)]
pub(crate) struct OwnClip(Option<ClipboardFiles>);

impl Global for OwnClip {}

impl OwnClip {
    /// Remembers `files` as filemar's (`None`: none of its own any more).
    pub(crate) fn set(files: Option<ClipboardFiles>, cx: &mut App) {
        cx.set_global(OwnClip(files));
    }

    /// Forgets the files and hands them over (`None`: filemar put none there).
    pub(crate) fn take(cx: &mut App) -> Option<ClipboardFiles> {
        cx.try_global::<OwnClip>()?;
        cx.global_mut::<OwnClip>().0.take()
    }
}
