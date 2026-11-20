//! "Select duplicates" in a compare view: per duplicate group, the file a rule keeps (core
//! `compare_files::kept`, among the group's files the list shows, in its order; times as the list shows them)
//! stays unselected and every other one is selected, ready for Delete, Cut, Move to… or "Replace with hard links".

use super::FileList;
use filemar_core::compare_files::{Candidate, Keep, kept};
use gpui::Context;

impl FileList {
    /// The shown compare view has a duplicate group.
    pub fn has_duplicate_groups(&self) -> bool {
        self.compare_result().is_some_and(|r| !r.groups.is_empty())
    }

    /// Selects every duplicate but the one `rule` keeps per group; the cursor goes to the first selected item.
    pub fn select_duplicates(&mut self, rule: Keep, cx: &mut Context<Self>) {
        let Some(result) = self.compare_result() else { return };
        // The list's position of each item (items the filter hides take no part).
        let mut rank = vec![u32::MAX; self.listing.len()];
        for (position, &item) in self.view.iter().enumerate() {
            if let Some(slot) = rank.get_mut(item as usize) {
                *slot = position as u32;
            }
        }
        let mut selected: Vec<u32> = Vec::new();
        let mut members: Vec<u32> = Vec::new();
        for group in &result.groups {
            members.clear();
            members
                .extend(group.files.iter().copied().filter(|&i| rank.get(i as usize).is_some_and(|&r| r != u32::MAX)));
            members.sort_unstable_by_key(|&i| rank[i as usize]);
            let candidates: Vec<Candidate<'_>> = members
                .iter()
                .map(|&i| Candidate {
                    path: &result.files[i as usize].path,
                    modified: self.listing.item(i as usize).modified,
                })
                .collect();
            if let Some(keep) = kept(rule, &candidates) {
                selected.extend(members.iter().enumerate().filter(|&(k, _)| k != keep).map(|(_, &i)| i));
            }
        }
        self.sel.clear();
        for &item in &selected {
            self.sel.set(item, true);
        }
        if let Some(first) = selected.iter().copied().min_by_key(|&i| rank[i as usize]) {
            self.sel.cursor = Some(first);
            self.scroll.to_item = Some(first);
        }
        // Feedback where the user looks: how many were selected.
        self.show_message(filemar_core::tn!("compare.n_duplicates_selected", selected.len()), false, cx);
    }
}
