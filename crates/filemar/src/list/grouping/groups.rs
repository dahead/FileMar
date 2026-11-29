//! The list's side of "Group by": grouping the freshly built shown order with what other parts own (the tag masks,
//! the compare view's duplicate marks) and the group headers' texts.

use crate::icons::Icons;
use crate::list::FileList;
use filemar_fs::listing::{GroupBy, GroupLabel, ItemVec};
use filemar_i18n::t;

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

    /// The text of a group header: its fixed name, a tag's name, a duplicate group's title or an extension's type.
    pub(in crate::list) fn group_label(&self, label: GroupLabel, icons: &mut Icons, text: &mut String) {
        match label {
            GroupLabel::Text(label) => text.push_str(t(label)),
            GroupLabel::Tag(pos) => text.push_str(self.annotations.tags().name(pos.into())),
            GroupLabel::Duplicate(g) => self.duplicate_group_title(g, text),
            GroupLabel::Extension(id) => {
                let ext = self.core.listing().extensions().name(id);
                match icons.type_name(ext, false) {
                    Some(name) => text.push_str(name),
                    None => crate::list::details::type_fallback(ext, false, text),
                }
            }
        }
    }
}
