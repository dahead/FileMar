//! What happens to the list as a whole (another folder is shown, the items are replaced from scratch, the memory
//! budget dropped them), told to its parts: the list only reports the event ([`FileList::lifecycle`]) and each part
//! resets itself in its own `on_lifecycle`, instead of the list resetting every part by hand at each place where it
//! happens.

use super::FileList;

/// An event in the life of the list's items that the parts react to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::list) enum Lifecycle {
    /// Another folder is shown; what could be kept went into the folder cache already.
    FolderLeft,
    /// The items are replaced from scratch: old indices name other items or none.
    ItemsCleared(Cleared),
    /// The memory budget dropped the items (the list is not shown and has no rename open).
    Unloaded,
}

/// Why the items were cleared.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::list) enum Cleared {
    /// The folder is read from scratch.
    Read,
    /// Search hits replace the items.
    Search,
    /// A saved search that is gone (or on a server) leaves nothing to show.
    Gone,
}

impl FileList {
    /// Tells every part about `ev`.
    pub(in crate::list) fn lifecycle(&mut self, ev: Lifecycle) {
        self.finding.on_lifecycle(ev);
        self.annotations.on_lifecycle(ev);
        self.browsing.on_lifecycle(ev);
        self.rename.on_lifecycle(ev);
    }

    /// A part still needs the items: they may not be unloaded (asked of the same parts `lifecycle` tells).
    pub(in crate::list) fn items_pinned(&self) -> bool {
        self.browsing.pins_items() || self.finding.pins_items() || self.rename.pins_items()
    }

    /// Empties the items, their shown order and the selection, and tells the parts ([`Lifecycle::ItemsCleared`]).
    pub(in crate::list) fn clear_items(&mut self, why: Cleared) {
        self.take_listing();
        self.core.content_mut().reset_names();
        self.core.shown_mut().order_mut().clear();
        self.core.shown_mut().view_mut().clear();
        self.core.sel_mut().reset(0);
        self.lifecycle(Lifecycle::ItemsCleared(why));
    }
}
