//! The view of all items carrying a tag (`::Tag:Red`, opened from the navigation pane's Tags section): the loader
//! lists them from the tag index, checked against their files, with their real paths by item index. Like search
//! results they lie in many folders (the Folder column); nothing can be created or pasted in the view, but its
//! items can be opened, copied and tagged or untagged (untagged items leave the view when it is read again).

use super::FileList;
use std::path::{Path, PathBuf};

impl FileList {
    /// The list shows the items carrying a tag.
    pub fn in_tag_view(&self) -> bool {
        filemar_core::virtual_folder::tag_name(&self.folder).is_some()
    }

    /// The real path of item `i` of a tag view or a compare view.
    pub(super) fn tagged_path(&self, i: usize) -> Option<&Path> {
        let many_folders = self.in_tag_view() || self.in_compare_view();
        if self.tagged.is_empty() || !many_folders { None } else { self.tagged.get(i).map(PathBuf::as_path) }
    }

    /// The selected items' tags can be changed: in a real folder, and in a tag view (its items' paths are real).
    pub fn tags_writable(&self) -> bool {
        self.has_local_items() || self.in_tag_view()
    }

    /// The tag chip: only items carrying its tag stay in the view (items whose tags are not read yet neither).
    pub(super) fn apply_tag_filter(&mut self) {
        let Some(tag) = self.find.quick.tag.as_deref() else { return };
        let bit = match self.tag_position(tag) {
            Some(pos) if pos < filemar_core::tags::MAX_SHOWN => 1u64 << pos,
            _ => 0,
        };
        let tags = &self.tags;
        self.view.retain(|&i| bit != 0 && tags.mask_of(i) & bit != 0);
    }

    /// The tag mask of the shown item named `name` (self-test).
    pub fn bench_tag_mask(&self, name: &str) -> u64 {
        let item = self.view.iter().copied().find(|&i| self.display_name(i as usize) == name);
        item.map_or(0, |i| self.tag_mask(i))
    }

    /// The real path a tag or compare view gives the shown item named `name` (self-test).
    pub fn bench_item_path(&self, name: &str) -> Option<PathBuf> {
        let item = self.view.iter().copied().find(|&i| self.display_name(i as usize) == name)?;
        self.tagged_path(item as usize).map(Path::to_path_buf)
    }

    /// The real paths of every item of a tag view (its tags are read from them).
    pub(super) fn all_tagged_items(&self) -> Vec<u32> {
        (0..self.tagged.len().min(self.listing.len()) as u32).collect()
    }
}
