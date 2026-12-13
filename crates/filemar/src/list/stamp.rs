//! What the window's bars show of a list, folded into one number ([`FileList::chrome_stamp`]). The window builds its
//! bars again (cached views) only when it changes – not for a hovered row, a scroll step, a new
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
        let (core, shown) = (&self.core, self.core.shown());
        (core.content().index_stamp(), shown.version(), shown.view().len(), core.sel().version(), core.deep().version)
            .hash(&mut h);
        (shown.visibility(), core.mode(), shown.sort(), self.is_loading(), self.classic_look().zoom).hash(&mut h);
        self.browsing.stamp(&mut h);
        self.annotations.stamp(&mut h);
        self.finding.stamp(&mut h);
        self.grouping.stamp(&mut h);
        self.rename.stamp(&mut h);
        self.ahead.stamp(&mut h);
        self.folder_view_state().hash(&mut h);
        self.read_view(views, |v, vcx| v.hash_status(vcx, &mut h));
        self.view_filter_matches(views).hash(&mut h);
        h.finish()
    }
}
