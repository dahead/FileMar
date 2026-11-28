//! The tabs closed in a window, newest last, for "Reopen closed tab": each with its saved state, where it stood and
//! its group as it was (recreated on reopen if it is gone by then).

use filemar_core::session::{TabGroup, TabState};

/// Closed tabs kept per window.
const MAX_CLOSED: usize = 25;

/// A closed tab as a record.
pub(crate) struct ClosedTab {
    pub(crate) state: TabState,
    pub(crate) index: usize,
    pub(crate) group: Option<TabGroup>,
}

#[derive(Default)]
pub(crate) struct ClosedTabs {
    closed: Vec<ClosedTab>,
}

impl ClosedTabs {
    /// Remembers a closed tab (the oldest goes beyond [`MAX_CLOSED`]).
    pub(super) fn push(&mut self, tab: ClosedTab) {
        if self.closed.len() == MAX_CLOSED {
            self.closed.remove(0);
        }
        self.closed.push(tab);
    }

    /// The most recently closed tab, to be reopened.
    pub(super) fn reopen(&mut self) -> Option<ClosedTab> {
        self.closed.pop()
    }

    pub(crate) fn can_reopen(&self) -> bool {
        !self.closed.is_empty()
    }
}
