//! The list's own changes of its items (through `core::Content`): taking them out with what names an item by
//! its bare number, and handing them to workers with their stamp.

use super::FileList;
use filemar_fs::listing::Listing;
use filemar_view::core::ListingStamp;
use std::sync::Arc;

impl FileList {
    /// The items for a change in place (watcher changes, new batches, sizes): indices keep their meaning. Copies the
    /// listing only while a worker still reads the old one.
    pub(super) fn listing_mut(&mut self) -> &mut Listing {
        self.core.content_mut().listing_mut()
    }

    /// Replaces the items and returns the old ones.
    pub(super) fn set_listing(&mut self, listing: Arc<Listing>) -> Arc<Listing> {
        self.core.content_mut().set_listing(listing)
    }

    /// Takes the items out (into the folder cache), leaving an empty listing. What names an item by its bare number
    /// goes with them: the rename in progress and the item to scroll to in the next paint (a search, a read from
    /// scratch or a saved search that is gone would leave them naming other items or none).
    pub(super) fn take_listing(&mut self) -> Arc<Listing> {
        self.rename.end();
        self.core.viewport_mut().scroll_mut().to_item = None;
        self.set_listing(Arc::default())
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
