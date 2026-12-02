//! What happens to the list as a whole (another folder is shown), told to its parts: the list only reports the
//! event ([`FileList::lifecycle`]) and each part resets itself in its own `on_lifecycle`, instead of the list
//! resetting every part by hand at each place where it happens.

use super::FileList;

/// An event in the life of the list's items that the parts react to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::list) enum Lifecycle {
    /// Another folder is shown; what could be kept went into the folder cache already.
    FolderLeft,
}

impl FileList {
    /// Tells every part about `ev`.
    pub(in crate::list) fn lifecycle(&mut self, ev: Lifecycle) {
        self.finding.on_lifecycle(ev);
        self.annotations.on_lifecycle(ev);
        self.browsing.on_lifecycle(ev);
        self.rename.on_lifecycle(ev);
    }
}
