//! The list's side of "Group by": grouping the freshly built shown order with what other parts own (the tag masks,
//! the compare view's duplicate marks). The heads' texts are the rows component's.

use crate::list::FileList;
use filemar_fs::listing::{GroupBy, GroupMarks};

impl FileList {
    /// Groups the freshly built shown order (details only).
    pub(in crate::list) fn apply_groups(&mut self) {
        if !self.grouping.start(self.core.mode()) {
            return;
        }
        let today = chrono::Local::now().date_naive();
        let (tags, duplicates);
        let marks = match self.grouping.by() {
            GroupBy::Tags => {
                tags = self.tag_masks();
                GroupMarks::Tags(&tags)
            }
            GroupBy::Duplicates => {
                duplicates = self.duplicate_marks();
                GroupMarks::Duplicates(&duplicates)
            }
            _ => GroupMarks::None,
        };
        let (folders, stamp) = (self.core.shown().folders(), self.core.content().index_stamp());
        let p = self.core.parts();
        self.grouping.group(p.content.listing(), p.shown.view_mut(), folders, today, marks, stamp);
    }
}
