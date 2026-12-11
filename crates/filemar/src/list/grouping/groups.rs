//! The list's side of "Group by": grouping the freshly built shown order with what other parts own (the tag sets,
//! the compare view's duplicate marks). The heads' texts are the rows component's.

use crate::list::FileList;
use filemar_fs::listing::{GroupBy, GroupMarks, ItemIx};

impl FileList {
    /// Groups `view`, the freshly built shown order (the classic views only), before it is shown; the items of
    /// collapsed groups leave it.
    pub(in crate::list) fn apply_groups(&mut self, view: &mut Vec<ItemIx>) {
        if !self.grouping.start(self.core.mode()) {
            return;
        }
        let today = chrono::Local::now().date_naive();
        let (tags, duplicates);
        let marks = match self.grouping.by() {
            GroupBy::Tags => {
                tags = self.tag_sets();
                GroupMarks::Tags(&tags)
            }
            GroupBy::Duplicates => {
                duplicates = self.duplicate_marks();
                GroupMarks::Duplicates(&duplicates)
            }
            _ => GroupMarks::None,
        };
        let (folders, stamp) = (self.core.shown().folders(), self.core.content().index_stamp());
        self.grouping.group(self.core.listing(), view, folders, today, marks, stamp);
    }
}
