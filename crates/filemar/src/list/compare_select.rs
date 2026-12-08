//! "Select duplicates" in a compare view: per duplicate group, the file a rule keeps (core
//! `compare::kept`, among the group's files the list shows, in its order; times as the list shows them)
//! stays unselected and every other one is selected, ready for Delete, Cut, Move to… or "Replace with hard links"
//! (each selected file becomes a name of its group's first unselected file in the list's order).

use super::FileList;
use filemar_fs::compare::{Candidate, FileIx, Keep, LinkPair, kept};
use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_fs::path::{ItemAccess, Place};
use filemar_ui_base::notice::Notice;
use gpui::Context;

/// What "Replace with hard links" does.
#[derive(Default)]
pub(crate) struct HardLinkPlan {
    /// Each selected file with its group's first unselected shown file, the one it becomes a name of, both as they
    /// were compared.
    pub(crate) pairs: Vec<LinkPair>,
    /// How many selected files have no such file (their whole group is selected).
    pub(crate) alone: usize,
}

impl FileList {
    /// The selected items can be deleted, cut and moved: they lie in a writable folder, or in a compare view (whose
    /// items are files with real paths).
    pub(crate) fn items_removable(&self) -> bool {
        self.core.place().is_some_and(Place::items_removable)
    }

    /// What a transfer may do with the selected items: move them away, or only copy them.
    pub(crate) fn item_access(&self) -> ItemAccess {
        self.core.place().map_or(ItemAccess::ReadOnly, Place::item_access)
    }

    /// The shown compare view has a duplicate group.
    pub(crate) fn has_duplicate_groups(&self) -> bool {
        self.compare_result().is_some_and(|r| !r.groups.is_empty())
    }

    /// Selects every duplicate but the one `rule` keeps per group; the cursor goes to the first selected item.
    pub(crate) fn select_duplicates(&mut self, rule: Keep, cx: &mut Context<Self>) {
        let Some(compared) = self.info().compared(&self.core) else { return };
        let result = compared.result();
        let rank = self.ranks();
        let mut selected: Vec<ItemIx> = Vec::new();
        // Each shown file of a group, with its item.
        let mut members: Vec<(ItemIx, FileIx)> = Vec::new();
        for group in &result.groups {
            members.clear();
            let files = group.files.iter().map(|&f| (compared.item_of(f), f));
            members.extend(files.filter(|&(i, _)| shown(&rank, i)));
            members.sort_unstable_by_key(|&(i, _)| rank[i]);
            let candidates: Vec<Candidate<'_>> = members
                .iter()
                .map(|&(i, f)| Candidate { path: &result.file(f).path, modified: self.core.listing().item(i).modified })
                .collect();
            if let Some(keep) = kept(rule, &candidates) {
                selected.extend(members.iter().enumerate().filter(|&(k, _)| k != keep).map(|(_, &(i, _))| i));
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

    /// What "Replace with hard links" does with the selected files the list shows.
    pub(crate) fn hard_link_plan(&self) -> HardLinkPlan {
        let Some(compared) = self.info().compared(&self.core) else { return HardLinkPlan::default() };
        let result = compared.result();
        let rank = self.ranks();
        let (mut pairs, mut alone) = (Vec::new(), 0);
        for group in &result.groups {
            let files = group.files.iter().map(|&f| (compared.item_of(f), f));
            let mut members: Vec<(ItemIx, FileIx)> = files.filter(|&(i, _)| shown(&rank, i)).collect();
            members.sort_unstable_by_key(|&(i, _)| rank[i]);
            let (chosen, rest): (Vec<FileIx>, Vec<FileIx>) = {
                let (chosen, rest): (Vec<_>, Vec<_>) =
                    members.iter().partition(|&&(i, _)| self.core.sel().is_selected(i));
                (chosen.into_iter().map(|(_, f)| f).collect(), rest.into_iter().map(|(_, f)| f).collect())
            };
            let Some(&keep) = rest.first() else {
                alone += chosen.len();
                continue;
            };
            let kept = result.file(keep);
            pairs.extend(chosen.iter().map(|&f| {
                let file = result.file(f);
                LinkPair {
                    duplicate: file.path.clone(),
                    kept: kept.path.clone(),
                    size: group.size,
                    duplicate_modified: file.modified,
                    kept_modified: kept.modified,
                }
            }));
        }
        HardLinkPlan { pairs, alone }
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
