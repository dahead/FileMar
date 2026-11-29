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

    /// The real path of item `i` of a tag view or a compare view.
    pub(super) fn tagged_path(&self, i: ItemIx) -> Option<&filemar_fs::path::LocalPath> {
        self.info().tagged_path(&self.core, i)
    }

    /// The selected items' tags can be changed: in a real folder, and in a tag view (its items' paths are real).
    pub(crate) fn tags_writable(&self) -> bool {
        self.has_local_items() || self.in_tag_view() || self.in_saved_search()
    }

    /// The tag chip: only items carrying its tag stay in the view (items whose tags are not read yet neither).
    pub(super) fn apply_tag_filter(&mut self) {
        let Some(tag) = self.finding.find().quick().tag.as_deref() else { return };
        let bit = match self.annotations.tags().position(tag) {
            Some(pos) if pos < filemar_core::tags::MAX_SHOWN => 1u64 << pos,
            _ => 0,
        };
        let (tags, stamp) = (self.annotations.tags(), self.core.content().index_stamp());
        self.core.shown_mut().view_mut().retain(|&i| bit != 0 && tags.mask_of(i, stamp) & bit != 0);
    }

    /// The real paths of every item of a tag view (its tags are read from them).
    pub(super) fn all_tagged_items(&self) -> Vec<ItemIx> {
        self.core.listing().ixs().take(self.annotations.virtual_items().path_count()).collect()
    }
}
