//! Totals of the selection and of the compare marks for the status bar and the command states, counted once per
//! change (selection, shown items, marks) instead of on every question (the part `Summaries` keeps them): with
//! everything selected in a 100,000 item folder each count walked the whole view.

use super::summaries::{CompareTotalsKey, SelectionKey};
use crate::list::FileList;
use filemar_fs::archive::ArchiveFormat;
use filemar_fs::compare::{self, CompareCounts};
use filemar_fs::path::Place;

/// What the selection holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct SelectionSummary {
    pub(crate) files: usize,
    pub(crate) folders: usize,
    /// Selected files that can be extracted.
    pub(crate) archives: usize,
    /// Total size of the selected files.
    pub(crate) bytes: u64,
}

impl SelectionSummary {
    /// Extract here / to can run in `place`: archives are selected, on this computer and not inside another
    /// archive (an archive in an archive is not unpacked from there; it ended in an error card).
    pub(crate) fn can_extract(&self, place: Option<&Place>) -> bool {
        self.archives > 0 && place.is_some_and(|p| !p.is_remote() && !matches!(p, Place::Archive(_)))
    }
}

impl FileList {
    /// Files, folders, archives and the size of the files in the selection.
    pub(crate) fn selection_summary(&self) -> SelectionSummary {
        let key = SelectionKey {
            load: self.core.content().load_generation(),
            shown: self.core.shown().version(),
            selection: self.core.sel().version(),
            deep: self.core.deep().version,
        };
        self.annotations.summaries.selection(key, || {
            let mut s = crate::list::deep::summary(self.core.deep());
            for i in self.core.sel().in_order(self.core.shown().view()) {
                let it = self.core.listing().item(i);
                if it.is_dir() {
                    s.folders += 1;
                } else {
                    s.files += 1;
                    s.bytes += it.size;
                    if ArchiveFormat::from_name(self.core.listing().name(i)).is_some() {
                        s.archives += 1;
                    }
                }
            }
            s
        })
    }

    /// Totals of the compare marks over the shown items (`None` while not comparing).
    pub(in crate::list) fn compare_counts(&self) -> Option<CompareCounts> {
        let marks = self.annotations.compare().valid(self.core.content().index_stamp())?;
        if let Some(c) = self.annotations.compare().filtered() {
            return Some(c);
        }
        let key = CompareTotalsKey {
            stamp: self.core.content().index_stamp(),
            shown: self.core.shown().version(),
            marks: self.annotations.compare().version(),
        };
        Some(self.annotations.summaries.compare(key, || compare::counts(marks, self.core.shown().view())))
    }
}
