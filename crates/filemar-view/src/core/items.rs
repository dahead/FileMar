//! The changes of a list's items and their order through its core ([`ListCore`]). Each one takes along what
//! depends on the items – the name index, the order of all items, the shown items and the selection – so these
//! always describe the same items: the selection is as long as the items, removed items are neither selected nor
//! the cursor (it goes to the nearest item that stays), and only shown items are selected.
//! [`Content`](super::Content) and [`Shown`](super::Shown) are read-only outside the core.

use super::content::NamedRef;
use super::list_core::ListCore;
use crate::icon::Entrance;
use crate::icon::IconGeneration;
use crate::view_host::ItemIcons;
use filemar_core::settings::SortOrder;
use filemar_fs::listing::{
    Applied, Change, DuplicateEntries, FolderPlacement, ItemIx, ItemMeta, ItemVec, Listing, Selection, nearest_first,
};
use std::ffi::OsStr;
use std::sync::Arc;

/// The items of a folder taken out of the list, with the order of all items and the selection, for the folder
/// cache ([`ListCore::take_items`], [`ListCore::restore_items`]).
#[derive(Default)]
pub struct Items {
    listing: Arc<Listing>,
    order: Vec<ItemIx>,
    sel: Selection,
}

impl Items {
    /// Heap bytes the items and their order keep.
    pub fn heap_bytes(&self) -> usize {
        self.listing.heap_bytes() + self.order.capacity() * size_of::<ItemIx>()
    }
}

impl ListCore {
    /// The live item named `name`, through the name index (built on first use).
    pub fn lookup(&mut self, name: &OsStr) -> Option<ItemIx> {
        self.content.lookup(name)
    }

    /// The item `r` stands for, found again by name after a refresh renumbered the items
    /// ([`Content::resolve_named`](super::Content)).
    pub fn resolve_named(&mut self, r: &mut NamedRef) -> Option<ItemIx> {
        self.content.resolve_named(r)
    }

    /// The icon cache's generation for the requests of the shown items: a new one once other items are shown.
    pub fn icon_generation(&mut self, icons: &mut dyn ItemIcons) -> IconGeneration {
        self.content.icon_generation(icons)
    }

    /// The view painted with `entrance`: the icons held back come into view once those in view are all there. `drew`:
    /// it painted icons or pictures of the shown items; `missed`: one of them was not ready. Returns whether the next
    /// frame differs without anything arriving.
    pub fn icons_painted(&mut self, entrance: Entrance, drew: bool, missed: bool) -> bool {
        self.content.icons_painted(entrance, drew, missed);
        entrance.painted(drew, missed).moves()
    }

    /// Other items are shown from now on (navigation, a read from scratch, a search).
    pub fn new_load(&mut self) {
        self.content.new_load();
    }

    /// Another view shows the items from now on.
    pub fn new_view(&mut self) {
        self.content.new_view();
    }

    /// The folder is read again: what the views scanned of it is scanned again.
    pub fn new_refresh(&mut self) {
        self.content.new_refresh();
    }

    /// Changes the items in place, keeping every index's meaning and their number (sizes, metadata).
    pub fn edit_items<R>(&mut self, f: impl FnOnce(&mut Listing) -> R) -> R {
        let len = self.content.listing().len();
        let result = f(self.content.listing_mut());
        debug_assert_eq!(self.content.listing().len(), len, "edit_items added or took out items");
        result
    }

    /// Appends `batch` to the items (a read's batch, search hits) and returns the new items' indices; they are not
    /// in the order of all items yet ([`Self::change_order`]).
    pub fn append_items(&mut self, batch: Listing) -> impl Iterator<Item = ItemIx> + use<> {
        let start = self.content.listing().len();
        self.content.listing_mut().append(batch);
        self.content.reset_names();
        self.sel.resize(self.content.listing().len());
        self.content.listing().ixs().skip(start)
    }

    /// Replaces the items by `listing`, sorted as `order`, and returns the old ones. The cursor stays on its
    /// item, found again by name, or goes to the nearest one that is still there. Nothing is selected, and nothing
    /// shown until the shown items are built again ([`Self::set_shown`]).
    pub fn replace_items(&mut self, listing: Arc<Listing>, order: Vec<ItemIx>) -> Arc<Listing> {
        let cursor = self.sel.cursor();
        let old = self.content.set_listing(listing);
        self.content.reset_names();
        self.sel.reset(self.content.listing().len());
        if let Some(cursor) = cursor {
            let cursor = nearest_first(&self.shown.view, cursor).find_map(|i| self.content.lookup(old.os_name(i)));
            self.sel.set_cursor(cursor);
            self.sel.set_anchor(cursor);
        }
        self.shown.order = order;
        self.shown.clear_view();
        old
    }

    /// Takes the items out with their order and selection (into the folder cache), leaving none.
    pub fn take_items(&mut self) -> Items {
        let listing = self.content.set_listing(Arc::default());
        self.content.reset_names();
        self.shown.clear_view();
        let order = std::mem::take(&mut self.shown.order);
        Items { listing, order, sel: std::mem::take(&mut self.sel) }
    }

    /// Shows items taken out before ([`Self::take_items`]) again, with their order and selection. Nothing is shown
    /// until the shown items are built again.
    pub fn restore_items(&mut self, items: Items) {
        let Items { listing, order, mut sel } = items;
        self.content.set_listing(listing);
        self.content.reset_names();
        self.shown.order = order;
        self.shown.clear_view();
        sel.resize(self.content.listing().len());
        self.sel = sel;
    }

    /// Empties the items, their order and the selection, and gives their memory back.
    pub fn clear_items(&mut self) {
        drop(self.take_items());
        self.shown.view = Vec::new();
    }

    /// Unselects everything, cursor and anchor included (the items are about to be left).
    pub fn forget_selection(&mut self) {
        self.sel.reset(self.content.listing().len());
    }

    /// Merges watcher changes into the items and the order of all items (sorted by the ranks `ranks` gives for the
    /// changed items); removed items leave the selection, and the cursor goes from them to the nearest item
    /// that stays.
    pub fn apply_changes(&mut self, ranks: &dyn Fn(&Listing) -> ItemVec<u64>, changes: &[Change]) -> Applied {
        let (direction, folders) = (self.shown.sort().direction, self.shown.folders());
        let applied = self.content.apply_changes(&mut self.shown.order, ranks, direction, folders, changes);
        self.sel.resize(self.content.listing().len());
        self.leave_selection(&applied.removed);
        applied
    }

    /// Marks items removed (search hits found gone) and takes them out of the order of all items and the
    /// selection; the shown items are built again by the caller.
    pub fn remove_items(&mut self, gone: &[ItemIx]) {
        let listing = self.content.listing();
        let gone: Vec<ItemIx> = gone.iter().copied().filter(|&i| listing.contains(i)).collect();
        if gone.is_empty() {
            return;
        }
        let listing = self.content.listing_mut();
        for &i in &gone {
            listing.mark_removed(i);
        }
        self.leave_selection(&gone);
        let listing = self.content.listing();
        self.shown.order.retain(|&i| !listing.item(i).is_removed());
    }

    /// Replaces item `i` by a new one named `name` with `meta` (a search hit renamed) in its place in the order of
    /// all items, and returns the new item; `i` is removed and unselected.
    pub fn replace_item(&mut self, i: ItemIx, name: &OsStr, meta: ItemMeta) -> ItemIx {
        let listing = self.content.listing_mut();
        listing.mark_removed(i);
        let new = listing.push_os(name, meta);
        self.sel.resize(self.content.listing().len());
        self.leave_selection(&[i]);
        self.shown.order.retain(|&x| x != i);
        self.shown.order.push(new);
        new
    }

    /// Changes the order of all items (sorting, merging new items in); the shown items are built from it again by
    /// the caller.
    pub fn change_order(&mut self, f: impl FnOnce(&Listing, &mut Vec<ItemIx>)) {
        f(self.content.listing(), &mut self.shown.order);
    }

    /// Sorts by `sort` from now on; the items are sorted again by the caller.
    pub fn set_sort(&mut self, sort: SortOrder) {
        self.shown.sort = sort;
    }

    /// Places the folders so from now on; the items are sorted again by the caller.
    pub fn set_folders(&mut self, folders: FolderPlacement) {
        self.shown.folders = folders;
    }

    /// Shows hidden items or not from now on; the shown items are built again by the caller.
    pub fn set_show_hidden(&mut self, on: bool) {
        self.shown.show_hidden = on;
    }

    /// Shows the entries a folder lists a second time or not from now on; the shown items are built again by the
    /// caller.
    pub fn set_duplicates(&mut self, duplicates: DuplicateEntries) {
        self.shown.duplicates = duplicates;
    }

    /// Takes the shown items out to build them again in their storage; nothing is shown until [`Self::set_shown`].
    pub fn take_shown(&mut self) -> Vec<ItemIx> {
        self.shown.take_view()
    }

    /// Shows `view` (built from the order of all items); what is not shown leaves the selection.
    pub fn set_shown(&mut self, view: Vec<ItemIx>) {
        debug_assert!(view.iter().all(|&i| self.content.listing().contains(i)), "shown items past the end");
        self.shown.set_view(view);
        self.sel.keep_only(&self.shown.view);
    }

    /// The items `gone`, marked removed but still among the shown ones, leave the selection; the cursor goes to the
    /// nearest shown item that stays ([`Selection::leave`]).
    fn leave_selection(&mut self, gone: &[ItemIx]) {
        let listing = self.content.listing();
        self.sel.leave(gone, &self.shown.view, |i| !listing.item(i).is_removed());
    }
}
