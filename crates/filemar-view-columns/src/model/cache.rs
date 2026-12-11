//! The side listings read last, so going back and forth between folders shows their columns at once.

use super::{ListingRules, SideListing};
use filemar_fs::path::{LocalPath, PathCase};
use std::sync::Arc;

/// How many listings are kept.
const KEPT: usize = 24;

/// One kept listing: the folder it was read from and the rules it was made by.
struct Kept {
    folder: LocalPath,
    rules: ListingRules,
    side: Arc<SideListing>,
}

/// The last [`KEPT`] side listings by folder, the one used longest ago dropped first. A kept listing may be older
/// than its folder: the column showing it reads the folder again.
#[derive(Default)]
pub(crate) struct ListingCache {
    /// Oldest use first.
    kept: Vec<Kept>,
}

impl ListingCache {
    /// The listing of `folder` made by `rules`, if it is kept; it counts as used now.
    pub(crate) fn get(&mut self, folder: &LocalPath, rules: ListingRules) -> Option<Arc<SideListing>> {
        let at = self.kept.iter().position(|k| k.folder == *folder && k.rules == rules)?;
        let kept = self.kept.remove(at);
        let side = kept.side.clone();
        self.kept.push(kept);
        Some(side)
    }

    /// Keeps `side` as the listing of `folder` made by `rules`, in place of an older one of that folder.
    pub(crate) fn put(&mut self, folder: LocalPath, rules: ListingRules, side: Arc<SideListing>) {
        self.kept.retain(|k| k.folder != folder);
        if self.kept.len() >= KEPT {
            self.kept.remove(0);
        }
        self.kept.push(Kept { folder, rules, side });
    }

    /// Drops the listing of `folder` (its items changed), with paths compared as `case` says.
    pub(crate) fn forget(&mut self, folder: &LocalPath, case: PathCase) {
        self.kept.retain(|k| !k.folder.same(folder, case));
    }

    /// Drops every listing (the user refreshed the list).
    pub(crate) fn clear(&mut self) {
        self.kept.clear();
    }
}
