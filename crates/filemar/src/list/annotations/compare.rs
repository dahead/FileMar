//! Compare marks of the two lists (View → Compare the two lists): a colored bar and a symbol on the icon at each
//! item that differs from the other list's folder, items that are the same faded, totals in the status bar, and
//! "Select differences".

use super::compare_marks::CompareShow;
use crate::list::FileList;
use filemar_fs::compare::{CompareCounts, CompareMark};
use filemar_fs::listing::{ItemIx, ItemVec};
use filemar_view::core::ListingStamp;

impl FileList {
    /// Sets (or with `None` removes, which also shows every item again) the compare marks, computed from the
    /// listing `stamp` describes.
    pub(crate) fn set_compare(
        &mut self,
        marks: Option<(ListingStamp, ItemVec<CompareMark>)>,
        cx: &mut gpui::Context<Self>,
    ) {
        let filtering = self.annotations.compare_mut().set(marks);
        if self.core.shown().sort().key == filemar_fs::listing::SortKey::Compare {
            self.resort();
        } else if filtering {
            self.rebuild_view();
        }
        cx.notify();
    }

    pub(crate) fn compare_show(&self) -> CompareShow {
        self.annotations.compare().show()
    }

    /// Shows only the items `show` keeps (the compare chips).
    pub(crate) fn set_compare_show(&mut self, show: CompareShow, cx: &mut gpui::Context<Self>) {
        if self.annotations.compare_mut().set_show(show) {
            self.rebuild_view();
            cx.notify();
        }
    }

    /// Totals of the marks over the shown items, for the compare chips.
    pub(crate) fn compare_totals(&self) -> Option<CompareCounts> {
        self.compare_counts()
    }

    /// `(done, total)` of a running byte comparison.
    pub(crate) fn compare_progress(&self) -> Option<(usize, usize)> {
        self.annotations.compare().progress()
    }

    /// Shows how far the byte comparison is (`None` when it is not running).
    pub(crate) fn set_compare_progress(&mut self, progress: Option<(usize, usize)>, cx: &mut gpui::Context<Self>) {
        if self.annotations.compare_mut().set_progress(progress) {
            cx.notify();
        }
    }

    /// The shown folder when its files can be read directly (not in an archive, a virtual folder or search
    /// results): what the folder watcher and the byte comparison work on.
    pub(crate) fn plain_folder(&self) -> Option<&filemar_fs::path::LocalPath> {
        self.core.place().local_folder().filter(|_| !self.finding.in_search())
    }

    /// The marks, while their item indices still mean the shown items.
    fn marks(&self) -> Option<&ItemVec<CompareMark>> {
        self.annotations.compare().valid(self.core.content().index_stamp())
    }

    pub(crate) fn is_comparing(&self) -> bool {
        self.marks().is_some()
    }

    /// Selects the next (`forward`) or previous shown item that differs from the other list, counted from the cursor
    /// (from the start or end without one), and scrolls it into view; says so in the status bar when there is none.
    pub(crate) fn go_to_difference(&mut self, forward: bool, cx: &mut gpui::Context<Self>) {
        let Some(marks) = self.marks() else { return };
        let differs = |r: &usize| marks.get(self.core.shown().view()[*r]).is_some_and(|&k| k != CompareMark::Same);
        let at = self.core.sel().cursor().and_then(|item| filemar_fs::listing::row_of(self.core.shown().view(), item));
        let found = if forward {
            (at.map_or(0, |r| r + 1)..self.core.shown().view().len()).find(differs)
        } else {
            (0..at.unwrap_or(self.core.shown().view().len())).rev().find(differs)
        };
        match found {
            Some(row) => {
                let item = self.core.shown().view()[row];
                self.core.sel_mut().select_only(item);
                self.core.viewport_mut().scroll_mut().to_item = Some(item);
                self.core.viewport_mut().set_keyboard_focus(true);
                cx.notify();
            }
            None => self.show_message(filemar_i18n::t("list.no_more_differences").to_owned(), false, cx),
        }
    }

    /// This folder's subfolder called `name` (the case as the platform's paths compare), for navigating together.
    pub(crate) fn subfolder_named(&self, name: &str, case: filemar_fs::path::PathCase) -> Option<std::path::PathBuf> {
        let l = self.core.listing();
        let i = l.ixs().find(|&i| l[i].is_dir() && !l[i].is_removed() && case.eq(l.name(i), name))?;
        Some(self.core.folder().join(l.os_name(i)))
    }

    /// Paths of the shown items worth copying to the other side (only here, newer, different).
    pub(crate) fn difference_paths(&self) -> Vec<std::path::PathBuf> {
        let Some(marks) = self.marks() else { return Vec::new() };
        let differs = |i: &ItemIx| marks.get(*i).is_some_and(|k| k.differs());
        self.core.shown().view().iter().copied().filter(differs).map(|i| self.item_path(i)).collect()
    }

    /// Selects the items that are only here, newer or different (the ones to copy to the other list).
    pub(crate) fn select_differences(&mut self, cx: &mut gpui::Context<Self>) {
        let Some(marks) = self.marks() else { return };
        let items: Vec<ItemIx> =
            self.core.shown().view().iter().copied().filter(|&i| marks.get(i).is_some_and(|k| k.differs())).collect();
        self.core.sel_mut().clear();
        for item in items {
            self.core.sel_mut().set(item, true);
        }
        cx.notify();
    }

    /// "Compare: 2 only here · 1 newer" for the status bar, or "Compare: same contents".
    pub(in crate::list) fn compare_summary(&self, out: &mut String) {
        let progress = self
            .annotations
            .compare()
            .progress()
            .map(|(done, total)| filemar_i18n::tf!("list.compare_contents", done, total));
        let Some(c) = self.compare_counts() else {
            if let Some(progress) = progress {
                out.push_str(&filemar_i18n::tf!("list.compare", progress));
            }
            return;
        };
        let parts = [
            (c.only_here, filemar_i18n::tf!("list.only_here", c.only_here)),
            (c.newer, filemar_i18n::tf!("list.newer", c.newer)),
            (c.older, filemar_i18n::tf!("list.older", c.older)),
            (c.different, filemar_i18n::tf!("list.different", c.different)),
        ];
        let mut shown: Vec<&str> = parts.iter().filter(|(n, _)| *n > 0).map(|(_, s)| s.as_str()).collect();
        shown.extend(progress.as_deref());
        if shown.is_empty() {
            out.push_str(filemar_i18n::t("list.compare_same_contents"));
        } else {
            out.push_str(&filemar_i18n::tf!("list.compare", shown.join(" · ")));
        }
    }
}
