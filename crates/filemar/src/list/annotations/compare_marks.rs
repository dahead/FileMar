//! The compare marks of "Compare the two lists": which items differ from the other list's folder, made from one
//! listing (kept while its item indices mean the shown items), the byte comparison's progress and which marked
//! items the compare chips show.

use crate::list::Effects;
use filemar_fs::compare::{self, CompareCounts, CompareMark};
use filemar_fs::listing::{ItemVec, SortKey};
use filemar_view::core::{IndexStamp, ListingStamp, Shown};

/// The compare marks of a list and the listing they were computed from.
#[derive(Default)]
pub(in crate::list) struct CompareMarks {
    marks: Option<(ListingStamp, ItemVec<CompareMark>)>,
    /// Content mode: files compared byte by byte so far, of how many.
    progress: Option<(usize, usize)>,
    /// Which marked items are shown (the compare chips).
    show: CompareShow,
    /// Totals before `show` hid items (`None` while it hides nothing).
    filtered: Option<CompareCounts>,
    /// Bumped whenever marks or progress change (status bar, bars).
    version: u64,
}

/// The marks the compare chips filter by, in chip order.
pub(crate) const FILTER_MARKS: [CompareMark; 4] =
    [CompareMark::OnlyHere, CompareMark::Newer, CompareMark::Older, CompareMark::Different];

/// Which items a list shows while comparing: with marks chosen only those, and without same items when asked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CompareShow {
    /// Chosen marks, by index in [`FILTER_MARKS`] (none chosen: every mark).
    pub(crate) only: [bool; 4],
    pub(crate) hide_same: bool,
}

impl CompareShow {
    pub(crate) fn is_active(self) -> bool {
        self.hide_same || self.only.contains(&true)
    }

    /// Items without a mark (added after the comparison) stay shown until the next one.
    fn keeps(self, mark: Option<CompareMark>) -> bool {
        let chosen = self.only.contains(&true);
        match mark {
            None => true,
            Some(CompareMark::Same) => !self.hide_same && !chosen,
            Some(m) => !chosen || FILTER_MARKS.iter().zip(self.only).any(|(&k, on)| on && k == m),
        }
    }
}

impl CompareMarks {
    /// The marks while `now` is the index stamp they were made for (a change in place keeps them until new marks
    /// arrive, so nothing flickers; another folder or a re-read with other names drops them).
    pub(in crate::list) fn valid(&self, now: IndexStamp) -> Option<&ItemVec<CompareMark>> {
        let (made, marks) = self.marks.as_ref()?;
        (made.index == now).then_some(marks)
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

    /// `(done, total)` of a running byte comparison.
    pub(in crate::list) fn progress(&self) -> Option<(usize, usize)> {
        self.progress
    }

    /// How far the byte comparison is (`None` when it is not running); returns whether that changed.
    pub(super) fn set_progress(&mut self, progress: Option<(usize, usize)>) -> Effects {
        if self.progress == progress {
            return Effects::NONE;
        }
        self.progress = progress;
        self.version += 1;
        Effects::NOTIFY
    }

    /// Part of building the shown items: drops what the chips hide from `shown`'s order, counting the marks before.
    /// The shown order is changed only while the chips filter.
    pub(in crate::list) fn filter(&mut self, now: IndexStamp, shown: &mut Shown) {
        self.filtered = None;
        let show = self.show;
        if !show.is_active() {
            return;
        }
        let Some((_, marks)) = self.marks.as_ref().filter(|(made, _)| made.index == now) else { return };
        self.filtered = Some(compare::counts(marks, shown.view()));
        shown.view_mut().retain(|&i| show.keeps(marks.get(i).copied()));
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
