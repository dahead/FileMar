//! "Select duplicates" in a compare view: per duplicate group, the file a rule keeps (core
//! `compare_files::kept`, among the group's files the list shows, in its order; times as the list shows them)
//! stays unselected and every other one is selected, ready for Delete, Cut, Move to… or "Replace with hard links"
//! (each selected file becomes a name of its group's first unselected file in the list's order).

use super::FileList;
use filemar_core::compare_files::{Candidate, Keep, LinkPair, kept};
use filemar_core::listing::ItemIx;
use gpui::Context;

impl FileList {
    /// The selected items can be deleted, cut and moved: they lie in a writable folder, or in a compare view (whose
    /// items are files with real paths).
    pub fn items_removable(&self) -> bool {
        self.core.items_removable()
    }

    /// The shown compare view has a duplicate group.
    pub fn has_duplicate_groups(&self) -> bool {
        self.compare_result().is_some_and(|r| !r.groups.is_empty())
    }

    /// Selects every duplicate but the one `rule` keeps per group; the cursor goes to the first selected item.
    pub fn select_duplicates(&mut self, rule: Keep, cx: &mut Context<Self>) {
        let Some(result) = self.compare_result() else { return };
        let rank = self.ranks();
        let mut selected: Vec<ItemIx> = Vec::new();
        let mut members: Vec<ItemIx> = Vec::new();
        for group in &result.groups {
            members.clear();
            // The duplicates view lists the result's files in order: file `i` is item `i`.
            let files = group.files.iter().map(|&i| ItemIx::new(i));
            members.extend(files.filter(|&i| rank.get(i.as_usize()).is_some_and(|&r| r != u32::MAX)));
            members.sort_unstable_by_key(|&i| rank[i.as_usize()]);
            let candidates: Vec<Candidate<'_>> = members
                .iter()
                .map(|&i| Candidate {
                    path: &result.files[i.as_usize()].path,
                    modified: self.core.listing.item(i).modified,
                })
                .collect();
            if let Some(keep) = kept(rule, &candidates) {
                selected.extend(members.iter().enumerate().filter(|&(k, _)| k != keep).map(|(_, &i)| i));
            }
        }
        self.core.sel.clear();
        for &item in &selected {
            self.core.sel.set(item, true);
        }
        if let Some(first) = selected.iter().copied().min_by_key(|&i| rank[i.as_usize()]) {
            self.core.sel.cursor = Some(first);
            self.core.scroll.to_item = Some(first);
        }
        // Feedback where the user looks: how many were selected.
        self.show_message(filemar_core::tn!("compare.n_duplicates_selected", selected.len()), false, cx);
    }

    /// "Replace with hard links": each selected file the list shows, with its group's first unselected shown file
    /// as the one it becomes a name of, and both as they were compared; and how many selected files have no such
    /// file (their whole group is selected).
    pub fn hard_link_pairs(&self) -> (Vec<LinkPair>, usize) {
        let Some(result) = self.compare_result() else { return (Vec::new(), 0) };
        let rank = self.ranks();
        let (mut pairs, mut alone) = (Vec::new(), 0);
        for group in &result.groups {
            let files = group.files.iter().map(|&i| ItemIx::new(i));
            let mut members: Vec<ItemIx> =
                files.filter(|&i| rank.get(i.as_usize()).is_some_and(|&r| r != u32::MAX)).collect();
            members.sort_unstable_by_key(|&i| rank[i.as_usize()]);
            let (chosen, rest): (Vec<ItemIx>, Vec<ItemIx>) =
                members.iter().partition(|&&i| self.core.sel.is_selected(i));
            let Some(&keep) = rest.first() else {
                alone += chosen.len();
                continue;
            };
            let kept = &result.files[keep.as_usize()];
            pairs.extend(chosen.iter().map(|&i| {
                let file = &result.files[i.as_usize()];
                LinkPair {
                    duplicate: file.path.clone(),
                    kept: kept.path.clone(),
                    size: group.size,
                    modified: [file.modified, kept.modified],
                }
            }));
        }
        (pairs, alone)
    }

    /// The list's position of each item; items the filter hides have none (`u32::MAX`) and take no part.
    fn ranks(&self) -> Vec<u32> {
        let mut rank = vec![u32::MAX; self.core.listing.len()];
        for (position, &item) in self.core.view().iter().enumerate() {
            if let Some(slot) = rank.get_mut(item.as_usize()) {
                *slot = position as u32;
            }
        }
        rank
    }
}
