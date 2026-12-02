//! The view of all items carrying a tag (`::Tag:Red`, opened from the navigation pane's Tags section): the loader
//! lists them from the tag index, checked against their files, with their real paths by item index. Like search
//! results they lie in many folders (the Folder column); nothing can be created or pasted in the view, but its
//! items can be opened, copied and tagged or untagged (untagged items leave the view when it is read again).

use super::FileList;
use filemar_fs::listing::ItemIx;

impl FileList {
    /// The list shows the items carrying a tag.
    pub(crate) fn in_tag_view(&self) -> bool {
        *self.core.place().kind() == filemar_fs::path::PlaceKind::Tag
    }

    /// The selected items' tags can be changed: in a real folder, and in a tag view (its items' paths are real).
    pub(crate) fn tags_writable(&self) -> bool {
        self.place_kind().items_local() || self.in_tag_view() || self.in_saved_search()
    }

    /// The real paths of every item of a tag view (its tags are read from them).
    pub(super) fn all_tagged_items(&self) -> Vec<ItemIx> {
        self.core.listing().ixs().take(self.annotations.virtual_items().path_count()).collect()
    }
}
