//! A move by one place in an ordered sequence (sections, entries, differences): to the previous or the next one.

/// One place back or forward in an order; in a list shown top to bottom, up or down.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Previous,
    Next,
}

impl Step {
    /// The step the other way.
    pub fn reversed(self) -> Step {
        match self {
            Step::Previous => Step::Next,
            Step::Next => Step::Previous,
        }
    }

    /// The step as a sign along an axis that grows toward the next place: 1 or -1.
    pub fn sign(self) -> f32 {
        match self {
            Step::Previous => -1.0,
            Step::Next => 1.0,
        }
    }

    /// The position one step from `from` in a ring of `len` entries (`len` above 0): past either end it wraps around.
    pub fn wrapping(self, from: usize, len: usize) -> usize {
        match self {
            Step::Previous => (from + len - 1) % len,
            Step::Next => (from + 1) % len,
        }
    }

    /// The position one step from `from` in a sequence of `len` entries, `None` past either end.
    pub fn from(self, from: usize, len: usize) -> Option<usize> {
        match self {
            Step::Previous => from.checked_sub(1),
            Step::Next => from.checked_add(1).filter(|&to| to < len),
        }
    }
}
