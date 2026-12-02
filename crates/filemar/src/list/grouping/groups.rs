//! The list's side of "Group by": grouping the freshly built shown order with what other parts own (the tag masks,
//! the compare view's duplicate marks). The heads' texts are the rows component's (`rows/facts.rs`).

use crate::list::FileList;
use filemar_fs::listing::{GroupBy, ItemVec};

impl FileList {
    /// Groups the freshly built shown order (details only).
    pub(in crate::list) fn apply_groups(&mut self) {
        if !self.grouping.start(self.core.mode()) {
            return;
        }
        let today = chrono::Local::now().date_naive();
        let masks = match self.grouping.by() {
            GroupBy::Tags => self.tag_masks(),
            GroupBy::Duplicates => self.duplicate_marks(),
            _ => ItemVec::new(),
        };
        let (folders, stamp) = (self.core.shown().folders(), self.core.content().index_stamp());
        let p = self.core.parts();
        self.grouping.group(p.content.listing(), p.shown.view_mut(), folders, today, &masks, stamp);
    }
}
