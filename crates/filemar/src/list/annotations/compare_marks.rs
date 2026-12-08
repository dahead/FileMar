//! The compare marks of "Compare the two lists": which items differ from the other list's folder, made from one
//! listing (kept while its item indices mean the shown items), the byte comparison's progress and which marked
//! items the compare chips show.

use crate::list::Effects;
use crate::list::shaping::CompareStage;
use filemar_core::step::Step;
use filemar_fs::compare::{CompareCounts, CompareMark, FilterMark, FilterMarks, Progress};
use filemar_fs::listing::{ItemIx, ItemVec, Row, Rows, SortKey, row_of};
use filemar_view::core::{IndexStamp, ListingStamp};

/// The compare marks of a list and the listing they were computed from.
#[derive(Default)]
pub(in crate::list) struct CompareMarks {
    marks: Option<(ListingStamp, ItemVec<CompareMark>)>,
    /// Content mode: files compared byte by byte so far, of how many.
    progress: Option<Progress>,
    /// Which marked items are shown (the compare chips).
    show: CompareShow,
    /// Totals before `show` hid items (`None` while it hides nothing).
    filtered: Option<CompareCounts>,
    /// Bumped whenever marks or progress change (status bar, bars).
    version: u64,
}

/// Which items a list shows while comparing: with marks chosen only those, and without same items when asked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CompareShow {
    /// Chosen marks (none chosen: every mark).
    pub(crate) only: FilterMarks,
    pub(crate) hide_same: bool,
}

impl CompareShow {
    pub(crate) fn is_active(self) -> bool {
        self.hide_same || !self.only.is_empty()
    }

    /// Items without a mark (added after the comparison) stay shown until the next one.
    pub(in crate::list) fn keeps(self, mark: Option<CompareMark>) -> bool {
        match mark.map(FilterMark::of) {
            None => true,
            // The same on both sides.
            Some(None) => !self.hide_same && self.only.is_empty(),
            Some(Some(mark)) => self.only.is_empty() || self.only.contains(mark),
        }
    }
}

/// The chip and status bar text of `count` items carrying `mark` ("3 newer").
pub(crate) fn filter_mark_label(mark: FilterMark, count: usize) -> String {
    use filemar_i18n::tf;
    match mark {
        FilterMark::OnlyHere => tf!("list.only_here", count),
        FilterMark::Newer => tf!("list.newer", count),
        FilterMark::Older => tf!("list.older", count),
        FilterMark::Different => tf!("list.different", count),
    }
}

impl CompareMarks {
    /// The marks while `now` is the index stamp they were made for (a change in place keeps them until new marks
    /// arrive, so nothing flickers; another folder or a re-read with other names drops them).
    pub(in crate::list) fn valid(&self, now: IndexStamp) -> Option<&ItemVec<CompareMark>> {
        let (made, marks) = self.marks.as_ref()?;
        (made.index == now).then_some(marks)
    }

    /// The next or previous shown item in `view` that is not the same as on the other side, counted from the row of
    /// `cursor` (from the start or the end without one). `None` past the last one, or without marks valid for `now`.
    pub(in crate::list) fn next_difference(
        &self,
        now: IndexStamp,
        view: &[ItemIx],
        cursor: Option<ItemIx>,
        step: Step,
    ) -> Option<ItemIx> {
        let marks = self.valid(now)?;
        let differs = |r: &Row| marks.get(view[*r]).is_some_and(|&k| k != CompareMark::Same);
        let at = cursor.and_then(|item| row_of(view, item));
        let end = Row::new(view.len());
        let row = match step {
            Step::Next => Rows::new(at.map_or(Row::FIRST, |r| r.forward(1)), end).find(differs),
            Step::Previous => Rows::new(Row::FIRST, at.unwrap_or(end)).rev().find(differs),
        };
        row.map(|r| view[r])
    }

    /// The shown items in `view` worth copying to the other side (only here, newer, different); none without
    /// marks valid for `now`.
    pub(in crate::list) fn differences<'a>(
        &'a self,
        now: IndexStamp,
        view: &'a [ItemIx],
    ) -> impl Iterator<Item = ItemIx> + 'a {
        let marks = self.valid(now);
        view.iter().copied().filter(move |&i| marks.and_then(|m| m.get(i)).is_some_and(|k| k.differs()))
    }

    /// Sets (or with `None` removes, which also shows every marked item again) the marks. Returns whether the chips
    /// were filtering before.
    /// Sets (or with `None` removes) the marks; the list sorts again when it is sorted by them (`sort`), else
    /// builds its items again while the chips filter.
    pub(super) fn set(&mut self, marks: Option<(ListingStamp, ItemVec<CompareMark>)>, sort: SortKey) -> Effects {
        let filtering = self.show.is_active();
        if marks.is_none() {
            self.show = CompareShow::default();
        }
        self.marks = marks;
        self.version += 1;
        if sort == SortKey::Compare { Effects::RESORT } else { Effects::when(filtering, Effects::REBUILD) }
    }

    pub(in crate::list) fn show(&self) -> CompareShow {
        self.show
    }

    /// Shows only the items `show` keeps.
    pub(super) fn set_show(&mut self, show: CompareShow) -> Effects {
        if self.show == show {
            return Effects::NONE;
        }
        self.show = show;
        self.version += 1;
        Effects::REBUILD | Effects::NOTIFY
    }

    /// How far a running byte comparison is.
    pub(in crate::list) fn progress(&self) -> Option<Progress> {
        self.progress
    }

    /// How far the byte comparison is (`None` when it is not running); returns whether that changed.
    pub(super) fn set_progress(&mut self, progress: Option<Progress>) -> Effects {
        if self.progress == progress {
            return Effects::NONE;
        }
        self.progress = progress;
        self.version += 1;
        Effects::NOTIFY
    }

    /// The chips' stage of building the shown items, while they hide something and the marks are valid for `now`.
    pub(in crate::list) fn stage(&self, now: IndexStamp) -> Option<CompareStage<'_>> {
        let marks = self.valid(now).filter(|_| self.show.is_active())?;
        Some(CompareStage { show: self.show, marks })
    }

    /// The totals the shown items were counted to before the chips hid items (`None` while they hide nothing).
    pub(in crate::list) fn set_filtered(&mut self, counts: Option<CompareCounts>) {
        self.filtered = counts;
    }

    /// The totals before the chips hid items (they show the counts of what they hide too).
    pub(in crate::list) fn filtered(&self) -> Option<CompareCounts> {
        self.filtered
    }

    /// Sort ranks of the marks by item index (empty without valid marks: sorting by them is by name).
    pub(in crate::list) fn ranks(&self, now: IndexStamp) -> ItemVec<u64> {
        self.valid(now).map(|marks| marks.iter().map(|m| u64::from(m.rank())).collect()).unwrap_or_default()
    }

    /// Changes with the marks, the chips and the progress.
    pub(in crate::list) fn version(&self) -> u64 {
        self.version
    }
}
