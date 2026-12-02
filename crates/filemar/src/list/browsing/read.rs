//! The batches of a folder read and its end: a first read streams its items in (sorted with each batch up to
//! [`SORT_EACH_BATCH`] items), a re-read replaces the items on screen when complete, and the end of either restores
//! what waits for the items (the selection to reselect, the scroll position, a refresh for changes that came during
//! the read).

use super::state::Browsing;
use crate::list::loader::{Loader, Msg};
use crate::list::{FileList, ListEvent};
use filemar_fs::listing;
use gpui::Context;

/// Up to this many items the order is re-sorted with every streamed batch; larger folders show the batches in
/// arrival order and sort once at the end (a few ms instead of one sort per batch).
const SORT_EACH_BATCH: usize = 4096;

impl FileList {
    /// Takes streamed batches of the folder read; returns whether anything changed.
    pub(in crate::list) fn receive_listing(&mut self, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        let mut done = None;
        while let Some(msg) = self.browsing.poll() {
            match msg {
                Msg::Batch(batch) => {
                    let start = self.core.listing().len();
                    self.listing_mut().append(batch);
                    self.core.content_mut().reset_names();
                    let p = self.core.parts();
                    p.shown.order_mut().extend(p.content.listing().ixs().skip(start));
                    p.sel.resize(p.content.listing().len());
                    changed = true;
                }
                Msg::Complete { listing, order, sort, folders } => {
                    let _span = filemar_ui_base::trace::span_n("listing replaced", listing.len());
                    let old = self.set_listing(std::sync::Arc::new(listing));
                    if let Some(paths) = self.browsing.loader_mut().and_then(Loader::take_paths) {
                        self.annotations.virtual_items_mut().set_paths(paths);
                    }
                    if let Some(entries) = self.browsing.loader_mut().and_then(Loader::take_trash) {
                        self.annotations.virtual_items_mut().set_trash(entries);
                    }
                    if let Some((result, shown)) = self.browsing.loader_mut().and_then(Loader::take_compared) {
                        self.annotations.compared_mut().set(result, shown);
                    }
                    // The worker sorted without the calculated folder sizes.
                    let sizes = self.annotations.replaced(&old, self.core.content_mut());
                    self.rename.follow(self.core.listing());
                    self.core.content_mut().reset_names();
                    *self.core.shown_mut().order_mut() = order;
                    let len = self.core.listing().len();
                    self.core.sel_mut().reset(len);
                    let (sort_now, folders_now) = (self.core.shown().sort(), self.core.shown().folders());
                    let resort = sort != sort_now || folders != folders_now;
                    if resort || (sizes && self.core.shown().sort().key == listing::SortKey::Size) {
                        let p = self.core.parts();
                        listing::sort_indices(p.content.listing(), p.shown.order_mut(), sort_now, folders_now);
                    }
                    self.rebuild_view();
                    changed = true;
                }
                Msg::Labels(labels) => self.annotations.places_mut().set_labels(labels),
                // Like the paths below: the old entries stay with the old items until the new listing comes.
                Msg::Trash(entries) => match held(&mut self.browsing) {
                    Some(loader) => loader.hold_trash(entries),
                    None => self.annotations.virtual_items_mut().set_trash(entries),
                },
                // A re-read keeps the old items on screen until its listing comes: the paths wait for it.
                Msg::Tagged(paths) => match held(&mut self.browsing) {
                    Some(loader) => loader.hold_paths(paths),
                    None => self.annotations.virtual_items_mut().set_paths(paths),
                },
                // Its indices are the re-read's items: they wait for its listing like the paths.
                Msg::Compared(result, shown) => match held(&mut self.browsing) {
                    Some(loader) => loader.hold_compared(result, shown),
                    None => self.annotations.compared_mut().set(result, shown),
                },
                Msg::NeedsLogin => cx.emit(ListEvent::NeedsLogin(self.core.folder().to_path_buf())),
                Msg::Done(result) => {
                    done = Some(result);
                    break;
                }
            }
        }
        if let Some(result) = done {
            filemar_ui_base::trace::end("refresh");
            let sort_again = self.browsing.finish(result);
            super::budget::check(cx);
            if crate::archive::looks_archived(self.core.folder()) {
                // The read found out whether `backup.zip` is an archive or a real folder (watched then); the tab
                // parses its path again when told.
                if self.core.reparse_folder(&crate::archive::LearnedFolders) {
                    cx.emit(ListEvent::Shown(self.core.folder().to_path_buf()));
                }
                if !self.finding.in_search() {
                    self.watch_folder(cx);
                }
            }
            if sort_again {
                self.resort();
            }
            self.update_colors(cx);
            if self.browsing.error().is_none() {
                self.read_all_tags(cx);
            }
            if let Some(to) = self.core.viewport_mut().scroll_mut().after_load.take() {
                self.core.viewport_mut().scroll_mut().reset_to = Some(to);
            }
            self.apply_reselect(cx);
            if self.browsing.take_stale() {
                // Changes arrived during the read: read once more (keeps the items on screen).
                self.refresh(cx);
            }
            return true;
        }
        if changed {
            if self.core.listing().len() <= SORT_EACH_BATCH {
                self.resort();
            } else {
                self.rebuild_view();
            }
        }
        changed
    }
}

/// The running re-read, which holds what comes before its listing (paths, trash entries, a compare result) until the
/// listing replaces the items on screen; `None` for a first read, whose items are the ones shown.
fn held(browsing: &mut Browsing) -> Option<&mut Loader> {
    let reloading = browsing.is_reloading();
    browsing.loader_mut().filter(|_| reloading)
}
