//! The list's own changes of its items (through the core's operations): taking them out with what names an item
//! by its bare number, and handing them to workers with their stamp.

use super::FileList;
use filemar_fs::listing::Listing;
use filemar_view::core::{Items, ListingStamp};
use std::sync::Arc;

impl FileList {
    /// Takes the items out with their order and selection (into the folder cache), leaving none.
    pub(super) fn take_items(&mut self) -> Items {
        self.forget_item_numbers();
        self.core.take_items()
    }

    /// Empties the items, their order and the selection, giving their memory back.
    pub(super) fn drop_items(&mut self) {
        self.forget_item_numbers();
        self.core.clear_items();
    }

    /// What names an item by its bare number goes when the items do: the rename in progress and the item to scroll
    /// to in the next paint (a search, a read from scratch or a saved search that is gone would leave them naming
    /// other items or none).
    fn forget_item_numbers(&mut self) {
        self.rename.end();
        self.core.viewport_mut().scroll_mut().to_item = None;
    }

    /// Shared handle of the items for a worker, with what they are: (folder load, index epoch, content version).
    pub(crate) fn listing_handle(&self) -> (Arc<Listing>, ListingStamp) {
        (self.core.content().shared(), self.listing_stamp())
    }

    pub(crate) fn listing_stamp(&self) -> ListingStamp {
        self.core.content().listing_stamp()
    }

    /// Results made from the listing of `stamp` may be applied (`core::Content::accepts`).
    pub(crate) fn accepts(&self, stamp: ListingStamp) -> bool {
        self.core.content().accepts(stamp.index)
    }
}
