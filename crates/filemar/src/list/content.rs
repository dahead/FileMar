//! Changing the shown items: every change goes through here, so `content_version` (what the items are) and
//! `index_epoch` (what an item index means) stay right for the work that reads the listing on a worker.

use super::FileList;
use filemar_core::listing::Listing;
use std::sync::Arc;

impl FileList {
    /// The items for a change in place (watcher changes, new batches, sizes): indices keep their meaning. Copies the
    /// listing only while a worker still reads the old one.
    pub(super) fn listing_mut(&mut self) -> &mut Listing {
        self.core.content_version += 1;
        Arc::make_mut(&mut self.core.listing)
    }

    /// Replaces the items and returns the old ones.
    pub(super) fn set_listing(&mut self, listing: Arc<Listing>) -> Arc<Listing> {
        self.core.content_version += 1;
        if !self.core.listing.same_names(&listing) {
            self.core.index_epoch += 1;
        }
        std::mem::replace(&mut self.core.listing, listing)
    }

    /// Takes the items out (into the folder cache), leaving an empty listing.
    pub(super) fn take_listing(&mut self) -> Arc<Listing> {
        self.set_listing(Arc::default())
    }

    /// Shared handle of the items for a worker, with what they are: (folder load, index epoch, content version).
    pub fn listing_handle(&self) -> (Arc<Listing>, ListingStamp) {
        (self.core.listing.clone(), self.listing_stamp())
    }

    /// What an item index means: (folder load, index epoch). A refresh keeps the load but changes the epoch when
    /// it brings other items, so work that keeps item indices (a flat treemap) must compare both.
    pub(super) fn index_stamp(&self) -> (u64, u64) {
        (self.core.load_generation, self.core.index_epoch)
    }

    /// What a view built once from the items (treemap, calendar or metro map of server folders and search hits)
    /// stands for: [`Self::index_stamp`] and, while a search runs, how often its hits doubled, so such a view grows
    /// with the hits but is built only O(log n) times; `u32::MAX` once the search is done.
    pub(super) fn built_stamp(&self) -> BuiltStamp {
        let hits = match self.is_search_running() {
            true => usize::BITS - self.core.listing.len().leading_zeros(),
            false => u32::MAX,
        };
        BuiltStamp { load: self.core.load_generation, epoch: self.core.index_epoch, hits }
    }

    /// The icon cache's generation for the requests of the shown items: a new one once other items are shown.
    pub(super) fn icon_generation(&mut self, icons: &mut crate::icons::Icons) -> u64 {
        if self.core.icon_generation.load != self.core.load_generation {
            let id = icons.new_folder(self.core.icon_generation.id);
            self.core.icon_generation = IconGeneration { id, load: self.core.load_generation };
        }
        self.core.icon_generation.id
    }

    pub fn listing_stamp(&self) -> ListingStamp {
        ListingStamp {
            load: self.core.load_generation,
            epoch: self.core.index_epoch,
            content: self.core.content_version,
        }
    }
}

/// What a view built once from the items stands for ([`FileList::built_stamp`]): equal stamps mean the same items
/// with the same indices and, during a search, about as many hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BuiltStamp {
    pub load: u64,
    pub epoch: u64,
    /// How often a running search's hits doubled; `u32::MAX` without a running search.
    pub hits: u32,
}

/// The icon cache's generation of requests for the shown items (`Icons::new_folder`; 0: none yet) and the load
/// generation it was made for.
#[derive(Clone, Copy, Debug)]
pub(super) struct IconGeneration {
    pub id: u64,
    pub load: u64,
}

impl IconGeneration {
    /// None made yet: the first paint makes one.
    pub const NONE: Self = Self { id: 0, load: u64::MAX };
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
