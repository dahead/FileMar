//! Changing the shown items: every change goes through here, so `content_version` (what the items are) and
//! `index_epoch` (what an item index means) stay right for the work that reads the listing on a worker.

use super::FileList;
use filemar_core::listing::Listing;
use std::sync::Arc;

impl FileList {
    /// The items for a change in place (watcher changes, new batches, sizes): indices keep their meaning. Copies the
    /// listing only while a worker still reads the old one.
    pub(super) fn listing_mut(&mut self) -> &mut Listing {
        self.content_version += 1;
        Arc::make_mut(&mut self.listing)
    }

    /// Replaces the items and returns the old ones.
    pub(super) fn set_listing(&mut self, listing: Arc<Listing>) -> Arc<Listing> {
        self.content_version += 1;
        if !self.listing.same_names(&listing) {
            self.index_epoch += 1;
        }
        std::mem::replace(&mut self.listing, listing)
    }

    /// Takes the items out (into the folder cache), leaving an empty listing.
    pub(super) fn take_listing(&mut self) -> Arc<Listing> {
        self.set_listing(Arc::default())
    }

    /// Shared handle of the items for a worker, with what they are: (folder load, index epoch, content version).
    pub fn listing_handle(&self) -> (Arc<Listing>, ListingStamp) {
        (self.listing.clone(), self.listing_stamp())
    }

    /// What an item index means: (folder load, index epoch). A refresh keeps the load but changes the epoch when
    /// it brings other items, so work that keeps item indices (a flat treemap) must compare both.
    pub(super) fn index_stamp(&self) -> (u64, u64) {
        (self.load_generation, self.index_epoch)
    }

    /// What a view built once from the items (treemap, calendar or metro map of server folders and search hits)
    /// stands for: [`Self::index_stamp`] and, while a search runs, how often its hits doubled, so such a view grows
    /// with the hits but is built only O(log n) times; `u32::MAX` once the search is done.
    pub(super) fn built_stamp(&self) -> (u64, u64, u32) {
        let hits = match self.is_search_running() {
            true => usize::BITS - self.listing.len().leading_zeros(),
            false => u32::MAX,
        };
        (self.load_generation, self.index_epoch, hits)
    }

    pub fn listing_stamp(&self) -> ListingStamp {
        ListingStamp { load: self.load_generation, epoch: self.index_epoch, content: self.content_version }
    }
}

/// What a listing handed to a worker was: results indexed like it are still valid while `load` and `epoch` are the
/// same; they are up to date while `content` is too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListingStamp {
    pub load: u64,
    pub epoch: u64,
    pub content: u64,
}

impl ListingStamp {
    /// Item indices of `self` mean the same items in `other`.
    pub fn same_indices(self, other: ListingStamp) -> bool {
        self.load == other.load && self.epoch == other.epoch
    }
}
