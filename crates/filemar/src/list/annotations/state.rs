//! The list's annotation parts and the routes of the changes that concern more than one of them.

use super::compare_marks::CompareMarks;
use super::compared::ComparedView;
use super::cut::CutMarks;
use super::facts::ItemFacts;
use crate::list::core::Content;
use filemar_fs::listing::Listing;

/// The annotation parts of one list; no state of its own.
#[derive(Default)]
pub(in crate::list) struct Annotations {
    /// Calculated folder sizes and media facts.
    facts: ItemFacts,
    /// The clipboard's cut items in the shown folder.
    cut: CutMarks,
    /// The marks of "Compare the two lists".
    compare: CompareMarks,
    /// The result a compare view shows and its checksums.
    compared: ComparedView,
}

impl Annotations {
    pub(in crate::list) fn facts(&self) -> &ItemFacts {
        &self.facts
    }

    pub(in crate::list) fn facts_mut(&mut self) -> &mut ItemFacts {
        &mut self.facts
    }

    pub(in crate::list) fn cut(&self) -> &CutMarks {
        &self.cut
    }

    pub(in crate::list) fn cut_mut(&mut self) -> &mut CutMarks {
        &mut self.cut
    }

    pub(in crate::list) fn compare(&self) -> &CompareMarks {
        &self.compare
    }

    pub(in crate::list) fn compare_mut(&mut self) -> &mut CompareMarks {
        &mut self.compare
    }

    pub(in crate::list) fn compared(&self) -> &ComparedView {
        &self.compared
    }

    pub(in crate::list) fn compared_mut(&mut self) -> &mut ComparedView {
        &mut self.compared
    }

    /// A read replaced the items `old` by the content's: the calculated folder sizes go over to the same names.
    /// Returns whether there were any.
    pub(in crate::list) fn replaced(&mut self, old: &Listing, content: &mut Content) -> bool {
        self.facts.carry(old, content)
    }

    /// The memory budget dropped the items: work on them stops, the compare marks go.
    pub(in crate::list) fn unload(&mut self) {
        self.facts.stop_sizes();
        self.compare = CompareMarks::default();
    }
}
