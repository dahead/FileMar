//! A move by one place in an ordered sequence (sections, entries, differences): to the previous or the next one.

/// One place back or forward in an order; in a list shown top to bottom, up or down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Previous,
    Next,
}

impl Step {
    /// The position one step from `from` in a sequence of `len` entries, `None` past either end.
    pub fn from(self, from: usize, len: usize) -> Option<usize> {
        match self {
            Step::Previous => from.checked_sub(1),
            Step::Next => from.checked_add(1).filter(|&to| to < len),
        }
    }
}
