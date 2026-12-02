//! What the window's bars show of a list, folded into one number ([`FileList::chrome_stamp`]). The window builds its
//! bars again (cached views, `app/parts.rs`) only when it changes – not for a hovered row, a scroll step, a new
//! thumbnail or an animation frame of the list, which repaint the list alone.

use super::FileList;
use crate::list::view_states::ViewStates;
use std::hash::{Hash, Hasher};

impl FileList {
    /// Changes whenever something the title bar, navigation bar, command bar, chips or status bar read from this
    /// list changes: shown items, selection, loading, messages, free space, view, sort, grouping, search box,
    /// search results, compare marks, renaming, the timeline's unit. Constant time: no walk over the items.
    pub(in crate::list) fn chrome_stamp(&self, views: &ViewStates) -> u64 {
        let mut h = std::hash::DefaultHasher::new();
        (
            self.core.content().index_stamp(),
            self.core.shown().version(),
            self.core.shown().view().len(),
            self.core.sel().version(),
            self.core.deep().version,
            self.annotations.compare().version(),
        )
            .hash(&mut h);
        let b = &self.browsing;
        (self.is_loading(), b.is_reloading(), b.is_stale(), self.rename.is_open(), self.core.shown().show_hidden())
            .hash(&mut h);
        (
            self.core.mode(),
            self.classic_look().zoom,
            self.core.shown().sort(),
            self.grouping.by(),
            b.error(),
            b.message(),
        )
            .hash(&mut h);
        self.folder_view_state().hash(&mut h);
        b.disk().map(|d| (d.total, d.free)).hash(&mut h);
        self.read_view(views, |v, vcx| v.hash_status(vcx, &mut h));
        self.finding.find().stamp().hash(&mut h);
        self.view_filter_matches(views).hash(&mut h);
        self.finding.results().map(super::finding::Results::stamp).hash(&mut h);
        h.finish()
    }
}
