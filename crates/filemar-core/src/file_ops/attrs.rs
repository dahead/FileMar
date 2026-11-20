//! Changing attributes (read-only, hidden) and timestamps of items, undoably. Reading and writing them is the
//! platform's job ([`Attributes`]); this module computes the change that restores the previous state, so undo touches
//! only what the change touched.

use super::{JobResult, OpOutcome, Phase, Progress};
use crate::control::Control;
use crate::undo::UndoEntry;
use std::io;
use std::path::{Path, PathBuf};

/// Flag: the item is read-only (Linux: no write bits).
pub const READONLY: u32 = 1;
/// Flag: the item is hidden (Windows only; Linux hides by a leading dot).
pub const HIDDEN: u32 = 2;
/// Every flag an [`AttrChange`] can set or clear.
pub const ALL_FLAGS: u32 = READONLY | HIDDEN;

/// A change of attributes: flags to set and to clear, and new times (Unix seconds; `None` keeps the time).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttrChange {
    pub set: u32,
    pub clear: u32,
    pub modified: Option<i64>,
    pub accessed: Option<i64>,
    pub created: Option<i64>,
}

impl AttrChange {
    /// Changes nothing.
    pub fn is_empty(&self) -> bool {
        (self.set | self.clear) & ALL_FLAGS == 0
            && self.modified.is_none()
            && self.accessed.is_none()
            && self.created.is_none()
    }
}

/// The attributes of an item as far as an [`AttrChange`] can change them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttrState {
    pub flags: u32,
    pub modified: Option<i64>,
    pub accessed: Option<i64>,
    pub created: Option<i64>,
}

impl AttrState {
    /// The change that brings back this state for whatever `change` touches (and nothing else).
    pub fn restore(&self, change: &AttrChange) -> AttrChange {
        let touched = (change.set | change.clear) & ALL_FLAGS;
        let keep = |new: Option<i64>, old: Option<i64>| new.and(old);
        AttrChange {
            set: self.flags & touched,
            clear: !self.flags & touched,
            modified: keep(change.modified, self.modified),
            accessed: keep(change.accessed, self.accessed),
            created: keep(change.created, self.created),
        }
    }
}

/// Reading and changing attributes, provided by the platform layer.
pub trait Attributes: Send + Sync {
    fn read(&self, path: &Path) -> io::Result<AttrState>;
    /// Applies `change`; a flag or time the platform does not have fails with `ErrorKind::Unsupported`.
    fn apply(&self, path: &Path, change: &AttrChange) -> io::Result<()>;
}

/// For tests and platforms without attribute support: every request fails.
pub struct NoAttributes;

impl Attributes for NoAttributes {
    fn read(&self, _path: &Path) -> io::Result<AttrState> {
        Err(unsupported())
    }

    fn apply(&self, _path: &Path, _change: &AttrChange) -> io::Result<()> {
        Err(unsupported())
    }
}

fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, crate::i18n::t("common.not_supported_system"))
}

/// Applies `change` to every path; the undo entry restores the previous state of the items that changed.
pub fn set_attributes(
    paths: &[PathBuf],
    change: &AttrChange,
    attrs: &dyn Attributes,
    control: &Control,
    progress: &Progress,
) -> JobResult {
    progress.set_totals(0, paths.len() as u64);
    progress.set_phase(Phase::Running);
    let mut outcome = OpOutcome::default();
    let mut previous = Vec::new();
    for path in paths {
        if control.checkpoint().is_err() {
            break;
        }
        progress.set_current(path);
        match attrs.read(path).and_then(|before| attrs.apply(path, change).map(|()| before)) {
            Ok(before) => previous.push((path.clone(), before.restore(change))),
            Err(e) => outcome.error(path, e.to_string()),
        }
        progress.add_items(1);
    }
    let undo = (!previous.is_empty()).then_some(UndoEntry::Attributes { previous });
    JobResult { outcome, undo }
}
