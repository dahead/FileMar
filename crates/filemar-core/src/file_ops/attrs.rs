//! Changing attributes (read-only, hidden) and timestamps of items, undoably. Reading and writing them is the
//! platform's job ([`Attributes`]); this module computes the change that restores the previous state, so undo touches
//! only what the change touched.

use std::io;
use std::path::Path;

/// Flag: the item is read-only (Linux: no write bits).
pub const READONLY: u32 = 1;
/// Flag: the item is hidden (Windows only; Linux hides by a leading dot).
pub const HIDDEN: u32 = 2;
/// Every flag an [`AttrChange`] can set or clear.
pub(crate) const ALL_FLAGS: u32 = READONLY | HIDDEN;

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
