//! The index spaces of the skyline: a segment's position in the skyline's order ([`SkyPos`]: by tower, class and
//! time), a tower's place along the axis ([`TowerIx`], oldest first) and that of a tower's column ([`ColumnIx`]), a
//! stretch of any of them ([`Span`]) and a table with one entry per position ([`PosVec`]). A row of the shown list is
//! the listing's `Row`; the skyline leads from one to the other.

use std::ops::{Index, Range};

/// An index counted from the first of its kind.
pub(crate) trait Ix: Copy {
    fn new(i: usize) -> Self;
    fn as_usize(self) -> usize;
}

macro_rules! ix {
    ($(#[$doc:meta])* $name:ident) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub(crate) struct $name(u32);

        impl Ix for $name {
            fn new(i: usize) -> Self {
                Self(i as u32)
            }

            fn as_usize(self) -> usize {
                self.0 as usize
            }
        }
    };
}

ix!(
    /// The position of a segment in the skyline's order: the segments of the first tower from the bottom, then
    /// those of the next.
    SkyPos
);
ix!(
    /// The place of a tower along the axis, counted from the oldest.
    TowerIx
);
ix!(
    /// The place of a column along the axis: the columns of the oldest tower, then those of the next.
    ColumnIx
);

impl SkyPos {
    /// The position `count` after this one.
    pub(crate) fn forward(self, count: usize) -> Self {
        Self::new(self.as_usize() + count)
    }

    /// How many positions this one lies after `first` (none when it lies before it).
    pub(crate) fn since(self, first: Self) -> usize {
        self.as_usize().saturating_sub(first.as_usize())
    }
}

impl ColumnIx {
    /// How many columns this one lies after `first` (none when it lies before it).
    pub(crate) fn since(self, first: Self) -> usize {
        self.as_usize().saturating_sub(first.as_usize())
    }
}

impl TowerIx {
    /// The tower before this one, where there is one.
    pub(crate) fn prev(self) -> Option<Self> {
        self.0.checked_sub(1).map(Self)
    }
}

/// The indices from `start` up to, not including, `end`, in order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Span<I> {
    start: I,
    end: I,
}

impl<I: Ix> Span<I> {
    /// From `start` up to, not including, `end` (none when `end` is not after `start`).
    pub(crate) fn new(start: I, end: I) -> Self {
        Span { start, end: if end.as_usize() < start.as_usize() { start } else { end } }
    }

    /// The first `count` indices.
    pub(crate) fn first(count: usize) -> Self {
        Span { start: I::new(0), end: I::new(count) }
    }

    pub(crate) fn start(self) -> I {
        self.start
    }

    /// The index after the last one.
    pub(crate) fn end(self) -> I {
        self.end
    }

    /// The last index, where the span holds one.
    pub(crate) fn last(self) -> Option<I> {
        (!self.is_empty()).then(|| I::new(self.end.as_usize() - 1))
    }

    pub(crate) fn len(self) -> usize {
        self.end.as_usize() - self.start.as_usize()
    }

    pub(crate) fn is_empty(self) -> bool {
        self.len() == 0
    }

    /// The index `count` after the first, or the last one where the span ends before it.
    pub(crate) fn reaching(self, count: usize) -> I {
        I::new(self.start.as_usize() + count.min(self.len().saturating_sub(1)))
    }

    pub(crate) fn contains(self, i: I) -> bool {
        self.range().contains(&i.as_usize())
    }

    /// The span's indices from `start` on.
    pub(crate) fn from(self, start: I) -> Self {
        Span::new(if start.as_usize() < self.start.as_usize() { self.start } else { start }, self.end)
    }

    /// The span as places in a table kept by this index.
    pub(crate) fn range(self) -> Range<usize> {
        self.start.as_usize()..self.end.as_usize()
    }
}

impl<I: Ix> Iterator for Span<I> {
    type Item = I;

    fn next(&mut self) -> Option<I> {
        if self.is_empty() {
            return None;
        }
        let i = self.start;
        self.start = I::new(i.as_usize() + 1);
        Some(i)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.len(), Some(self.len()))
    }
}

/// A table with one entry per position of the skyline's order.
#[derive(Clone, Debug)]
pub(crate) struct PosVec<T>(Vec<T>);

/// By hand: an empty table for entries of any type.
impl<T> Default for PosVec<T> {
    fn default() -> Self {
        PosVec(Vec::new())
    }
}

impl<T> PosVec<T> {
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn get(&self, pos: SkyPos) -> Option<&T> {
        self.0.get(pos.as_usize())
    }

    /// The entries of the positions `span`.
    pub(crate) fn of(&self, span: Span<SkyPos>) -> &[T] {
        &self.0[span.range()]
    }

    /// The entries in the skyline's order.
    pub(crate) fn as_slice(&self) -> &[T] {
        &self.0
    }

    /// Fills the table anew: `entries` in the skyline's order.
    pub(crate) fn set(&mut self, entries: impl IntoIterator<Item = T>) {
        self.0.clear();
        self.0.extend(entries);
    }

    /// Every position with its entry.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (SkyPos, &T)> {
        self.0.iter().enumerate().map(|(pos, entry)| (SkyPos::new(pos), entry))
    }

    /// Takes the entries out for reuse as scratch, leaving the table empty.
    pub(crate) fn take(&mut self) -> Vec<T> {
        std::mem::take(&mut self.0)
    }

    /// A table of `entries` in the skyline's order.
    pub(crate) fn from_vec(entries: Vec<T>) -> Self {
        PosVec(entries)
    }
}

impl<T> Index<SkyPos> for PosVec<T> {
    type Output = T;

    fn index(&self, pos: SkyPos) -> &T {
        &self.0[pos.as_usize()]
    }
}
