//! "Select duplicates" in a compare view: per duplicate group, the file a rule keeps (core
//! `compare::kept`, among the group's files the list shows, in its order; times as the list shows them)
//! stays unselected and every other one is selected, ready for Delete, Cut, Move to… or "Replace with hard links"
//! (each selected file becomes a name of its group's first unselected file in the list's order).

use super::FileList;
use filemar_fs::compare::{Candidate, Keep, LinkPair, kept};
use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_fs::path::Place;
use filemar_ui_base::notice::Notice;
use gpui::Context;

impl FileList {
    /// The selected items can be deleted, cut and moved: they lie in a writable folder, or in a compare view (whose
    /// items are files with real paths).
    pub(crate) fn items_removable(&self) -> bool {
        self.core.place().is_some_and(Place::items_removable)
    }

    /// The shown compare view has a duplicate group.
    pub(crate) fn has_duplicate_groups(&self) -> bool {
        self.compare_result().is_some_and(|r| !r.groups.is_empty())
    }

    /// Selects every duplicate but the one `rule` keeps per group; the cursor goes to the first selected item.
    pub(crate) fn select_duplicates(&mut self, rule: Keep, cx: &mut Context<Self>) {
        let Some(result) = self.compare_result() else { return };
        let info = self.info();
        let rank = self.ranks();
        let mut selected: Vec<ItemIx> = Vec::new();
        let mut members: Vec<ItemIx> = Vec::new();
        for group in &result.groups {
            members.clear();
            let files = group.files.iter().map(|&f| info.compared_item(&self.core, f));
            members.extend(files.filter(|&i| shown(&rank, i)));
            members.sort_unstable_by_key(|&i| rank[i]);
            let candidates: Vec<Candidate<'_>> = members
                .iter()
                .map(|&i| Candidate {
                    path: &result.files[i.as_usize()].path,
                    modified: self.core.listing().item(i).modified,
                })
                .collect();
            if let Some(keep) = kept(rule, &candidates) {
                selected.extend(members.iter().enumerate().filter(|&(k, _)| k != keep).map(|(_, &i)| i));
            }
        }
        self.core.sel_mut().select_exactly(selected.iter().copied());
        if let Some(first) = selected.iter().copied().min_by_key(|&i| rank[i]) {
            self.core.sel_mut().set_cursor(Some(first));
            self.core.viewport_mut().scroll_mut().to_item = Some(first);
        }
        // Feedback where the user looks: how many were selected.
        self.show_message(Notice::info(filemar_i18n::tn!("compare.n_duplicates_selected", selected.len())), cx);
    }

    /// "Replace with hard links": each selected file the list shows, with its group's first unselected shown file
    /// as the one it becomes a name of, and both as they were compared; and how many selected files have no such
    /// file (their whole group is selected).
    pub(crate) fn hard_link_pairs(&self) -> (Vec<LinkPair>, usize) {
        let Some(result) = self.compare_result() else { return (Vec::new(), 0) };
        let info = self.info();
        let rank = self.ranks();
        let (mut pairs, mut alone) = (Vec::new(), 0);
        for group in &result.groups {
            let files = group.files.iter().map(|&f| info.compared_item(&self.core, f));
            let mut members: Vec<ItemIx> = files.filter(|&i| shown(&rank, i)).collect();
            members.sort_unstable_by_key(|&i| rank[i]);
            let (chosen, rest): (Vec<ItemIx>, Vec<ItemIx>) =
                members.iter().partition(|&&i| self.core.sel().is_selected(i));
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
                    duplicate_modified: file.modified,
                    kept_modified: kept.modified,
                }
            }));
        }
        (pairs, alone)
    }

    /// The list's position of each item; items the filter hides have none and take no part.
    fn ranks(&self) -> ItemVec<Option<u32>> {
        let mut rank = ItemVec::filled(self.core.listing().len(), None);
        for (position, &item) in self.core.shown().view().iter().enumerate() {
            if let Some(slot) = rank.get_mut(item) {
                *slot = Some(position as u32);
            }
        }
        rank
    }
}

/// Whether item `i` has a position in the list (`rank` from `FileList::ranks`).
fn shown(rank: &ItemVec<Option<u32>>, i: ItemIx) -> bool {
    rank.get(i).is_some_and(Option::is_some)
}
