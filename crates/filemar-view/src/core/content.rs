//! The shown folder's items and what an index into them means: every change of the items goes through [`Content`] (and
//! to it only through the core's operations, `core::items`), so its version (what the items are) and index epoch (what
//! an item index means) stay right for the work that reads the listing on a worker.

use crate::icon::{Entrance, IconGeneration, IconReveal, Occasion};
use filemar_fs::listing::{self, Applied, Change, FolderPlacement, ItemIx, ItemVec, Listing, NameIndex, SortDirection};
use std::ffi::OsStr;
use std::sync::Arc;

/// The shown folder's items (or search hits), their name index and stamps.
#[derive(Default)]
pub struct Content {
    /// Shared so a worker can read it without a copy (comparing the two lists).
    listing: Arc<Listing>,
    /// Name → item index for applying watcher changes; reset whenever the listing is replaced.
    names: NameIndex,
    /// Items the watcher's changes removed since the name index was reset: they stay in the listing's arena until
    /// the next full read.
    removed: usize,
    /// Bumped whenever the items change (in place or replaced).
    version: u64,
    /// Bumped whenever item indices stop meaning the same items (a listing with other names replaced it). Within
    /// one epoch (and load) the listing only grows and its items are only marked removed, never taken out:
    /// `Listing` has no other changes, and `set_listing` keeps the epoch only for the same names (same length). So
    /// an index once valid stays in range while the [`IndexStamp`] is the same.
    index_epoch: u64,
    /// Bumped whenever other items are shown (navigation, a read from scratch, a search).
    load_generation: u64,
    /// Bumped by every refresh (F5 and the refreshes the list starts itself): what a view scanned is scanned again.
    refresh_generation: u64,
    /// The icon requests for the shown items and the load generation they are for (`None`: no paint yet).
    icon_requests: Option<IconRequests>,
    /// How the icons of the shown items come into view: from the start again once other items are shown.
    icon_reveal: IconReveal,
}

impl Content {
    pub fn listing(&self) -> &Listing {
        &self.listing
    }

    /// The items for a worker (no copy).
    pub fn shared(&self) -> Arc<Listing> {
        self.listing.clone()
    }

    /// The items for a change in place: indices keep their meaning. Copies the listing only while a worker still
    /// reads the old one.
    pub(super) fn listing_mut(&mut self) -> &mut Listing {
        self.version += 1;
        Arc::make_mut(&mut self.listing)
    }

    /// Replaces the items and returns the old ones; the indices mean other items unless the names are the same.
    pub(super) fn set_listing(&mut self, listing: Arc<Listing>) -> Arc<Listing> {
        self.version += 1;
        if !self.listing.same_names(&listing) {
            self.index_epoch += 1;
        }
        std::mem::replace(&mut self.listing, listing)
    }

    /// Merges watcher changes into the items and their name index (and the `order` of all items, sorted by the
    /// ranks `ranks` gives for the changed items in `direction`).
    pub(super) fn apply_changes(
        &mut self,
        order: &mut Vec<ItemIx>,
        ranks: &dyn Fn(&Listing) -> ItemVec<u64>,
        direction: SortDirection,
        folders: FolderPlacement,
        changes: &[Change],
    ) -> Applied {
        self.version += 1;
        let listing = Arc::make_mut(&mut self.listing);
        let applied = listing::apply_changes(listing, order, ranks, direction, folders, &mut self.names, changes);
        self.removed += applied.removed.len();
        applied
    }

    /// So many removed items waste the arena's memory that a full read should compact it.
    pub fn wastes_arena(&self) -> bool {
        self.removed > 1024 && self.removed > self.listing.len() / 2
    }

    /// The live item named `name`, through the name index.
    pub(super) fn lookup(&mut self, name: &OsStr) -> Option<ItemIx> {
        self.names.lookup(&self.listing, name)
    }

    /// The name index goes with the items it was built for (and so does the count of removed items).
    pub(super) fn reset_names(&mut self) {
        self.names = NameIndex::default();
        self.removed = 0;
    }

    /// Bumped whenever the items change.
    pub fn version(&self) -> u64 {
        self.version
    }

    /// Bumped whenever other items are shown.
    pub fn load_generation(&self) -> u64 {
        self.load_generation
    }

    /// Other items are shown from now on.
    pub(super) fn new_load(&mut self) {
        self.load_generation += 1;
        self.icon_reveal = IconReveal::Unshown(Occasion::OtherItems);
    }

    /// Another view shows the items: its icons come into view as one, like those of other items.
    pub(super) fn new_view(&mut self) {
        self.icon_reveal = IconReveal::Unshown(Occasion::OtherView);
    }

    /// Bumped by every refresh: the views compare it with the one their scan was made for.
    pub fn refresh_generation(&self) -> u64 {
        self.refresh_generation
    }

    /// The folder is read again: what the views scanned of it is scanned again.
    pub(super) fn new_refresh(&mut self) {
        self.refresh_generation += 1;
    }

    /// What an item index means now.
    pub fn index_stamp(&self) -> IndexStamp {
        IndexStamp { load: self.load_generation, epoch: self.index_epoch }
    }

    /// Results indexed like the listing of `stamp` (a worker's batch) may be applied: its indices mean the same
    /// items now. They are also still in range, because within one stamp the listing only grows and items are only
    /// marked removed (see `index_epoch`); results are applied through `get` / `contains` all the same, so an index
    /// past the end is skipped instead of panicking should that ever break.
    pub fn accepts(&self, stamp: IndexStamp) -> bool {
        stamp == self.index_stamp()
    }

    /// `ix` as it is now, to keep past this call.
    pub fn item_ref(&self, ix: ItemIx) -> ItemRef {
        self.index_stamp().at(ix)
    }

    /// The item `r` stands for: while its stamp still fits, in range and not removed.
    pub fn resolve(&self, r: ItemRef) -> Option<ItemIx> {
        let live = self.listing.contains(r.ix) && !self.listing[r.ix].is_removed();
        (self.accepts(r.stamp) && live).then_some(r.ix)
    }

    /// The hash of item `ix`'s name that the listing's name index is keyed by.
    pub fn name_key(&self, ix: ItemIx) -> u64 {
        listing::name_hash(self.listing.os_name(ix))
    }

    /// `ix` as it is now and its name, to keep past this call and find again after a refresh renumbers the items.
    pub fn named_ref(&self, ix: ItemIx) -> NamedRef {
        self.index_stamp().named(ix, self.name_key(ix))
    }

    /// Items of `stamp` can be found again by name: the folder was read again at most (a refresh, which may have
    /// renumbered them), not another folder or search loaded.
    pub fn same_load(&self, stamp: IndexStamp) -> bool {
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
    pub(super) fn icon_generation(&mut self, icons: &mut dyn crate::view_host::ItemIcons) -> IconGeneration {
        match self.icon_requests {
            Some(requests) if requests.load == self.load_generation => requests.generation,
            old => {
                let generation = icons.new_folder(old.map(|r| r.generation));
                self.icon_requests = Some(IconRequests { generation, load: self.load_generation });
                generation
            }
        }
    }

    /// How the icons of the shown items come into view.
    pub fn icon_reveal(&self) -> IconReveal {
        self.icon_reveal
    }

    /// The view painted with `entrance`. `drew`: it painted icons of the shown items;
    /// `missed`: one of them was not ready.
    pub(super) fn icons_painted(&mut self, entrance: Entrance, drew: bool, missed: bool) {
        // A paint without icons does not begin to show them.
        if drew || !matches!(self.icon_reveal, IconReveal::Unshown(_)) {
            self.icon_reveal = entrance.painted(drew, missed).reveal();
        }
    }

    /// The icon cache's generation of the last paint (`None`: no paint yet).
    pub fn icon_id(&self) -> Option<IconGeneration> {
        self.icon_requests.map(|r| r.generation)
    }

    pub fn listing_stamp(&self) -> ListingStamp {
        ListingStamp { index: self.index_stamp(), content: self.version }
    }
}

/// What a view built once from the items stands for (the list's `built_stamp`): equal stamps
/// mean the same items with the same indices and, during a search, about as many hits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltStamp {
    pub index: IndexStamp,
    /// How often a running search's hits doubled (`None`: no search runs).
    pub hits: Option<u32>,
}

/// The icon cache's generation of requests for the shown items (`ItemIcons::new_folder`) and the load generation it
/// was made for.
#[derive(Clone, Copy, Debug)]
struct IconRequests {
    generation: IconGeneration,
    load: u64,
}

/// What an item index means: the folder load and the index epoch. A refresh keeps the load but changes the epoch
/// when it brings other items, so work that keeps item indices must compare both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct IndexStamp {
    pub load: u64,
    pub epoch: u64,
}

impl IndexStamp {
    /// Item `ix` of the listing this stamp describes (an entry of a table kept with its stamp).
    pub fn at(self, ix: ItemIx) -> ItemRef {
        ItemRef { ix, stamp: self }
    }

    /// Item `ix` of the listing this stamp describes, whose name hashes to `name` ([`ListCore::name_key`]).
    pub fn named(self, ix: ItemIx, name: u64) -> NamedRef {
        NamedRef { item: self.at(ix), name }
    }
}

/// An item index kept past the current call (a frame, an animation), with what it meant then: read only through
/// [`ListCore::resolve`], so a refresh that renumbers the items or a removed item turns it into nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemRef {
    ix: ItemIx,
    stamp: IndexStamp,
}

/// An [`ItemRef`] that the user sees (a chosen road, a walk's goal, a followed cursor), with the hash of its item's
/// name: read only through [`ListCore::resolve_named`], so a refresh that renumbers the items finds it again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NamedRef {
    item: ItemRef,
    name: u64,
}

/// What a listing handed to a worker was: results indexed like it are still valid while `index` is the same; they
/// are up to date while `content` is too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ListingStamp {
    pub index: IndexStamp,
    pub content: u64,
}
