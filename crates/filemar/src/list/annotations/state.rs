//! The list's annotation parts and the routes of the changes that concern more than one of them.

use super::facts::ItemFacts;
use crate::list::core::Content;
use filemar_fs::listing::Listing;

/// The annotation parts of one list; no state of its own.
#[derive(Default)]
pub(in crate::list) struct Annotations {
    /// Calculated folder sizes and media facts.
    facts: ItemFacts,
}

impl Annotations {
    pub(in crate::list) fn facts(&self) -> &ItemFacts {
        &self.facts
    }

    pub(in crate::list) fn facts_mut(&mut self) -> &mut ItemFacts {
        &mut self.facts
    }

    /// A read replaced the items `old` by the content's: the calculated folder sizes go over to the same names.
    /// Returns whether there were any.
    pub(in crate::list) fn replaced(&mut self, old: &Listing, content: &mut Content) -> bool {
        self.facts.carry(old, content)
    }

    /// The memory budget dropped the items: work on them stops.
    pub(in crate::list) fn unload(&mut self) {
        self.facts.stop_sizes();
    }
}
