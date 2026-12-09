//! The batches of a folder read and its end: a first read streams its items in (sorted with each batch up to
//! [`SORT_EACH_BATCH`] items), a re-read replaces the items on screen when complete, and the end of either restores
//! what waits for the items (the selection to reselect, the scroll position, a refresh for changes that came during
//! the read).

use super::state::Browsing;
use crate::list::loader::{Loader, Msg, Sorting};
use crate::list::{FileList, ListEvent};
use filemar_fs::path::Place;
use filemar_view::columns::Needs;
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
                Msg::Complete { listing, order, sorting } => {
                    let _span = filemar_ui_base::trace::span_n("listing replaced", listing.len());
                    let old = self.set_listing(std::sync::Arc::new(listing));
                    for note in self.browsing.loader_mut().map(Loader::take_held).unwrap_or_default() {
                        self.annotations.take_note(note);
                    }
                    // The worker sorted without the calculated folder sizes.
                    let sizes = self.annotations.replaced(&old, self.core.content_mut());
                    self.rename.follow(self.core.listing());
                    self.core.content_mut().reset_names();
                    *self.core.shown_mut().order_mut() = order;
                    let len = self.core.listing().len();
                    self.core.sel_mut().reset(len);
                    let now = Sorting { order: self.core.shown().sort(), folders: self.core.shown().folders() };
                    // The worker sorted without the list's facts (search hits, media facts, tags, marks) too.
                    let facts = self.sorted_by_needing(Needs::FACTS);
                    if sorting != now || facts || (sizes && self.sorted_by_needing(Needs::FOLDER_SIZES)) {
                        self.resort();
                    } else {
                        self.rebuild_view();
                    }
                    changed = true;
                }
                Msg::Settled(place) => {
                    // The read found out whether `backup.zip` is an archive or a real folder (watched then).
                    self.core.set_place(Some(place.clone()));
                    cx.emit(ListEvent::Shown(place));
                    if !self.finding.in_search() {
                        self.watch_folder(cx);
                    }
                    self.fetch_disk_space(cx);
                }
                // A re-read keeps the old items on screen until its listing comes: what belongs to the new items
                // waits for it.
                Msg::Note(note) => match held(&mut self.browsing) {
                    Some(loader) => loader.hold(note),
                    None => self.annotations.take_note(note),
                },
                Msg::NeedsLogin => {
                    if let Some(Place::Remote(folder)) = self.core.place() {
                        cx.emit(ListEvent::NeedsLogin(folder.clone()));
                    }
                }
                Msg::Done(result) => {
                    done = Some(result);
                    break;
                }
            }
        }
        if let Some(result) = done {
            filemar_ui_base::trace::end(filemar_ui_base::trace::Stretch::Refresh);
            let sort_again = self.browsing.finish(result);
            super::budget::check(cx);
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

/// The running re-read, which holds what comes before its listing (its [`ReadNote`]s) until the
/// listing replaces the items on screen; `None` for a first read, whose items are the ones shown.
fn held(browsing: &mut Browsing) -> Option<&mut Loader> {
    let reloading = browsing.is_reloading();
    browsing.loader_mut().filter(|_| reloading)
}
