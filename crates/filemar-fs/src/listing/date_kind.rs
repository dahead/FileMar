//! Which of a file's dates is meant ([`DateKind`]: modified, created, accessed), one value for each of them
//! ([`PerDate`]), and that date of an entry's metadata and of a listing's item.

use super::{ItemIx, ItemMeta, Listing, SortKey};
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};

/// One of the dates a file has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DateKind {
    #[default]
    Modified,
    Created,
    Accessed,
}

impl DateKind {
    pub const ALL: [DateKind; 3] = [DateKind::Modified, DateKind::Created, DateKind::Accessed];

    /// The date a list sorted by `key` is sorted by, if it is one of these.
    pub fn of_sort(key: SortKey) -> Option<DateKind> {
        match key {
            SortKey::Modified => Some(DateKind::Modified),
            SortKey::Created => Some(DateKind::Created),
            SortKey::Accessed => Some(DateKind::Accessed),
            SortKey::Name | SortKey::Type | SortKey::Size | SortKey::Changed | SortKey::Compare | SortKey::Tags => None,
        }
    }
}

/// One value for each [`DateKind`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PerDate<T> {
    modified: T,
    created: T,
    accessed: T,
}

impl<T> PerDate<T> {
    /// The value `f` gives for each kind.
    pub fn from_fn(mut f: impl FnMut(DateKind) -> T) -> Self {
        Self { modified: f(DateKind::Modified), created: f(DateKind::Created), accessed: f(DateKind::Accessed) }
    }

    pub fn get(&self, kind: DateKind) -> &T {
        match kind {
            DateKind::Modified => &self.modified,
            DateKind::Created => &self.created,
            DateKind::Accessed => &self.accessed,
        }
    }

    pub fn get_mut(&mut self, kind: DateKind) -> &mut T {
        match kind {
            DateKind::Modified => &mut self.modified,
            DateKind::Created => &mut self.created,
            DateKind::Accessed => &mut self.accessed,
        }
    }

    /// Each kind's value turned into another by `f`.
    pub fn map<U>(self, mut f: impl FnMut(T) -> U) -> PerDate<U> {
        PerDate { modified: f(self.modified), created: f(self.created), accessed: f(self.accessed) }
    }
}

impl ItemMeta {
    /// The entry's date of `kind`, where the file system records it.
    pub fn date(&self, kind: DateKind) -> Option<Timestamp> {
        match kind {
            DateKind::Modified => self.modified,
            DateKind::Created => self.created,
            DateKind::Accessed => self.accessed,
        }
    }
}

impl Listing {
    /// Item `i`'s date of `kind`, where the file system records it.
    pub fn date(&self, i: ItemIx, kind: DateKind) -> Option<Timestamp> {
        match kind {
            DateKind::Modified => self[i].modified,
            DateKind::Created => self[i].created,
            DateKind::Accessed => self.accessed(i),
        }
    }
}
