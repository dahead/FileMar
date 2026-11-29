//! Changing the shown items: every change goes through here, so `content_version` (what the items are) and
//! `index_epoch` (what an item index means) stay right for the work that reads the listing on a worker.

use super::FileList;
use super::core::ListCore;
use filemar_fs::listing::{self, ItemIx, Listing};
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

    /// Takes the items out (into the folder cache), leaving an empty listing. What names an item by its bare number
    /// goes with them: the rename in progress and the item to scroll to in the next paint (a search, a read from
    /// scratch or a saved search that is gone would leave them naming other items or none).
    pub(super) fn take_listing(&mut self) -> Arc<Listing> {
        self.rename = None;
        self.core.scroll.to_item = None;
        self.set_listing(Arc::default())
    }

    /// Shared handle of the items for a worker, with what they are: (folder load, index epoch, content version).
    pub(crate) fn listing_handle(&self) -> (Arc<Listing>, ListingStamp) {
        (self.core.listing.clone(), self.listing_stamp())
    }

    pub(crate) fn listing_stamp(&self) -> ListingStamp {
        self.core.listing_stamp()
    }

    /// Results made from the listing of `stamp` may be applied ([`ListCore::accepts`]).
    pub(crate) fn accepts(&self, stamp: ListingStamp) -> bool {
        self.core.accepts(stamp.index)
    }
}

impl ListCore {
    /// What an item index means now.
    pub(super) fn index_stamp(&self) -> IndexStamp {
        IndexStamp { load: self.load_generation, epoch: self.index_epoch }
    }

    /// Results indexed like the listing of `stamp` (a worker's batch) may be applied: its indices mean the same
    /// items now. They are also still in range, because within one stamp the listing only grows and items are only
    /// marked removed (see `index_epoch`); results are applied through `get` / `contains` all the same, so an index
    /// past the end is skipped instead of panicking should that ever break.
    pub(super) fn accepts(&self, stamp: IndexStamp) -> bool {
        stamp == self.index_stamp()
    }

    /// `ix` as it is now, to keep past this call.
    pub(super) fn item_ref(&self, ix: ItemIx) -> ItemRef {
        self.index_stamp().at(ix)
    }

    /// The item `r` stands for: while its stamp still fits, in range and not removed.
    pub(super) fn resolve(&self, r: ItemRef) -> Option<ItemIx> {
        let live = self.listing.contains(r.ix) && !self.listing[r.ix].is_removed();
        (self.accepts(r.stamp) && live).then_some(r.ix)
    }

    /// The hash of item `ix`'s name that the listing's name index is keyed by.
    pub(super) fn name_key(&self, ix: ItemIx) -> u64 {
        listing::name_hash(self.listing.os_name(ix))
    }

    /// `ix` as it is now and its name, to keep past this call and find again after a refresh renumbers the items.
    pub(super) fn named_ref(&self, ix: ItemIx) -> NamedRef {
        self.index_stamp().named(ix, self.name_key(ix))
    }

    /// Items of `stamp` can be found again by name: the folder was read again at most (a refresh, which may have
    /// renumbered them), not another folder or search loaded.
    pub(super) fn same_load(&self, stamp: IndexStamp) -> bool {
        stamp.load == self.load_generation
    }

    /// The item `r` stands for: its index while that still resolves ([`Self::resolve`]), else, after a refresh, the
    /// live item of its name in the listing now (looked up in the name index, like a folder size after a reload),
    /// to which `r` is re-stamped; `None` once no item has that name.
    pub(super) fn resolve_named(&mut self, r: &mut NamedRef) -> Option<ItemIx> {
        if let Some(ix) = self.resolve(r.item) {
            return Some(ix);
        }
        if !self.same_load(r.item.stamp) {
            return None;
        }
        let ix = self.names.lookup_hash(&self.listing, r.name)?;
        r.item = self.item_ref(ix);
        Some(ix)
    }

    /// The icon cache's generation for the requests of the shown items: a new one once other items are shown.
    pub(super) fn icon_generation(&mut self, icons: &mut crate::icons::Icons) -> u64 {
        if self.icon_generation.load != self.load_generation {
            let id = icons.new_folder(self.icon_generation.id);
            self.icon_generation = IconGeneration { id, load: self.load_generation };
        }
        self.icon_generation.id
    }

    pub(super) fn listing_stamp(&self) -> ListingStamp {
        ListingStamp { index: self.index_stamp(), content: self.content_version }
    }
}

/// What a view built once from the items stands for ([`super::list_info::ListInfo::built_stamp`]): equal stamps
/// mean the same items with the same indices and, during a search, about as many hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BuiltStamp {
    pub(crate) index: IndexStamp,
    /// How often a running search's hits doubled; `u32::MAX` without a running search.
    pub(crate) hits: u32,
}

/// The icon cache's generation of requests for the shown items (`Icons::new_folder`; 0: none yet) and the load
/// generation it was made for.
#[derive(Clone, Copy, Debug)]
pub(super) struct IconGeneration {
    pub(crate) id: u64,
    pub(crate) load: u64,
}

impl IconGeneration {
    /// None made yet: the first paint makes one.
    pub(super) const NONE: Self = Self { id: 0, load: u64::MAX };
}

/// What an item index means: the folder load and the index epoch. A refresh keeps the load but changes the epoch
/// when it brings other items, so work that keeps item indices must compare both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct IndexStamp {
    pub(crate) load: u64,
    pub(crate) epoch: u64,
}

impl IndexStamp {
    /// Item `ix` of the listing this stamp describes (an entry of a table kept with its stamp).
    pub(crate) fn at(self, ix: ItemIx) -> ItemRef {
        ItemRef { ix, stamp: self }
    }

    /// Item `ix` of the listing this stamp describes, whose name hashes to `name` ([`ListCore::name_key`]).
    pub(super) fn named(self, ix: ItemIx, name: u64) -> NamedRef {
        NamedRef { item: self.at(ix), name }
    }
}

/// An item index kept past the current call (a frame, an animation), with what it meant then: read only through
/// [`ListCore::resolve`], so a refresh that renumbers the items or a removed item turns it into nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ItemRef {
    ix: ItemIx,
    stamp: IndexStamp,
}

/// An [`ItemRef`] that the user sees (a chosen road, a walk's goal, a followed cursor), with the hash of its item's
/// name: read only through [`ListCore::resolve_named`], so a refresh that renumbers the items finds it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct NamedRef {
    item: ItemRef,
    name: u64,
}

/// What a listing handed to a worker was: results indexed like it are still valid while `index` is the same; they
/// are up to date while `content` is too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ListingStamp {
    pub(crate) index: IndexStamp,
    pub(crate) content: u64,
}
